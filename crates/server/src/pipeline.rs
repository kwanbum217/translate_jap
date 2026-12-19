//! Page translation pipeline: decode → detect → OCR → translate → inpaint
//! → typeset, plus batch execution with pipeline overlap.
//!
//! Caches (CONTRACT 6.3):
//! - detector: DB cache `detect:{image_sha}` JSON + dilated mask PNG at
//!   `data/cache/masks/{image_sha}.png`
//! - OCR: DB cache `ocr:{image_sha}:{bbox}`
//! - translation: DB cache via `translate_jap_llm::cache_key`
//! - clean background: `data/cache/clean/{safe_key}.png`
//!   (`clean_bg_cache_key` with `:` replaced by `_`)
//! - render: DB cache key from `render_cache_key`

use std::collections::HashMap;
use std::future::Future;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Semaphore};
use tokio_util::sync::CancellationToken;
use translate_jap_core::{
    clean_bg_cache_key, detect_cache_key, ocr_cache_key, render_cache_key, sha256_hex,
    sha256_hex_str, AppConfig, BBox, JobEvent, Page, PageStatus, Region, RegionClass, Timings,
};
use translate_jap_llm as llm;
use translate_jap_ml as ml;

use crate::store::{NewRegion, RegionPatch, Store};
use crate::{Error, Result};

/// Broadcast sink used to stream [`JobEvent`]s to SSE subscribers.
pub type EventSink = broadcast::Sender<JobEvent>;

/// Error type returned by pipeline operations (alias of the crate error).
pub type PipelineError = Error;

/// Options controlling one page/batch run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PageOptions {
    /// Ignore translation and render caches.
    pub force: bool,
    /// Skip the LaMa inpainting step (white-fill the mask instead).
    pub skip_inpaint: bool,
}

/// Result of processing a single page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageOutcome {
    /// Processed page id.
    pub page_id: String,
    /// Regions after OCR/translation (fresh from the DB).
    pub regions: Vec<Region>,
    /// Per-stage timings in milliseconds.
    pub timings: Timings,
    /// Whether the translation came from the translation cache.
    pub cache_hit_translate: bool,
}

/// Per-page timing record inside [`BatchSummary`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageTimings {
    /// Page id.
    pub page_id: String,
    /// 0-based page index.
    pub page_idx: i32,
    /// Stage timings.
    pub timings: Timings,
    /// Whether translation was a cache hit.
    pub cache_hit_translate: bool,
}

/// Summary of a batch (`translate_book`) run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BatchSummary {
    /// Pages attempted.
    pub total: usize,
    /// Pages completed successfully.
    pub done: usize,
    /// Pages that failed.
    pub failed: usize,
    /// Whether the batch was cancelled before finishing.
    pub cancelled: bool,
    /// Timings of successful pages, in completion order.
    pub timings: Vec<PageTimings>,
}

/// Progress snapshot passed to batch progress callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchProgress {
    /// Pages completed so far.
    pub done: usize,
    /// Pages failed so far.
    pub failed: usize,
    /// Page currently being processed, if any.
    pub current_page: Option<i32>,
}

/// Synchronous progress callback invoked by batch runs (DB progress updates).
pub type ProgressCallback = Arc<dyn Fn(&BatchProgress) + Send + Sync>;

/// Detected region as stored in the detector cache.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedRegion {
    /// Bounding box in original page pixels.
    pub bbox: BBox,
    /// Semantic class.
    pub class: RegionClass,
    /// Detector confidence.
    pub confidence: Option<f32>,
}

struct EngineInner {
    config: AppConfig,
    store: Store,
    // `None` only for deferred engines (serve without models / tests):
    // steps that need the missing model fail the page, cached results are
    // still served.
    detector: Option<Arc<ml::Detector>>,
    ocr: Option<Arc<ml::MangaOcr>>,
    lama: Option<Arc<ml::Lama>>,
    ollama: llm::OllamaClient,
    llm_semaphore: Arc<Semaphore>,
    memory: MemorySettings,
}

/// Translation engine shared by the CLI and the HTTP job manager.
///
/// Cheap to clone; all clones share one LLM semaphore (permit = 1) so at
/// most one Ollama request is ever in flight, across pages and jobs.
/// Most consecutive repeats of one 1..=4 char unit kept in LLM input.
const MAX_REPEATS: usize = 4;

/// Shorten OCR runaway repetition (`ああああ…` x199, `いやいや…`) to
/// [`MAX_REPEATS`] repeats of the unit. Such runs make the model loop until
/// Ollama aborts with `token repeat limit`; a few repeats carry the same sound.
fn collapse_repeats(text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for unit in 1..=4usize {
        let mut out: Vec<char> = Vec::with_capacity(chars.len());
        let mut i = 0;
        while i < chars.len() {
            if i + unit <= chars.len() {
                let mut reps = 1;
                while i + (reps + 1) * unit <= chars.len()
                    && chars[i + reps * unit..i + (reps + 1) * unit] == chars[i..i + unit]
                {
                    reps += 1;
                }
                if reps > MAX_REPEATS {
                    for _ in 0..MAX_REPEATS {
                        out.extend_from_slice(&chars[i..i + unit]);
                    }
                    i += reps * unit;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        chars = out;
    }
    chars.into_iter().collect()
}

/// Env switch for the translation memory (`0`/`off`/`false`/`no` disable it).
const MEMORY_ENV: &str = "TRANSLATE_JAP_TM";
/// Env override of the Ollama embedding model used for fuzzy memory matches.
const EMBED_MODEL_ENV: &str = "TRANSLATE_JAP_EMBED_MODEL";
const DEFAULT_EMBED_MODEL: &str = "bge-m3";

/// Translation memory settings, read once when the engine is built.
#[derive(Debug, Clone)]
struct MemorySettings {
    enabled: bool,
    embed_model: String,
}

impl MemorySettings {
    fn from_env() -> Self {
        let embed_model = std::env::var(EMBED_MODEL_ENV)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_EMBED_MODEL.to_string());
        Self {
            enabled: parse_memory_enabled(std::env::var(MEMORY_ENV).ok().as_deref()),
            embed_model,
        }
    }
}

/// Unset or any value other than a "no" keeps the memory on.
fn parse_memory_enabled(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) => !matches!(v.as_str(), "0" | "off" | "false" | "no"),
        None => true,
    }
}

/// `(jp, ko)` pairs of translated regions on the book's pages other than
/// `exclude_pages` (the pages being translated).
fn memory_pairs(
    store: &Store,
    book_id: &str,
    exclude_pages: &std::collections::HashSet<String>,
) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for page in store.list_pages(book_id)? {
        if exclude_pages.contains(&page.id) {
            continue;
        }
        for region in store.list_regions(&page.id)? {
            let jp = region.jp.as_deref().map(str::trim).unwrap_or_default();
            let ko = region.ko.as_deref().map(str::trim).unwrap_or_default();
            if !jp.is_empty() && !ko.is_empty() {
                out.push((jp.to_string(), ko.to_string()));
            }
        }
    }
    Ok(out)
}

/// KV-cache key of one embedded text.
fn embed_cache_key(model: &str, text: &str) -> String {
    format!(
        "embed:{model}:{}",
        translate_jap_core::hash::sha256_hex_str(text)
    )
}

fn encode_vector(v: &[f32]) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn decode_vector(s: &str) -> Option<Vec<f32>> {
    serde_json::from_str(s).ok()
}

/// Unit tests of this crate point the LLM at a closed port, so the client's
/// connection retries must not sleep there (the retry loop itself is covered in
/// `translate-jap-llm`). Production keeps the client's default delay.
fn no_retry_sleep_in_tests(client: llm::OllamaClient) -> llm::OllamaClient {
    if cfg!(test) {
        client.with_retry_delay(std::time::Duration::ZERO)
    } else {
        client
    }
}

#[derive(Clone)]
pub struct PageEngine {
    inner: Arc<EngineInner>,
}

impl std::fmt::Debug for PageEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageEngine")
            .field("config", &self.inner.config)
            .finish_non_exhaustive()
    }
}

fn check_cancelled(cancel: &CancellationToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn emit(events: Option<&EventSink>, event: JobEvent) {
    if let Some(tx) = events {
        let _ = tx.send(event);
    }
}

fn elapsed_ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

/// Deterministic render cache key for a page's current regions + font.
/// Used both when saving a render and when a region edit invalidates it.
pub fn render_cache_key_for(
    page_id: &str,
    regions: &[Region],
    font_path: &std::path::Path,
) -> String {
    let mut material = String::new();
    for r in regions {
        material.push_str(&format!(
            "{}:{:.1},{:.1},{:.1},{:.1}:{}:{:?}:{}\n",
            r.idx,
            r.bbox.x1,
            r.bbox.y1,
            r.bbox.x2,
            r.bbox.y2,
            r.ko.clone().unwrap_or_default(),
            r.font_size,
            r.class.as_str()
        ));
    }
    let regions_version = sha256_hex_str(&material);
    let defaults = translate_jap_render::RenderOptions::default();
    // Bump the layout revision whenever rendering/layout behavior changes so
    // previously rendered pages are not served from stale render caches.
    const RENDER_LAYOUT_REVISION: &str = "render-fit-v3-original-preserve";
    let style_version = sha256_hex_str(&format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}",
        RENDER_LAYOUT_REVISION,
        font_path.display(),
        defaults.default_font_size,
        defaults.min_font_size,
        defaults.readable_min_font_size,
        defaults.max_font_size,
        defaults.line_height_scale,
        defaults.padding,
        defaults.font_family
    ));
    render_cache_key(page_id, &regions_version, &style_version)
}

/// Serialize translations for the translation cache.
fn serialize_translations(translations: &[(i64, String)]) -> String {
    let arr: Vec<serde_json::Value> = translations
        .iter()
        .map(|(id, ko)| serde_json::json!({ "id": id, "ko": ko }))
        .collect();
    serde_json::json!({ "translations": arr }).to_string()
}

/// Parse a translation-cache value; returns translations aligned to
/// `expected_ids` order, or `None` when incomplete/malformed.
fn parse_cached_translations(value: &str, expected_ids: &[i64]) -> Option<Vec<(i64, String)>> {
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    let arr = match &v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Object(_) => v.get("translations")?.as_array()?.clone(),
        _ => return None,
    };
    let mut by_id: HashMap<i64, String> = HashMap::new();
    for item in &arr {
        let id = item
            .get("id")?
            .as_i64()
            .or_else(|| item.get("id")?.as_u64().map(|u| u as i64))?;
        let ko = item.get("ko")?.as_str()?.trim().to_string();
        if ko.is_empty() {
            return None;
        }
        by_id.insert(id, ko);
    }
    let mut out = Vec::with_capacity(expected_ids.len());
    for id in expected_ids {
        out.push((*id, by_id.get(id)?.clone()));
    }
    Some(out)
}

/// Build the detector-cache JSON value.
fn serialize_detect_cache(regions: &[CachedRegion], mask_hash: &str, mask_path: &str) -> String {
    let arr: Vec<serde_json::Value> = regions
        .iter()
        .map(|r| {
            serde_json::json!({
                "x1": r.bbox.x1, "y1": r.bbox.y1, "x2": r.bbox.x2, "y2": r.bbox.y2,
                "class": r.class.as_str(),
                "confidence": r.confidence,
            })
        })
        .collect();
    serde_json::json!({
        "regions": arr,
        "mask_hash": mask_hash,
        "mask_path": mask_path,
    })
    .to_string()
}

/// Parse the detector-cache JSON value.
fn parse_detect_cache(value: &str) -> Option<Vec<CachedRegion>> {
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    let arr = v.get("regions")?.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let bbox = BBox::new(
            item.get("x1")?.as_f64()? as f32,
            item.get("y1")?.as_f64()? as f32,
            item.get("x2")?.as_f64()? as f32,
            item.get("y2")?.as_f64()? as f32,
        );
        let class = item
            .get("class")
            .and_then(|c| c.as_str())
            .and_then(|s| s.parse::<RegionClass>().ok())
            .unwrap_or_default();
        let confidence = item
            .get("confidence")
            .and_then(|c| c.as_f64())
            .map(|c| c as f32);
        out.push(CachedRegion {
            bbox,
            class,
            confidence,
        });
    }
    Some(out)
}

fn encode_png_gray(mask: &image::GrayImage) -> Result<Vec<u8>> {
    let dyn_img = image::DynamicImage::ImageLuma8(mask.clone());
    let mut buf = Vec::new();
    dyn_img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)?;
    Ok(buf)
}

fn encode_png_rgb(img: &image::RgbImage) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf).write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(buf)
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to `path` via a sibling temp file and rename, so readers
/// (and interrupted runs) never observe a half-written cache file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cache".to_string());
    let seq = TMP_SEQ.fetch_add(1, AtomicOrdering::SeqCst);
    let tmp = path.with_file_name(format!(".{name}.tmp-{}-{seq}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Encode a clean background as PNG and atomically store it at `path`,
/// all on the blocking pool. Returns the image for the typesetting step.
async fn persist_clean_png(
    dir: &Path,
    path: &Path,
    img: image::RgbImage,
) -> Result<image::RgbImage> {
    let dir = dir.to_path_buf();
    let path = path.to_path_buf();
    let img = tokio::task::spawn_blocking(move || -> Result<image::RgbImage> {
        std::fs::create_dir_all(&dir)?;
        let bytes = encode_png_rgb(&img)?;
        write_atomic(&path, &bytes)?;
        Ok(img)
    })
    .await??;
    Ok(img)
}

/// Run the translate and clean-background stages concurrently.
///
/// Both futures are driven to completion (or cancellation), so the clean
/// background cache is still written when translation fails. The translate
/// error is reported first, then the clean error.
async fn overlap_stages<TA, TB>(
    translate: impl Future<Output = Result<TA>>,
    clean: impl Future<Output = Result<TB>>,
) -> Result<(TA, TB)> {
    let (t, c) = tokio::join!(translate, clean);
    Ok((t?, c?))
}

/// White-fill masked pixels on the blocking pool (LaMa fallback path).
async fn white_fill_async(
    image: &image::RgbImage,
    mask: &image::GrayImage,
) -> Result<image::RgbImage> {
    let img = image.clone();
    let m = mask.clone();
    Ok(tokio::task::spawn_blocking(move || white_fill_mask(&img, &m)).await?)
}

/// White-fill every masked pixel (LaMa fallback / skip-inpaint path).
fn white_fill_mask(image: &image::RgbImage, mask: &image::GrayImage) -> image::RgbImage {
    let mut out = image.clone();
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        if x < mask.width() && y < mask.height() && mask.get_pixel(x, y).0[0] > 0 {
            *pixel = image::Rgb([255, 255, 255]);
        }
    }
    out
}

/// Padding (page px) applied around a translated region when scoping the
/// inpainting mask.
const MASK_SCOPE_PAD: f32 = 2.0;

/// Count non-zero mask pixels inside `bbox`, clamped to the mask bounds.
/// An empty or fully out-of-page bbox counts 0.
fn mask_pixels_in_bbox(mask: &image::GrayImage, bbox: &BBox) -> u32 {
    let (w, h) = mask.dimensions();
    let x1 = bbox.x1.floor().max(0.0) as u32;
    let y1 = bbox.y1.floor().max(0.0) as u32;
    let x2 = (bbox.x2.ceil().max(0.0) as u32).min(w);
    let y2 = (bbox.y2.ceil().max(0.0) as u32).min(h);
    let mut count = 0;
    for y in y1..y2 {
        for x in x1..x2 {
            if mask.get_pixel(x, y).0[0] > 0 {
                count += 1;
            }
        }
    }
    count
}

/// Split tall detector strips at mask gaps before OCR, so stacked bubbles are
/// recognised one block at a time instead of one squashed crop.
///
/// Runs per region so unrelated regions keep their exact boxes, order and the
/// cached `confidence` option (including `None`).
fn split_cached_regions(mask: &image::GrayImage, regions: Vec<CachedRegion>) -> Vec<CachedRegion> {
    let mut out = Vec::with_capacity(regions.len());
    for r in regions {
        let text = ml::TextRegion {
            bbox: r.bbox,
            class: r.class,
            confidence: r.confidence.unwrap_or(0.0),
        };
        for piece in ml::split_tall_regions(vec![text], mask) {
            out.push(CachedRegion {
                bbox: piece.bbox,
                class: piece.class,
                confidence: r.confidence,
            });
        }
    }
    out
}

/// Drop detector regions whose bbox covers no mask pixel (false positives).
fn filter_regions_by_mask(
    mask: &image::GrayImage,
    regions: Vec<CachedRegion>,
) -> Vec<CachedRegion> {
    regions
        .into_iter()
        .filter(|r| mask_pixels_in_bbox(mask, &r.bbox) > 0)
        .collect()
}

/// Bounding boxes of regions that are actually translation targets
/// (non-empty Japanese text).
fn translatable_boxes(regions: &[Region]) -> Vec<BBox> {
    regions
        .iter()
        .filter(|r| r.jp.as_deref().map(needs_translation).unwrap_or(false))
        .map(|r| r.bbox)
        .collect()
}

/// Longest run of `ー` kept as-is: an emphatic long vowel is short.
const OCR_MAX_LONG_VOWEL_RUN: usize = 4;
/// Longest run of `.` kept as-is: six dots is an intended ellipsis.
const OCR_MAX_DOT_RUN: usize = 6;
/// Longest run of `・` kept as-is: three is an intended pause mark.
const OCR_MAX_MIDDLE_DOT_RUN: usize = 3;
/// Longest run of `…` kept as-is.
const OCR_MAX_ELLIPSIS_RUN: usize = 3;

/// Normalize raw OCR text before it is stored, translated or rendered.
///
/// Rules (conservative: only pure repetition and invisible characters are
/// touched, everything else is preserved as-is):
/// - zero-width characters (U+200B, U+200C, U+200D, U+2060, U+FEFF) are
///   removed and leading/trailing whitespace is trimmed;
/// - a run of `ー` longer than 4 collapses to 2. Manga OCR often reads a whole
///   vertical column of long-vowel marks (`時には夜になってからも` + 188 `ー`);
/// - a run of `.` longer than 6 collapses to 6, `・` longer than 3 to 3 and
///   `…` longer than 3 to 3.
///
/// Intended text is left untouched: `いったい......`, `あ......ああ...っ`,
/// `はっ`, `ママ♪`, `33`, `A1`, `け・・・元気`, `ジェーン・ドウ`.
fn normalize_ocr_text(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'
            )
        })
        .collect();
    let mut out = String::with_capacity(cleaned.len());
    let mut chars = cleaned.chars().peekable();
    while let Some(c) = chars.next() {
        let mut run = 1usize;
        while chars.peek() == Some(&c) {
            chars.next();
            run += 1;
        }
        let (cap, kept) = match c {
            'ー' => (OCR_MAX_LONG_VOWEL_RUN, 2),
            '.' => (OCR_MAX_DOT_RUN, OCR_MAX_DOT_RUN),
            '・' => (OCR_MAX_MIDDLE_DOT_RUN, OCR_MAX_MIDDLE_DOT_RUN),
            '…' => (OCR_MAX_ELLIPSIS_RUN, OCR_MAX_ELLIPSIS_RUN),
            _ => (usize::MAX, run),
        };
        for _ in 0..if run > cap { kept } else { run } {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Whether OCR text holds any translatable character.
///
/// True when OCR text contains Japanese kana/kanji or Latin letters.
/// Numbers and punctuation alone are retained from the source image.
fn needs_translation(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32, 0x3041..=0x3096 | 0x30a1..=0x30fa | 0x31f0..=0x31ff | 0x4e00..=0x9fff)
            || c.is_ascii_alphabetic()
    })
}

fn translation_comparison_text(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn translation_matches_source(ko: &str, jp: &str) -> bool {
    if ko.trim() == jp.trim() {
        return true;
    }
    let ko = translation_comparison_text(ko);
    let jp = translation_comparison_text(jp);
    !ko.is_empty() && ko == jp
}

fn should_render_region(region: &Region) -> bool {
    let Some(ko) = region.ko.as_deref().filter(|s| !s.trim().is_empty()) else {
        return false;
    };
    !region
        .jp
        .as_deref()
        .map(|jp| translation_matches_source(ko, jp))
        .unwrap_or(false)
}

fn restore_unchanged_regions(
    original: &image::RgbImage,
    clean: &image::RgbImage,
    regions: &[Region],
) -> image::RgbImage {
    let mut output = clean.clone();
    let (width, height) = output.dimensions();
    for region in regions.iter().filter(|r| {
        r.ko.as_deref()
            .zip(r.jp.as_deref())
            .map(|(ko, jp)| translation_matches_source(ko, jp))
            .unwrap_or(false)
    }) {
        let bbox = region.bbox.clamp(width as f32, height as f32);
        let x1 = bbox.x1.floor().max(0.0) as u32;
        let y1 = bbox.y1.floor().max(0.0) as u32;
        let x2 = bbox.x2.ceil().min(width as f32).max(0.0) as u32;
        let y2 = bbox.y2.ceil().min(height as f32).max(0.0) as u32;
        for y in y1..y2 {
            for x in x1..x2 {
                if x < original.width() && y < original.height() {
                    output.put_pixel(x, y, *original.get_pixel(x, y));
                }
            }
        }
    }
    output
}

/// Restrict `mask` to `boxes` expanded by `pad` (clamped to the page), keeping
/// the original mask values. Pixels outside every box become 0, so text that
/// was detected but not translated is left untouched by inpainting.
fn scope_mask_to_regions(mask: &image::GrayImage, boxes: &[BBox], pad: f32) -> image::GrayImage {
    let (w, h) = mask.dimensions();
    let mut out = image::GrayImage::new(w, h);
    if boxes.is_empty() || w == 0 || h == 0 {
        return out;
    }
    let mut keep = vec![false; (w * h) as usize];
    for bbox in boxes {
        let padded = bbox.pad(pad, w as f32, h as f32);
        let x1 = padded.x1.floor().max(0.0) as u32;
        let y1 = padded.y1.floor().max(0.0) as u32;
        let x2 = (padded.x2.ceil().max(0.0) as u32).min(w);
        let y2 = (padded.y2.ceil().max(0.0) as u32).min(h);
        for y in y1..y2 {
            for x in x1..x2 {
                keep[(y * w + x) as usize] = true;
            }
        }
    }
    for (x, y, pixel) in mask.enumerate_pixels() {
        if keep[(y * w + x) as usize] {
            out.put_pixel(x, y, *pixel);
        }
    }
    out
}

impl PageEngine {
    /// Load detector/OCR/LaMa models and build the Ollama client.
    pub fn load(config: AppConfig, store: Store) -> Result<Self> {
        let paths = ml::ModelPaths::from_models_dir(&config.models_dir);
        let missing = paths.missing();
        if !missing.is_empty() {
            let list = missing
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(Error::Other(format!("missing model files: {list}")));
        }
        let detector = Arc::new(ml::Detector::load(&paths.detector).map_err(|e| {
            Error::Other(format!(
                "failed to load detector {}: {e}",
                paths.detector.display()
            ))
        })?);
        let ocr = Arc::new(ml::MangaOcr::load(&paths.ocr_dir).map_err(|e| {
            Error::Other(format!(
                "failed to load manga-ocr {}: {e}",
                paths.ocr_dir.display()
            ))
        })?);
        let lama = Arc::new(ml::Lama::load(&paths.lama).map_err(|e| {
            Error::Other(format!("failed to load lama {}: {e}", paths.lama.display()))
        })?);
        let ollama = llm::OllamaClient::with_config(llm::LlmConfig {
            base_url: config.ollama_base_url.clone(),
            model: config.ollama_model.clone(),
            num_ctx: config.num_ctx,
            temperature: 0.2,
            num_predict: 1024,
            timeout_secs: 180,
        });
        let ollama = no_retry_sleep_in_tests(ollama);
        Ok(Self {
            inner: Arc::new(EngineInner {
                config,
                store,
                detector: Some(detector),
                ocr: Some(ocr),
                lama: Some(lama),
                ollama,
                llm_semaphore: Arc::new(Semaphore::new(1)),
                memory: MemorySettings::from_env(),
            }),
        })
    }

    /// Load the engine without requiring ONNX models.
    ///
    /// Missing/unloadable models become `None`: cached detection/OCR/clean
    /// backgrounds are still reused, while steps needing a missing model
    /// fail that page (or white-fill for inpainting). Used by `serve` so
    /// `/api/health` and the library remain available when models are not
    /// installed, and by model-free tests.
    pub fn load_deferred(config: AppConfig, store: Store) -> Result<Self> {
        let paths = ml::ModelPaths::from_models_dir(&config.models_dir);
        let missing = paths.missing();
        if !missing.is_empty() {
            let list = missing
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            tracing::warn!(missing = %list, "some model files are missing; engine running in deferred mode");
        }
        let detector = match ml::Detector::load(&paths.detector) {
            Ok(d) => Some(Arc::new(d)),
            Err(e) => {
                tracing::warn!(error = %e, path = %paths.detector.display(), "detector not loaded (deferred)");
                None
            }
        };
        let ocr = match ml::MangaOcr::load(&paths.ocr_dir) {
            Ok(o) => Some(Arc::new(o)),
            Err(e) => {
                tracing::warn!(error = %e, path = %paths.ocr_dir.display(), "manga-ocr not loaded (deferred)");
                None
            }
        };
        let lama = match ml::Lama::load(&paths.lama) {
            Ok(l) => Some(Arc::new(l)),
            Err(e) => {
                tracing::warn!(error = %e, path = %paths.lama.display(), "lama not loaded (deferred)");
                None
            }
        };
        let ollama = llm::OllamaClient::with_config(llm::LlmConfig {
            base_url: config.ollama_base_url.clone(),
            model: config.ollama_model.clone(),
            num_ctx: config.num_ctx,
            temperature: 0.2,
            num_predict: 1024,
            timeout_secs: 180,
        });
        let ollama = no_retry_sleep_in_tests(ollama);
        Ok(Self {
            inner: Arc::new(EngineInner {
                config,
                store,
                detector,
                ocr,
                lama,
                ollama,
                llm_semaphore: Arc::new(Semaphore::new(1)),
                memory: MemorySettings::from_env(),
            }),
        })
    }

    /// Whether all three ONNX models were loaded.
    pub fn models_loaded(&self) -> bool {
        self.inner.detector.is_some() && self.inner.ocr.is_some() && self.inner.lama.is_some()
    }

    /// Open the store from `config` and load models.
    pub fn from_config(config: AppConfig) -> Result<Self> {
        let store = Store::open(&config.db_path())?;
        Self::load(config, store)
    }

    /// Engine configuration.
    pub fn config(&self) -> &AppConfig {
        &self.inner.config
    }

    /// Underlying store.
    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    /// Ollama client.
    pub fn ollama(&self) -> &llm::OllamaClient {
        &self.inner.ollama
    }

    /// Shared LLM semaphore (permit = 1).
    pub fn llm_semaphore(&self) -> Arc<Semaphore> {
        self.inner.llm_semaphore.clone()
    }

    fn mark_failed(&self, page_id: &str, error: &Error, cancel: &CancellationToken) {
        if matches!(error, Error::Cancelled) || cancel.is_cancelled() {
            return;
        }
        if self.inner.store.get_page(page_id).is_ok() {
            let _ = self
                .inner
                .store
                .set_page_failed(page_id, &error.to_string());
        }
    }

    /// Process one page without progress events.
    pub async fn process_page(
        &self,
        page_id: &str,
        opts: &PageOptions,
        cancel: &CancellationToken,
    ) -> Result<PageOutcome> {
        match self.process_page_work(page_id, opts, cancel, None).await {
            Ok(outcome) => Ok(outcome),
            Err(e) => {
                self.mark_failed(page_id, &e, cancel);
                Err(e)
            }
        }
    }

    /// Process one page, streaming stage events to `events` when given.
    pub async fn process_page_with_events(
        &self,
        page_id: &str,
        opts: &PageOptions,
        cancel: &CancellationToken,
        events: Option<&EventSink>,
    ) -> Result<PageOutcome> {
        match self.process_page_work(page_id, opts, cancel, events).await {
            Ok(outcome) => Ok(outcome),
            Err(e) => {
                self.mark_failed(page_id, &e, cancel);
                Err(e)
            }
        }
    }

    async fn process_page_work(
        &self,
        page_id: &str,
        opts: &PageOptions,
        cancel: &CancellationToken,
        events: Option<&EventSink>,
    ) -> Result<PageOutcome> {
        let cfg = self.config();
        let store = self.store();
        let total_start = Instant::now();
        let mut timings = Timings::default();

        check_cancelled(cancel)?;
        let page = store.get_page(page_id)?;
        let book_id = page.book_id.clone();

        // 0. Completed-page fast path: a page that is already rendered and
        // whose render cache still matches its regions + font needs no work at
        // all. Skipping it before the decode is what makes a warm rerun cheap;
        // `--force`, region edits, deleted outputs and failed pages fall
        // through to the normal pipeline below.
        if let Some(regions) = self.completed_page_fast_path(&page, opts).await? {
            let ms = elapsed_ms(total_start);
            timings.total_ms = ms;
            // Keep the per-page event sequence SSE consumers already see on a
            // normal run; the stages are reported as instant cache hits.
            let translated = regions
                .iter()
                .filter(|r| r.jp.as_deref().map(needs_translation).unwrap_or(false))
                .count();
            emit(
                events,
                JobEvent::PageOcr {
                    page: page.idx,
                    page_id: page_id.to_string(),
                    regions: regions.len(),
                    ms: 0,
                },
            );
            emit(
                events,
                JobEvent::PageTranslated {
                    page: page.idx,
                    page_id: page_id.to_string(),
                    regions: translated,
                    cache_hit: true,
                    ms: 0,
                },
            );
            emit(
                events,
                JobEvent::PageRendered {
                    page: page.idx,
                    page_id: page_id.to_string(),
                    ms,
                },
            );
            tracing::info!(
                page_id = %page_id,
                page_idx = page.idx,
                total_ms = ms,
                "page already rendered; fast path"
            );
            return Ok(PageOutcome {
                page_id: page_id.to_string(),
                regions,
                timings,
                cache_hit_translate: true,
            });
        }

        // 1. Decode.
        let decode_start = Instant::now();
        let bytes = tokio::fs::read(cfg.resolve_data_path(&page.image_path)).await?;
        let image_sha = sha256_hex(&bytes);
        let decode_bytes = bytes.clone();
        let image = tokio::task::spawn_blocking(
            move || -> std::result::Result<image::RgbImage, image::ImageError> {
                Ok(image::load_from_memory(&decode_bytes)?.to_rgb8())
            },
        )
        .await??;
        timings.decode_ms = elapsed_ms(decode_start);
        check_cancelled(cancel)?;

        // 2. Detect (with cache).
        let detect_start = Instant::now();
        let (detected, mask, _mask_hash) = self.detect_or_cache(&image, &image_sha).await?;
        // Split tall stacked strips at mask gaps so OCR sees one text block per
        // crop, then drop boxes with no mask pixel inside (false positives).
        // Both steps run on cached detections too; the cache format is untouched.
        let detected = split_cached_regions(&mask, detected);
        let detected = filter_regions_by_mask(&mask, detected);
        timings.detect_ms = elapsed_ms(detect_start);
        check_cancelled(cancel)?;

        // 3. Upsert regions (preserving ids/edits for existing idx).
        let new_regions: Vec<NewRegion> = detected
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut nr = NewRegion::new(i as i32, r.bbox, r.class);
                nr.confidence = r.confidence;
                nr
            })
            .collect();
        let mut regions = store.upsert_regions(page_id, &new_regions)?;

        // 4. OCR (cache + per-region blocking tasks).
        let ocr_start = Instant::now();
        let mut ocr_jobs: Vec<(usize, String, image::RgbImage)> = Vec::new();
        let mut jp_by_pos: HashMap<usize, String> = HashMap::new();
        for (pos, region) in regions.iter().enumerate() {
            let padded = region.bbox.pad(4.0, page.width as f32, page.height as f32);
            let key = ocr_cache_key(&image_sha, &padded);
            if let Some(cached) = store.cache_get(&key)? {
                jp_by_pos.insert(pos, cached);
                continue;
            }
            if padded.is_empty() {
                jp_by_pos.insert(pos, String::new());
                continue;
            }
            let x1 = (padded.x1.floor().max(0.0)) as u32;
            let y1 = (padded.y1.floor().max(0.0)) as u32;
            let x2 = (padded.x2.ceil() as u32).min(page.width).max(x1 + 1);
            let y2 = (padded.y2.ceil() as u32).min(page.height).max(y1 + 1);
            let crop = image::imageops::crop_imm(&image, x1, y1, x2 - x1, y2 - y1).to_image();
            ocr_jobs.push((pos, key, crop));
        }
        if !ocr_jobs.is_empty() {
            check_cancelled(cancel)?;
            let Some(ocr) = self.inner.ocr.clone() else {
                return Err(Error::Other(
                    "manga-ocr model is not loaded (deferred engine and no OCR cache)".to_string(),
                ));
            };
            let mut handles = Vec::with_capacity(ocr_jobs.len());
            for (pos, key, crop) in ocr_jobs {
                let ocr = ocr.clone();
                handles.push((
                    pos,
                    key,
                    tokio::task::spawn_blocking(move || -> Result<String> {
                        Ok(ocr.recognize(&crop)?)
                    }),
                ));
            }
            for (pos, key, handle) in handles {
                let text = handle.await??;
                store.cache_put(&key, &text)?;
                jp_by_pos.insert(pos, text);
            }
        }
        for (pos, region) in regions.iter_mut().enumerate() {
            if let Some(text) = jp_by_pos.get(&pos) {
                let normalized = normalize_ocr_text(text);
                let jp = if normalized.is_empty() {
                    None
                } else {
                    Some(normalized)
                };
                // OCR output without kana, kanji or Latin letters needs no
                // translation: drop the text (and any stale Korean) so skipped
                // by translation, render and mask scoping. The original symbols
                // stay untouched on the page because inpainting never covers it.
                let symbol_only = jp
                    .as_deref()
                    .map(|s| !needs_translation(s))
                    .unwrap_or(false);
                let jp = if symbol_only { None } else { jp };
                store.update_region(
                    &region.id,
                    &RegionPatch {
                        jp: Some(jp.clone()),
                        ko: symbol_only.then_some(None),
                        ..Default::default()
                    },
                )?;
                region.jp = jp;
                if symbol_only {
                    region.ko = None;
                }
            }
        }
        store.update_page_status(page_id, PageStatus::OcrDone, None)?;
        timings.ocr_ms = elapsed_ms(ocr_start);
        emit(
            events,
            JobEvent::PageOcr {
                page: page.idx,
                page_id: page_id.to_string(),
                regions: regions.len(),
                ms: timings.ocr_ms,
            },
        );
        check_cancelled(cancel)?;

        // 5+6. Translate (LLM or cache) and clean background (cache / LaMa /
        // white-fill) overlap: the clean stage needs only image + mask, so
        // inpainting runs while the LLM request is in flight. Each stage
        // reports its own duration; `total_ms` stays wall-clock.
        //
        // The raw detector mask over-covers: it also marks text that ended up
        // with no translated region. Inpaint only the mask inside the regions
        // that are actual translation targets, so untranslated Japanese stays.
        let scoped_mask =
            scope_mask_to_regions(&mask, &translatable_boxes(&regions), MASK_SCOPE_PAD);
        let translate_stage =
            self.translate_stage(&book_id, &page, &mut regions, opts, cancel, events);
        let clean_stage =
            self.clean_stage(&image, &scoped_mask, &image_sha, opts.skip_inpaint, cancel);
        let ((translate_ms, cache_hit), (clean, inpaint_ms)) =
            overlap_stages(translate_stage, clean_stage).await?;
        timings.translate_ms = translate_ms;
        timings.inpaint_ms = inpaint_ms;
        check_cancelled(cancel)?;

        // 7. Typeset + save.
        let fresh_regions = store.list_regions(page_id)?;
        timings.typeset_ms = self
            .render_and_save(&page, &fresh_regions, &image, &clean)
            .await?;
        emit(
            events,
            JobEvent::PageRendered {
                page: page.idx,
                page_id: page_id.to_string(),
                ms: timings.typeset_ms,
            },
        );

        timings.total_ms = elapsed_ms(total_start);
        tracing::info!(
            page_id = %page_id,
            page_idx = page.idx,
            decode_ms = timings.decode_ms,
            detect_ms = timings.detect_ms,
            ocr_ms = timings.ocr_ms,
            translate_ms = timings.translate_ms,
            inpaint_ms = timings.inpaint_ms,
            typeset_ms = timings.typeset_ms,
            total_ms = timings.total_ms,
            cache_hit_translate = cache_hit,
            "page processed"
        );
        regions = fresh_regions;
        Ok(PageOutcome {
            page_id: page_id.to_string(),
            regions,
            timings,
            cache_hit_translate: cache_hit,
        })
    }

    /// Reuse a finished page.
    ///
    /// Returns the stored regions when the page is `Rendered`, `--force` is
    /// off, its original and both output files exist and the render cache
    /// entry for the current regions + font still points at the stored
    /// translated webp. Anything else returns `None` so the normal pipeline
    /// (re)computes the page. The page row is never modified here.
    async fn completed_page_fast_path(
        &self,
        page: &Page,
        opts: &PageOptions,
    ) -> Result<Option<Vec<Region>>> {
        if opts.force || page.status != PageStatus::Rendered {
            return Ok(None);
        }
        let cfg = self.config();
        let store = self.store();
        let (Some(translated_rel), Some(thumb_rel)) =
            (page.translated_path.as_deref(), page.thumb_path.as_deref())
        else {
            return Ok(None);
        };
        for rel in [page.image_path.as_str(), translated_rel, thumb_rel] {
            if tokio::fs::metadata(cfg.resolve_data_path(rel))
                .await
                .is_err()
            {
                return Ok(None);
            }
        }
        let regions = store.list_regions(&page.id)?;
        let key = render_cache_key_for(&page.id, &regions, &cfg.font_path);
        match store.cache_get(&key)? {
            Some(cached) if cached == translated_rel => Ok(Some(regions)),
            _ => Ok(None),
        }
    }

    /// Detector output (grouped regions + dilated mask), from cache when possible.
    async fn detect_or_cache(
        &self,
        image: &image::RgbImage,
        image_sha: &str,
    ) -> Result<(Vec<CachedRegion>, image::GrayImage, String)> {
        let cfg = self.config();
        let cache_key = detect_cache_key(image_sha);
        let masks_dir = cfg.cache_dir().join("masks");
        let mask_path_file = masks_dir.join(format!("{image_sha}.png"));

        if let Some(cached) = self.store().cache_get(&cache_key)? {
            if let Some(cached_regions) = parse_detect_cache(&cached) {
                if mask_path_file.is_file() {
                    let mask_file = mask_path_file.clone();
                    let loaded =
                        tokio::task::spawn_blocking(move || -> Option<image::GrayImage> {
                            image::open(&mask_file).ok().map(|d| d.to_luma8())
                        })
                        .await?;
                    if let Some(mask) = loaded {
                        if mask.width() == image.width() && mask.height() == image.height() {
                            let mask_hash = sha256_hex(mask.as_raw());
                            return Ok((cached_regions, mask, mask_hash));
                        }
                    }
                }
                tracing::warn!(image_sha = %image_sha, "detect cache hit without usable mask; re-detecting");
            }
        }

        let Some(detector) = self.inner.detector.clone() else {
            return Err(Error::Other(
                "detector model is not loaded (deferred engine and no detector cache)".to_string(),
            ));
        };
        let img = image.clone();
        let conf = cfg.detector_conf;
        let nms = cfg.detector_nms;
        let output =
            tokio::task::spawn_blocking(move || detector.detect(&img, conf, nms)).await??;
        let grouped = ml::group_and_order(output.regions, image.width(), image.height());
        let mask = ml::dilate_mask(&output.mask, 2);
        let mask_hash = sha256_hex(mask.as_raw());

        tokio::fs::create_dir_all(&masks_dir).await?;
        let mask_rel = format!("cache/masks/{image_sha}.png");
        tokio::fs::write(&mask_path_file, encode_png_gray(&mask)?).await?;

        let cached_regions: Vec<CachedRegion> = grouped
            .iter()
            .map(|r| CachedRegion {
                bbox: r.bbox,
                class: r.class,
                confidence: Some(r.confidence),
            })
            .collect();
        let value = serialize_detect_cache(&cached_regions, &mask_hash, &mask_rel);
        self.store().cache_put(&cache_key, &value)?;
        Ok((cached_regions, mask, mask_hash))
    }

    /// Translate the page's OCR'd regions (or serve them from the translation
    /// cache), write `ko` to the DB and record the translate stage time.
    /// Returns `(translate_ms, cache_hit)`.
    async fn translate_stage(
        &self,
        book_id: &str,
        page: &Page,
        regions: &mut [Region],
        opts: &PageOptions,
        cancel: &CancellationToken,
        events: Option<&EventSink>,
    ) -> Result<(u64, bool)> {
        let start = Instant::now();
        let store = self.store();
        let page_id = page.id.as_str();
        let target_positions: Vec<usize> = regions
            .iter()
            .enumerate()
            .filter(|(_, r)| r.jp.as_deref().map(needs_translation).unwrap_or(false))
            .map(|(i, _)| i)
            .collect();
        let mut cache_hit = false;
        if target_positions.is_empty() {
            store.update_page_status(page_id, PageStatus::Translated, None)?;
        } else {
            let targets: Vec<Region> = target_positions
                .iter()
                .map(|&i| regions[i].clone())
                .collect();
            let previous = self.previous_context(book_id, page.idx);
            let (translations, hit) = self
                .translate_targets(book_id, &targets, previous, opts.force, cancel)
                .await?;
            cache_hit = hit;
            let ko_by_id: HashMap<i64, String> = translations.into_iter().collect();
            for &pos in &target_positions {
                let idx = regions[pos].idx as i64;
                if let Some(ko) = ko_by_id.get(&idx) {
                    store.update_region(
                        &regions[pos].id,
                        &RegionPatch {
                            ko: Some(Some(ko.clone())),
                            ..Default::default()
                        },
                    )?;
                    regions[pos].ko = Some(ko.clone());
                }
            }
            store.update_page_status(page_id, PageStatus::Translated, None)?;
        }
        let ms = elapsed_ms(start);
        emit(
            events,
            JobEvent::PageTranslated {
                page: page.idx,
                page_id: page_id.to_string(),
                regions: target_positions.len(),
                cache_hit,
                ms,
            },
        );
        Ok((ms, cache_hit))
    }

    /// Clean background for the page, cancellable. Returns `(image, inpaint_ms)`.
    async fn clean_stage(
        &self,
        image: &image::RgbImage,
        mask: &image::GrayImage,
        image_sha: &str,
        skip_inpaint: bool,
        cancel: &CancellationToken,
    ) -> Result<(image::RgbImage, u64)> {
        let start = Instant::now();
        let clean = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            res = self.clean_background(image, mask, image_sha, skip_inpaint) => res?,
        };
        Ok((clean, elapsed_ms(start)))
    }

    /// Inpainted background, reusing the clean-background file cache.
    /// Falls back to a white-filled mask area when LaMa fails.
    ///
    /// Blocking work (white fill, PNG encode, cache write) runs on the
    /// blocking pool, and cache files are written atomically.
    async fn clean_background(
        &self,
        image: &image::RgbImage,
        mask: &image::GrayImage,
        image_sha: &str,
        skip_inpaint: bool,
    ) -> Result<image::RgbImage> {
        let cfg = self.config();
        let mask_hash = sha256_hex(mask.as_raw());
        let key = clean_bg_cache_key(image_sha, &mask_hash);
        let safe_key = key.replace(':', "_");
        let clean_dir = cfg.cache_dir().join("clean");
        let clean_path = clean_dir.join(format!("{safe_key}.png"));

        if clean_path.is_file() {
            let p = clean_path.clone();
            let loaded = tokio::task::spawn_blocking(move || -> Option<image::RgbImage> {
                image::open(&p).ok().map(|d| d.to_rgb8())
            })
            .await?;
            if let Some(img) = loaded {
                if img.width() == image.width() && img.height() == image.height() {
                    return Ok(img);
                }
            }
            tracing::warn!(path = %clean_path.display(), "clean bg cache unreadable or wrong size; re-inpainting");
        }

        // Nothing to erase: keep the page byte-identical and skip both LaMa
        // and the white-fill fallback (no work, so nothing is cached).
        let mask_empty = !mask.as_raw().iter().any(|&v| v > 0);
        if mask_empty {
            return Ok(image.clone());
        }
        if skip_inpaint {
            let bg = white_fill_async(image, mask).await?;
            return persist_clean_png(&clean_dir, &clean_path, bg).await;
        }

        let Some(lama) = self.inner.lama.clone() else {
            tracing::warn!(
                "lama model not loaded (deferred engine); falling back to white-filled mask area"
            );
            return white_fill_async(image, mask).await;
        };
        let img = image.clone();
        let mask_clone = mask.clone();
        let result = tokio::task::spawn_blocking(move || lama.inpaint(&img, &mask_clone)).await?;
        match result {
            Ok(bg) => persist_clean_png(&clean_dir, &clean_path, bg).await,
            Err(e) => {
                tracing::warn!(error = %e, "LaMa inpainting failed; falling back to white-filled mask area");
                white_fill_async(image, mask).await
            }
        }
    }

    /// Typeset current translations onto `clean`, save webp + thumbnail and
    /// record render outputs in the DB. Returns typeset duration in ms.
    async fn render_and_save(
        &self,
        page: &Page,
        regions: &[Region],
        original: &image::RgbImage,
        clean: &image::RgbImage,
    ) -> Result<u64> {
        let start = Instant::now();
        let cfg = self.config();
        let render_regions: Vec<translate_jap_render::RenderRegion> = regions
            .iter()
            .filter_map(|r| {
                if !should_render_region(r) {
                    return None;
                }
                let ko = r.ko.clone()?;
                Some(translate_jap_render::RenderRegion {
                    bbox: r.bbox,
                    ko,
                    class: r.class,
                    font_size: r.font_size,
                    bold: r.style.bold,
                })
            })
            .collect();
        let opts = translate_jap_render::RenderOptions {
            font_path: cfg.font_path.clone(),
            ..translate_jap_render::RenderOptions::default()
        };
        let clean_clone = restore_unchanged_regions(original, clean, regions);
        let (webp_bytes, thumb_bytes) =
            tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, Vec<u8>)> {
                let rendered =
                    translate_jap_render::render_page(&clean_clone, &render_regions, &opts)?;
                let webp = translate_jap_render::encode_webp(&rendered)?;
                let thumb_img = translate_jap_render::thumbnail(&rendered, 1280);
                let thumb = translate_jap_render::encode_webp(&thumb_img)?;
                Ok((webp, thumb))
            })
            .await??;

        let translated_rel = format!("books/{}/translated/{:03}.webp", page.book_id, page.idx);
        let thumb_rel = format!("books/{}/thumbs/{:03}.webp", page.book_id, page.idx);
        let translated_abs = cfg.resolve_data_path(&translated_rel);
        let thumb_abs = cfg.resolve_data_path(&thumb_rel);
        if let Some(parent) = translated_abs.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        if let Some(parent) = thumb_abs.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&translated_abs, &webp_bytes).await?;
        tokio::fs::write(&thumb_abs, &thumb_bytes).await?;
        self.store()
            .update_page_rendered(&page.id, &translated_rel, &thumb_rel)?;

        // Render cache record (key changes with any region/style edit).
        let key = render_cache_key_for(&page.id, regions, &cfg.font_path);
        let _ = self.store().cache_put(&key, &translated_rel);

        Ok(elapsed_ms(start))
    }

    /// Last (max 4) Korean lines of the previous page, for prompt context.
    fn previous_context(&self, book_id: &str, page_idx: i32) -> Vec<String> {
        if page_idx <= 0 {
            return Vec::new();
        }
        let store = self.store();
        let Some(prev_page) = store.get_page_by_idx(book_id, page_idx - 1).ok().flatten() else {
            return Vec::new();
        };
        let Ok(regions) = store.list_regions(&prev_page.id) else {
            return Vec::new();
        };
        let kos: Vec<String> = regions
            .into_iter()
            .filter_map(|r| r.ko.filter(|k| !k.trim().is_empty()))
            .collect();
        let start = kos.len().saturating_sub(4);
        kos[start..].to_vec()
    }

    /// Reference translations for `targets`: identical earlier lines of the book
    /// and, when the embedding model answers, similar ones. Best effort: any
    /// failure falls back to exact matches (or nothing) and never fails the page.
    async fn build_memory(&self, book_id: &str, targets: &[Region]) -> Vec<llm::MemoryItem> {
        let settings = &self.inner.memory;
        if !settings.enabled || targets.is_empty() {
            return Vec::new();
        }
        let exclude: std::collections::HashSet<String> =
            targets.iter().map(|r| r.page_id.clone()).collect();
        let pairs = match memory_pairs(self.store(), book_id, &exclude) {
            Ok(p) if !p.is_empty() => p,
            Ok(_) => return Vec::new(),
            Err(e) => {
                tracing::warn!(error = %e, "translation memory unavailable");
                return Vec::new();
            }
        };
        let texts: Vec<String> = targets
            .iter()
            .map(|r| r.jp.clone().unwrap_or_default())
            .collect();
        let plain_queries: Vec<llm::MemoryQuery> = texts
            .iter()
            .map(|t| llm::MemoryQuery {
                text: t.clone(),
                vector: None,
            })
            .collect();
        let plain_candidates: Vec<llm::MemoryCandidate> = pairs
            .iter()
            .map(|(src, dst)| llm::MemoryCandidate {
                src: src.clone(),
                dst: dst.clone(),
                vector: None,
            })
            .collect();
        match self.embed_for_memory(&texts, &pairs).await {
            Ok((query_vectors, candidate_vectors)) => {
                let queries: Vec<llm::MemoryQuery> = plain_queries
                    .into_iter()
                    .zip(query_vectors)
                    .map(|(q, v)| llm::MemoryQuery {
                        vector: Some(v),
                        ..q
                    })
                    .collect();
                let candidates: Vec<llm::MemoryCandidate> = plain_candidates
                    .into_iter()
                    .zip(candidate_vectors)
                    .map(|(c, v)| llm::MemoryCandidate {
                        vector: Some(v),
                        ..c
                    })
                    .collect();
                llm::select_memory(&queries, &candidates)
            }
            Err(e) => {
                tracing::warn!(error = %e, "embeddings unavailable; using exact translation-memory matches only");
                llm::select_memory(&plain_queries, &plain_candidates)
            }
        }
    }

    /// Vectors for the page's source lines and for each memory candidate. Candidate
    /// vectors come from the KV cache; the missing ones are embedded together with
    /// the page lines in one request and cached.
    async fn embed_for_memory(
        &self,
        queries: &[String],
        pairs: &[(String, String)],
    ) -> Result<(Vec<Vec<f32>>, Vec<Vec<f32>>)> {
        let model = &self.inner.memory.embed_model;
        let mut candidate_vectors: Vec<Option<Vec<f32>>> = Vec::with_capacity(pairs.len());
        let mut missing: Vec<String> = Vec::new();
        for (src, _) in pairs {
            let cached = self
                .store()
                .cache_get(&embed_cache_key(model, src))?
                .and_then(|v| decode_vector(&v));
            if cached.is_none() && !missing.contains(src) {
                missing.push(src.clone());
            }
            candidate_vectors.push(cached);
        }
        let mut batch: Vec<String> = queries.to_vec();
        batch.extend(missing.iter().cloned());
        let mut vectors = self
            .inner
            .ollama
            .embed(model, &batch)
            .await
            .map_err(|e| Error::Other(format!("embed failed: {e}")))?;
        let fresh = vectors.split_off(queries.len());
        let query_vectors = vectors;
        for (text, vector) in missing.iter().zip(fresh) {
            let _ = self
                .store()
                .cache_put(&embed_cache_key(model, text), &encode_vector(&vector));
            for (i, (src, _)) in pairs.iter().enumerate() {
                if src == text && candidate_vectors[i].is_none() {
                    candidate_vectors[i] = Some(vector.clone());
                }
            }
        }
        let candidate_vectors = candidate_vectors
            .into_iter()
            .map(|v| v.ok_or_else(|| Error::Other("missing candidate embedding".into())))
            .collect::<Result<Vec<_>>>()?;
        Ok((query_vectors, candidate_vectors))
    }

    /// Translate `targets` through the LLM (or translation cache).
    /// Returns `(region_idx, ko)` pairs plus whether the cache was hit.
    async fn translate_targets(
        &self,
        book_id: &str,
        targets: &[Region],
        previous: Vec<String>,
        force: bool,
        cancel: &CancellationToken,
    ) -> Result<(Vec<(i64, String)>, bool)> {
        check_cancelled(cancel)?;
        let texts: Vec<String> = targets
            .iter()
            .map(|r| r.jp.clone().unwrap_or_default())
            .collect();
        let glossary_items: Vec<llm::GlossaryItem> = self
            .store()
            .list_glossary_for_book(book_id)?
            .into_iter()
            .map(|g| llm::GlossaryItem {
                src: g.src,
                dst: g.dst,
            })
            .collect();
        let matched = llm::match_glossary(&glossary_items, &texts);
        let input = llm::PageInput {
            regions: targets
                .iter()
                .map(|r| llm::RegionInput {
                    id: r.idx as i64,
                    jp: collapse_repeats(&r.jp.clone().unwrap_or_default()),
                    class: r.class.as_str().to_string(),
                })
                .collect(),
            glossary: matched,
            previous,
            memory: Vec::new(),
        };
        let expected_ids: Vec<i64> = input.regions.iter().map(|r| r.id).collect();
        let cache_key = llm::cache_key(&self.inner.config.ollama_model, &input);

        if !force {
            if let Some(cached) = self.store().cache_get(&cache_key)? {
                if let Some(hit) = parse_cached_translations(&cached, &expected_ids) {
                    return Ok((hit, true));
                }
                tracing::warn!(key = %cache_key, "translation cache value unusable; re-translating");
            }
        }

        // Reference translations of identical/similar earlier lines (not part of
        // the cache key, so a cache hit above never pays for the lookup).
        let mut input = input;
        input.memory = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            memory = self.build_memory(book_id, targets) => memory,
        };

        // Single in-flight LLM request across all pages/jobs.
        let permit = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            permit = self.inner.llm_semaphore.clone().acquire_owned() => {
                permit.map_err(|_| Error::Other("llm semaphore closed".into()))?
            }
        };
        let outcome = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            res = llm::translate_page(&self.inner.ollama, &input) => res?,
        };
        drop(permit);

        let translations: Vec<(i64, String)> = outcome
            .translations
            .into_iter()
            .map(|t| (t.id, t.ko.trim().to_string()))
            .filter(|(_, ko)| !ko.is_empty())
            .collect();
        let _ = self
            .store()
            .cache_put(&cache_key, &serialize_translations(&translations));
        Ok((translations, false))
    }

    /// Translate a whole book range with pipeline overlap.
    ///
    /// Pages are streamed through `process_page` with
    /// `buffered(pipeline_window)` so detection/OCR of page N+1 overlaps the
    /// LLM wait of page N; the shared semaphore keeps LLM concurrency at 1.
    /// Per-page failures are counted and emitted, never abort the batch.
    #[allow(clippy::too_many_arguments)]
    pub async fn translate_book_with_progress(
        &self,
        book_id: &str,
        from_idx: i32,
        to_idx: i32,
        opts: &PageOptions,
        cancel: &CancellationToken,
        events: Option<EventSink>,
        progress: Option<ProgressCallback>,
    ) -> Result<BatchSummary> {
        let store = self.store().clone();
        let pages: Vec<Page> = store
            .list_pages(book_id)?
            .into_iter()
            .filter(|p| p.idx >= from_idx && p.idx <= to_idx)
            .collect();
        let total = pages.len();
        let done_counter = Arc::new(AtomicUsize::new(0));
        let failed_counter = Arc::new(AtomicUsize::new(0));
        let window = self.config().pipeline_window.max(1);

        enum PageResult {
            Done(PageOutcome),
            Failed,
            Cancelled,
        }

        let results: Vec<PageResult> = futures::stream::iter(pages)
            .map(|page| {
                let engine = self.clone();
                let opts = *opts;
                let cancel = cancel.clone();
                let events = events.clone();
                let progress = progress.clone();
                let done_counter = done_counter.clone();
                let failed_counter = failed_counter.clone();
                async move {
                    if cancel.is_cancelled() {
                        return PageResult::Cancelled;
                    }
                    emit(
                        events.as_ref(),
                        JobEvent::PageStarted {
                            page: page.idx,
                            page_id: page.id.clone(),
                        },
                    );
                    if let Some(cb) = &progress {
                        cb(&BatchProgress {
                            done: done_counter.load(AtomicOrdering::SeqCst),
                            failed: failed_counter.load(AtomicOrdering::SeqCst),
                            current_page: Some(page.idx),
                        });
                    }
                    match engine
                        .process_page_with_events(&page.id, &opts, &cancel, events.as_ref())
                        .await
                    {
                        Ok(outcome) => {
                            let done = done_counter.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                            if let Some(cb) = &progress {
                                cb(&BatchProgress {
                                    done,
                                    failed: failed_counter.load(AtomicOrdering::SeqCst),
                                    current_page: Some(page.idx),
                                });
                            }
                            PageResult::Done(outcome)
                        }
                        Err(e) if matches!(e, Error::Cancelled) || cancel.is_cancelled() => {
                            PageResult::Cancelled
                        }
                        Err(e) => {
                            emit(
                                events.as_ref(),
                                JobEvent::PageFailed {
                                    page: page.idx,
                                    page_id: page.id.clone(),
                                    error: e.to_string(),
                                },
                            );
                            let failed = failed_counter.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                            if let Some(cb) = &progress {
                                cb(&BatchProgress {
                                    done: done_counter.load(AtomicOrdering::SeqCst),
                                    failed,
                                    current_page: Some(page.idx),
                                });
                            }
                            PageResult::Failed
                        }
                    }
                }
            })
            .buffered(window)
            .collect()
            .await;

        let mut done = 0usize;
        let mut failed = 0usize;
        let mut cancelled = cancel.is_cancelled();
        let mut timings = Vec::new();
        for r in results {
            match r {
                PageResult::Done(outcome) => {
                    done += 1;
                    let page_idx = store
                        .get_page(&outcome.page_id)
                        .map(|p| p.idx)
                        .unwrap_or(-1);
                    timings.push(PageTimings {
                        page_id: outcome.page_id.clone(),
                        page_idx,
                        timings: outcome.timings,
                        cache_hit_translate: outcome.cache_hit_translate,
                    });
                }
                PageResult::Failed => failed += 1,
                PageResult::Cancelled => cancelled = true,
            }
        }
        tracing::info!(
            book_id = %book_id,
            total = total,
            done = done,
            failed = failed,
            cancelled = cancelled,
            "batch finished"
        );
        Ok(BatchSummary {
            total,
            done,
            failed,
            cancelled,
            timings,
        })
    }

    /// Translate a page range (see [`Self::translate_book_with_progress`]).
    pub async fn translate_book(
        &self,
        book_id: &str,
        from_idx: i32,
        to_idx: i32,
        opts: &PageOptions,
        cancel: &CancellationToken,
        events: Option<EventSink>,
    ) -> Result<BatchSummary> {
        self.translate_book_with_progress(book_id, from_idx, to_idx, opts, cancel, events, None)
            .await
    }

    /// Re-render a page from its current translations without any LLM call:
    /// reuses (or rebuilds) the clean background and typesets the stored `ko`.
    pub async fn rerender_page(&self, page_id: &str) -> Result<translate_jap_core::PageDetail> {
        let cancel = CancellationToken::new();
        match self.rerender_work(page_id, &cancel).await {
            Ok(detail) => Ok(detail),
            Err(e) => {
                self.mark_failed(page_id, &e, &cancel);
                Err(e)
            }
        }
    }

    async fn rerender_work(
        &self,
        page_id: &str,
        cancel: &CancellationToken,
    ) -> Result<translate_jap_core::PageDetail> {
        check_cancelled(cancel)?;
        let cfg = self.config();
        let page = self.store().get_page(page_id)?;
        let bytes = tokio::fs::read(cfg.resolve_data_path(&page.image_path)).await?;
        let image_sha = sha256_hex(&bytes);
        let image = tokio::task::spawn_blocking(
            move || -> std::result::Result<image::RgbImage, image::ImageError> {
                Ok(image::load_from_memory(&bytes)?.to_rgb8())
            },
        )
        .await??;
        // Detection is only used to (re)build the mask/clean background;
        // stored regions are never touched by a rerender.
        let (_detected, mask, _hash) = self.detect_or_cache(&image, &image_sha).await?;
        check_cancelled(cancel)?;
        let clean = self
            .clean_background(&image, &mask, &image_sha, false)
            .await?;
        let regions = self.store().list_regions(page_id)?;
        self.render_and_save(&page, &regions, &image, &clean)
            .await?;
        self.store().get_page_detail(page_id)
    }

    /// Re-translate one region (or the whole page when `region_id` is `None`)
    /// and re-render. Single-region mode sends only that region to the LLM.
    pub async fn retranslate_page(
        &self,
        page_id: &str,
        region_id: Option<&str>,
        force: bool,
    ) -> Result<translate_jap_core::PageDetail> {
        let cancel = CancellationToken::new();
        match self
            .retranslate_work(page_id, region_id, force, &cancel)
            .await
        {
            Ok(detail) => Ok(detail),
            Err(e) => {
                // Only mark page as failed for genuine pipeline errors.
                // Input validation errors (InvalidInput) must not change
                // the page status to failed; the caller should handle the
                // error without altering the otherwise valid page state.
                if !matches!(e, Error::InvalidInput(_)) {
                    self.mark_failed(page_id, &e, &cancel);
                }
                Err(e)
            }
        }
    }

    async fn retranslate_work(
        &self,
        page_id: &str,
        region_id: Option<&str>,
        force: bool,
        cancel: &CancellationToken,
    ) -> Result<translate_jap_core::PageDetail> {
        let store = self.store().clone();
        let detail = store.get_page_detail(page_id)?;
        let page = detail.page.clone();

        match region_id {
            Some(rid) => {
                let region = detail
                    .regions
                    .iter()
                    .find(|r| r.id == rid)
                    .ok_or_else(|| Error::invalid("region does not belong to this page"))?
                    .clone();
                if region
                    .jp
                    .as_deref()
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true)
                {
                    return Err(Error::invalid(
                        "region has no OCR text yet; run a full translation first",
                    ));
                }
                let (translations, _) = self
                    .translate_targets(
                        &page.book_id,
                        std::slice::from_ref(&region),
                        Vec::new(),
                        force,
                        cancel,
                    )
                    .await?;
                if let Some((_, ko)) = translations.iter().find(|(id, _)| *id == region.idx as i64)
                {
                    store.update_region(
                        &region.id,
                        &RegionPatch {
                            ko: Some(Some(ko.clone())),
                            ..Default::default()
                        },
                    )?;
                }
                store.update_page_status(page_id, PageStatus::Translated, None)?;
            }
            None => {
                let targets: Vec<Region> = detail
                    .regions
                    .iter()
                    .filter(|r| r.jp.as_deref().map(needs_translation).unwrap_or(false))
                    .cloned()
                    .collect();
                if targets.is_empty() {
                    // Nothing OCR'd yet: fall back to the full pipeline.
                    let opts = PageOptions {
                        force,
                        skip_inpaint: false,
                    };
                    self.process_page(page_id, &opts, cancel).await?;
                    return store.get_page_detail(page_id);
                }
                let previous = self.previous_context(&page.book_id, page.idx);
                let (translations, _) = self
                    .translate_targets(&page.book_id, &targets, previous, force, cancel)
                    .await?;
                let ko_by_id: HashMap<i64, String> = translations.into_iter().collect();
                for region in &targets {
                    if let Some(ko) = ko_by_id.get(&(region.idx as i64)) {
                        store.update_region(
                            &region.id,
                            &RegionPatch {
                                ko: Some(Some(ko.clone())),
                                ..Default::default()
                            },
                        )?;
                    }
                }
                store.update_page_status(page_id, PageStatus::Translated, None)?;
            }
        }

        self.rerender_work(page_id, cancel).await
    }
}

/// Translate a batch on `engine` (free-function form of
/// [`PageEngine::translate_book`]).
pub async fn translate_book(
    engine: &PageEngine,
    book_id: &str,
    from_idx: i32,
    to_idx: i32,
    opts: &PageOptions,
    cancel: &CancellationToken,
    events: Option<EventSink>,
) -> Result<BatchSummary> {
    engine
        .translate_book(book_id, from_idx, to_idx, opts, cancel, events)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_cache_roundtrip_aligned_to_expected() {
        let value = serialize_translations(&[(2, "둘".into()), (0, "하나".into())]);
        let parsed = parse_cached_translations(&value, &[0, 2]).unwrap();
        assert_eq!(parsed, vec![(0, "하나".to_string()), (2, "둘".to_string())]);
        assert!(
            parse_cached_translations(&value, &[0, 1]).is_none(),
            "missing id"
        );
        assert!(parse_cached_translations("not json", &[0]).is_none());
        assert!(
            parse_cached_translations(r#"{"translations":[{"id":0,"ko":""}]}"#, &[0]).is_none()
        );
        let bare = r#"[{"id":5,"ko":"다섯"}]"#;
        assert_eq!(parse_cached_translations(bare, &[5]).unwrap()[0].1, "다섯");
    }

    #[test]
    fn detect_cache_roundtrip() {
        let regions = vec![
            CachedRegion {
                bbox: BBox::new(1.0, 2.0, 30.0, 40.0),
                class: RegionClass::Narration,
                confidence: Some(0.75),
            },
            CachedRegion {
                bbox: BBox::new(50.0, 60.0, 90.0, 100.0),
                class: RegionClass::Speech,
                confidence: None,
            },
        ];
        let value = serialize_detect_cache(&regions, "maskhash", "cache/masks/x.png");
        let parsed = parse_detect_cache(&value).unwrap();
        assert_eq!(parsed, regions);
        assert!(parse_detect_cache("{}").is_none());
    }

    #[test]
    fn white_fill_only_touches_mask() {
        let img = image::RgbImage::from_pixel(3, 1, image::Rgb([10, 10, 10]));
        let mut mask = image::GrayImage::new(3, 1);
        mask.put_pixel(1, 0, image::Luma([255]));
        let out = white_fill_mask(&img, &mask);
        assert_eq!(out.get_pixel(0, 0).0, [10, 10, 10]);
        assert_eq!(out.get_pixel(1, 0).0, [255, 255, 255]);
        assert_eq!(out.get_pixel(2, 0).0, [10, 10, 10]);
    }

    #[test]
    fn batch_summary_json_shape() {
        let summary = BatchSummary {
            total: 2,
            done: 1,
            failed: 1,
            cancelled: false,
            timings: vec![PageTimings {
                page_id: "p1".into(),
                page_idx: 0,
                timings: Timings {
                    total_ms: 42,
                    ..Default::default()
                },
                cache_hit_translate: true,
            }],
        };
        let v = serde_json::to_value(&summary).unwrap();
        assert_eq!(v["total"], 2);
        assert_eq!(v["timings"][0]["cache_hit_translate"], true);
        assert_eq!(v["timings"][0]["timings"]["total_ms"], 42);
    }

    #[test]
    fn page_options_default_no_force() {
        let opts = PageOptions::default();
        assert!(!opts.force && !opts.skip_inpaint);
    }

    #[tokio::test]
    async fn retranslate_invalid_region_id_preserves_page_status() {
        // When retranslate_page receives an invalid region_id (one that does
        // not belong to the page), it should return an InvalidInput error
        // without changing the page status to 'failed'. This test verifies
        // that invariant.
        let root = std::env::temp_dir().join(format!(
            "tj-pipe-re-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let cfg = AppConfig {
            data_dir: root.join("data"),
            models_dir: root.join("data/models"),
            ollama_base_url: "http://127.0.0.1:1".to_string(),
            ..AppConfig::default()
        };
        // Use ingest_path to create a book with a page
        let base = root.join("books");
        let _ = std::fs::create_dir_all(base.join("book"));
        // Create a minimal valid PNG for the page image
        let img = image::RgbImage::from_pixel(100, 100, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(base.join("book").join("1.png"), &buf).unwrap();

        let config = AppConfig {
            data_dir: base.join("data"),
            models_dir: base.join("data/models"),
            ..AppConfig::default()
        };
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let book =
            crate::ingest::ingest_path(&config, &store, &base.join("book").join("1.png"), None)
                .unwrap();

        let page = store.list_pages(&book.id).unwrap().first().unwrap().clone();
        let page_id = page.id.clone();

        // Build the engine with deferred mode
        let engine = crate::pipeline::PageEngine::load_deferred(cfg, store.clone()).unwrap();

        // retranslate with a region_id that does not exist on this page - should get InvalidInput
        let result = engine
            .retranslate_page(&page_id, Some("nonexistent-region-id"), false)
            .await;

        // The error should be InvalidInput (region does not belong to this page)
        // and the page status should remain Translated, NOT Failed
        assert!(
            result.is_err(),
            "retranslate should fail for invalid region_id"
        );
        let err = result.unwrap_err();
        // Check it's an Error::InvalidInput
        let is_invalid = matches!(err, Error::InvalidInput(_));
        assert!(is_invalid, "expected InvalidInput error, got {:?}", err);

        // Verify page status is still Translated, not Failed
        let page = store.get_page(&page_id).unwrap();
        assert_eq!(
            page.status,
            translate_jap_core::PageStatus::Pending,
            "page status should remain Pending after invalid retranslate input"
        );
    }

    fn deferred_engine(tag: &str) -> (PageEngine, Store, AppConfig) {
        let root = std::env::temp_dir().join(format!(
            "tj-pipe-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let cfg = AppConfig {
            data_dir: root.join("data"),
            models_dir: root.join("data/models"),
            ollama_base_url: "http://127.0.0.1:1".to_string(),
            ..AppConfig::default()
        };
        let store = Store::open_in_memory().unwrap();
        let engine = PageEngine::load_deferred(cfg.clone(), store.clone()).unwrap();
        assert!(!engine.models_loaded(), "temp models_dir must be deferred");
        (engine, store, cfg)
    }

    fn core_region(page_id: &str, idx: i32, jp: &str) -> Region {
        Region {
            id: format!("r{idx}"),
            page_id: page_id.to_string(),
            idx,
            bbox: BBox::new(0.0, 0.0, 10.0, 10.0),
            class: RegionClass::Speech,
            jp: Some(jp.to_string()),
            ko: None,
            font_size: None,
            style: Default::default(),
            confidence: None,
        }
    }

    #[tokio::test]
    async fn process_page_cancelled_token_leaves_page_unfailed() {
        let (engine, store, _cfg) = deferred_engine("cancel");
        let book = store.create_book("T", None).unwrap();
        let page = store
            .insert_page_parts(&book.id, 0, "books/x/pages/000.png", 10, 10)
            .unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = engine
            .process_page(&page.id, &PageOptions::default(), &cancel)
            .await;
        assert!(matches!(err, Err(Error::Cancelled)), "got: {err:?}");
        assert_eq!(
            store.get_page(&page.id).unwrap().status,
            PageStatus::Pending,
            "cancellation must not mark the page failed"
        );
    }

    #[tokio::test]
    async fn process_page_missing_page_is_not_found() {
        let (engine, _store, _cfg) = deferred_engine("missing");
        let err = engine
            .process_page(
                "no-such-page",
                &PageOptions::default(),
                &CancellationToken::new(),
            )
            .await;
        assert!(matches!(err, Err(Error::NotFound(_))), "got: {err:?}");
    }

    // -- translation memory ------------------------------------------------

    fn seed_page_with_pairs(
        store: &Store,
        book_id: &str,
        idx: i32,
        pairs: &[(&str, Option<&str>)],
    ) -> String {
        let page = store
            .insert_page_parts(book_id, idx, &format!("books/x/pages/{idx:03}.png"), 10, 10)
            .unwrap();
        let regions: Vec<NewRegion> = pairs
            .iter()
            .enumerate()
            .map(|(i, (jp, ko))| {
                let mut r = NewRegion::new(
                    i as i32,
                    BBox::new(0.0, 0.0, 10.0, 10.0),
                    RegionClass::Speech,
                );
                r.jp = Some(jp.to_string());
                r.ko = ko.map(str::to_string);
                r
            })
            .collect();
        store.upsert_regions(&page.id, &regions).unwrap();
        page.id
    }

    #[test]
    fn memory_enabled_parses_the_env_value() {
        assert!(parse_memory_enabled(None));
        for on in ["1", "on", "true", "yes", "", " 1 "] {
            assert!(parse_memory_enabled(Some(on)), "{on:?}");
        }
        for off in ["0", "off", "OFF", "false", "No", " 0 "] {
            assert!(!parse_memory_enabled(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn memory_pairs_collects_translated_regions_of_other_pages_of_the_same_book() {
        let store = Store::open_in_memory().unwrap();
        let book = store.create_book("A", None).unwrap();
        let other = store.create_book("B", None).unwrap();
        let p0 = seed_page_with_pairs(
            &store,
            &book.id,
            0,
            &[
                ("逃げろ！", Some("도망쳐!")),
                ("未訳", None),
                ("空訳", Some("  ")),
            ],
        );
        let p1 = seed_page_with_pairs(&store, &book.id, 1, &[("逃げろ！", Some("달아나!"))]);
        seed_page_with_pairs(&store, &other.id, 0, &[("別の本", Some("다른 책"))]);

        let exclude: std::collections::HashSet<String> = [p1.clone()].into();
        let pairs = memory_pairs(&store, &book.id, &exclude).unwrap();
        assert_eq!(pairs, vec![("逃げろ！".to_string(), "도망쳐!".to_string())]);
        let none: std::collections::HashSet<String> = [p0, p1].into();
        assert!(memory_pairs(&store, &book.id, &none).unwrap().is_empty());
    }

    #[test]
    fn embedding_vectors_round_trip_and_cache_keys_depend_on_model_and_text() {
        let v = vec![0.25_f32, -1.5, 3.0];
        assert_eq!(decode_vector(&encode_vector(&v)), Some(v));
        assert_eq!(decode_vector("not json"), None);
        assert_ne!(
            embed_cache_key("bge-m3", "あ"),
            embed_cache_key("bge-m3", "い")
        );
        assert_ne!(
            embed_cache_key("bge-m3", "あ"),
            embed_cache_key("other", "あ")
        );
        assert_eq!(
            embed_cache_key("bge-m3", "あ"),
            embed_cache_key("bge-m3", "あ")
        );
    }

    #[tokio::test]
    async fn build_memory_returns_exact_pairs_even_when_embeddings_fail() {
        // The Ollama port is closed, so every embed call fails: exact matches stay.
        let (engine, store, _cfg) = deferred_engine("tm-exact");
        let book = store.create_book("T", None).unwrap();
        seed_page_with_pairs(
            &store,
            &book.id,
            0,
            &[
                ("逃げろ！", Some("도망쳐!")),
                ("関係ない", Some("상관없어")),
            ],
        );
        let p1 = seed_page_with_pairs(&store, &book.id, 1, &[("逃げろ！", None)]);
        let target = core_region(&p1, 0, "逃げろ！");
        let started = std::time::Instant::now();
        let memory = engine.build_memory(&book.id, &[target]).await;
        assert_eq!(
            memory,
            vec![llm::MemoryItem {
                src: "逃げろ！".into(),
                dst: "도망쳐!".into()
            }]
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn build_memory_is_empty_without_candidates_or_targets() {
        let (engine, store, _cfg) = deferred_engine("tm-empty");
        let book = store.create_book("T", None).unwrap();
        let p0 = seed_page_with_pairs(&store, &book.id, 0, &[("逃げろ！", None)]);
        assert!(engine
            .build_memory(&book.id, &[core_region(&p0, 0, "逃げろ！")])
            .await
            .is_empty());
        assert!(engine.build_memory(&book.id, &[]).await.is_empty());
    }

    // -- OCR repeat collapsing ---------------------------------------------

    #[test]
    fn collapse_repeats_shortens_long_single_char_runs() {
        let long = "あ".repeat(199);
        assert_eq!(collapse_repeats(&long), "ああああ");
        assert_eq!(
            collapse_repeats(&format!("ああ、{}っ", "あ".repeat(60))),
            "ああ、ああああっ"
        );
    }

    #[test]
    fn collapse_repeats_shortens_repeated_short_units() {
        assert_eq!(collapse_repeats(&"いやいや".repeat(10)), "いやいやいやいや");
        assert_eq!(collapse_repeats(&"ハ".repeat(150)), "ハハハハ");
    }

    #[test]
    fn collapse_repeats_keeps_ordinary_text_untouched() {
        for t in [
            "こんにちは",
            "ははは",
            "ああああ",
            "……っ",
            "えっ?!",
            "",
            "山姫が逃げろ！",
        ] {
            assert_eq!(collapse_repeats(t), t, "{t:?}");
        }
        assert_eq!(collapse_repeats("..........."), "....");
    }

    #[test]
    fn collapse_repeats_is_idempotent_and_never_longer() {
        for t in [
            "あ".repeat(50),
            "ああ、".repeat(9),
            "abcabcabcabcabcabc".to_string(),
        ] {
            let once = collapse_repeats(&t);
            assert!(once.chars().count() <= t.chars().count());
            assert_eq!(collapse_repeats(&once), once);
        }
    }

    #[tokio::test]
    async fn translate_targets_sends_collapsed_repeats_to_the_llm() {
        // A cache entry stored for the collapsed text is hit by a region whose
        // OCR text is a 199-char run, so the LLM sees the collapsed form.
        let (engine, store, cfg) = deferred_engine("collapse");
        let region = core_region("p0", 0, &"あ".repeat(199));
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "ああああ".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(0, "아아아아".to_string())]),
            )
            .unwrap();
        let (translations, hit) = engine
            .translate_targets(
                "book-x",
                &[region],
                vec![],
                false,
                &CancellationToken::new(),
            )
            .await
            .expect("collapsed text must hit the cache");
        assert!(hit);
        assert_eq!(translations, vec![(0, "아아아아".to_string())]);
    }

    #[tokio::test]
    async fn translate_targets_cache_hit_skips_llm() {
        let (engine, store, cfg) = deferred_engine("cachehit");
        let region = core_region("p0", 0, "こんにちは");
        // Rebuild the exact PageInput translate_targets will construct
        // (no glossary entries, no previous context) and seed its cache key.
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(0, "안녕하세요".to_string())]),
            )
            .unwrap();

        let (translations, hit) = engine
            .translate_targets(
                "book-x",
                &[region],
                vec![],
                false,
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(hit, "seeded cache must hit without any LLM call");
        assert_eq!(translations, vec![(0, "안녕하세요".to_string())]);
    }

    #[tokio::test]
    async fn translate_targets_cancelled_token_errors_before_llm() {
        let (engine, _store, _cfg) = deferred_engine("txcancel");
        let region = core_region("p0", 0, "こんにちは");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let err = engine
            .translate_targets("book-x", &[region], vec![], false, &cancel)
            .await;
        assert!(matches!(err, Err(Error::Cancelled)), "got: {err:?}");
    }

    #[test]
    fn previous_context_takes_last_four_korean_lines() {
        let (engine, store, _cfg) = deferred_engine("prevctx");
        let book = store.create_book("T", None).unwrap();
        let page0 = store
            .insert_page_parts(&book.id, 0, "0.png", 10, 10)
            .unwrap();
        let page1 = store
            .insert_page_parts(&book.id, 1, "1.png", 10, 10)
            .unwrap();
        let _ = page1;
        let kos = ["하나", "둘", "", "셋", "넷", "다섯", "여섯"];
        let new_regions: Vec<NewRegion> = kos
            .iter()
            .enumerate()
            .map(|(i, _)| {
                NewRegion::new(i as i32, BBox::new(0.0, 0.0, 5.0, 5.0), RegionClass::Speech)
            })
            .collect();
        let regions = store.upsert_regions(&page0.id, &new_regions).unwrap();
        for (region, ko) in regions.iter().zip(kos.iter()) {
            if !ko.is_empty() {
                store
                    .update_region(
                        &region.id,
                        &RegionPatch {
                            ko: Some(Some((*ko).to_string())),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }
        }
        assert_eq!(
            engine.previous_context(&book.id, 1),
            vec![
                "셋".to_string(),
                "넷".to_string(),
                "다섯".to_string(),
                "여섯".to_string()
            ]
        );
        assert!(
            engine.previous_context(&book.id, 0).is_empty(),
            "first page has no previous"
        );
    }

    #[test]
    fn render_cache_key_stable_and_sensitive_to_ko_and_font() {
        let region = core_region("p0", 0, "jp");
        let mut region_ko = region.clone();
        region_ko.ko = Some("안녕".to_string());
        let font = std::path::Path::new("assets/fonts/NotoSansKR-Variable.ttf");
        let other_font = std::path::Path::new("assets/fonts/Other.ttf");
        let k1 = render_cache_key_for("p0", &[region_ko.clone()], font);
        assert_eq!(k1, render_cache_key_for("p0", &[region_ko.clone()], font));
        let mut changed = region_ko.clone();
        changed.ko = Some("다른 번역".to_string());
        assert_ne!(k1, render_cache_key_for("p0", &[changed], font));
        assert_ne!(k1, render_cache_key_for("p0", &[region_ko], other_font));
        assert_ne!(k1, render_cache_key_for("p1", &[region], font));
    }

    #[tokio::test]
    async fn translate_targets_force_bypasses_translation_cache() {
        // force: true must skip the translation cache lookup and go to the
        // LLM. The LLM is unreachable in the test environment (closed
        // port), so the call must fail rather than return the cached hit.
        let (engine, store, cfg) = deferred_engine("forcecache");
        let region = core_region("p0", 0, "こんにちは");
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(0, "안녕하세요".to_string())]),
            )
            .unwrap();

        let err = engine
            .translate_targets("book-x", &[region], vec![], true, &CancellationToken::new())
            .await;
        assert!(
            err.is_err(),
            "force=true must not use the seeded cache: {err:?}"
        );
    }

    #[tokio::test]
    async fn translate_targets_cache_value_with_unexpected_ids_is_not_a_hit() {
        // A cache entry whose id set does not match the requested regions
        // must not count as a hit; the engine has to re-translate.
        let (engine, store, cfg) = deferred_engine("cachemismatch");
        let region = core_region("p0", 0, "こんにちは");
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(7, "잘못된 캐시 값".to_string())]),
            )
            .unwrap();

        let err = engine
            .translate_targets(
                "book-x",
                &[region],
                vec![],
                false,
                &CancellationToken::new(),
            )
            .await;
        // The mismatch must not be reported as a cache hit; the (unavailable)
        // LLM call then fails, so the call errors out.
        assert!(err.is_err(), "mismatched cache must not be used: {err:?}");
    }

    #[tokio::test]
    async fn batch_continues_after_first_page_failure() {
        // Page 0 references a missing image file (fails fast), page 1 has a
        // valid PNG but no ML models (fails later). The batch must still
        // attempt/record page 1 instead of aborting on page 0's error.
        let (engine, store, cfg) = deferred_engine("batchiso");
        let book = store.create_book("Batch Iso", None).unwrap();
        store
            .insert_page_parts(&book.id, 0, "books/b/pages/000.png", 4, 4)
            .unwrap();
        store
            .insert_page_parts(&book.id, 1, "books/b/pages/001.png", 4, 4)
            .unwrap();
        // Write the image for page 1 only (the data dir path used by the
        // store is `<data_dir>/books/b/pages/001.png`).
        let img = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        let abs = cfg.resolve_data_path("books/b/pages/001.png");
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&abs, &buf).unwrap();

        let opts = PageOptions::default();
        let cancel = CancellationToken::new();
        let summary = engine
            .translate_book(&book.id, 0, 1, &opts, &cancel, None)
            .await
            .unwrap();
        assert_eq!(summary.total, 2, "batch must see both pages");
        assert_eq!(summary.done, 0);
        assert_eq!(summary.failed, 2, "both pages fail in deferred mode");
        assert!(!summary.cancelled);
        // The second page must have been attempted (recorded as failed),
        // not left pending because the batch aborted on page 0.
        for page in store.list_pages(&book.id).unwrap() {
            assert_eq!(
                page.status,
                translate_jap_core::PageStatus::Failed,
                "page {} must be attempted",
                page.idx
            );
        }
    }

    fn unique_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tj-pipe-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn overlap_stages_runs_both_futures_concurrently() {
        // Each stage waits on a 2-party barrier. Sequential execution would
        // deadlock, so the timeout turns an un-overlapped run into a failure.
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let b1 = barrier.clone();
        let b2 = barrier.clone();
        let translate = async move {
            b1.wait().await;
            Ok::<_, Error>(1u8)
        };
        let clean = async move {
            b2.wait().await;
            Ok::<_, Error>(2u8)
        };
        let res = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            overlap_stages(translate, clean),
        )
        .await
        .expect("stages must run concurrently (barrier deadlocked)");
        assert_eq!(res.unwrap(), (1u8, 2u8));
    }

    #[tokio::test]
    async fn overlap_stages_translate_error_still_lets_clean_finish() {
        let clean_done = Arc::new(AtomicUsize::new(0));
        let flag = clean_done.clone();
        let translate = async { Err::<u8, Error>(Error::Other("boom".into())) };
        let clean = async move {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            flag.fetch_add(1, AtomicOrdering::SeqCst);
            Ok::<_, Error>(7u8)
        };
        let res = overlap_stages(translate, clean).await;
        assert!(
            matches!(&res, Err(Error::Other(m)) if m == "boom"),
            "translate error must be returned: {res:?}"
        );
        assert_eq!(
            clean_done.load(AtomicOrdering::SeqCst),
            1,
            "clean background must finish (and cache) even when translation fails"
        );
    }

    #[tokio::test]
    async fn overlap_stages_clean_error_is_returned_when_translate_ok() {
        let translate = async { Ok::<_, Error>(3u8) };
        let clean = async { Err::<u8, Error>(Error::Other("clean io".into())) };
        let res = overlap_stages(translate, clean).await;
        assert!(
            matches!(&res, Err(Error::Other(m)) if m == "clean io"),
            "clean error must propagate: {res:?}"
        );
    }

    #[tokio::test]
    async fn overlap_stages_cancellation_returns_cancelled() {
        let cancel = CancellationToken::new();
        let c1 = cancel.clone();
        let c2 = cancel.clone();
        let translate = async move {
            c1.cancelled().await;
            Err::<u8, Error>(Error::Cancelled)
        };
        let clean = async move {
            c2.cancelled().await;
            Err::<u8, Error>(Error::Cancelled)
        };
        let canceller = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            canceller.cancel();
        });
        let res = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            overlap_stages(translate, clean),
        )
        .await
        .expect("cancellation must end both stages");
        assert!(matches!(res, Err(Error::Cancelled)), "got: {res:?}");
    }

    #[tokio::test]
    async fn persist_clean_png_matches_sync_encoder_and_leaves_no_temp_files() {
        let dir = unique_dir("persist");
        let path = dir.join("key_1.png");
        let img = image::RgbImage::from_fn(17, 9, |x, y| {
            image::Rgb([(x * 10) as u8, (y * 20) as u8, 77])
        });
        let expected = encode_png_rgb(&img).unwrap();

        let returned = persist_clean_png(&dir, &path, img.clone()).await.unwrap();
        assert_eq!(returned.as_raw(), img.as_raw(), "image must be handed back");

        let on_disk = std::fs::read(&path).unwrap();
        assert_eq!(on_disk, expected, "offloaded PNG must be byte-identical");
        let decoded = image::load_from_memory(&on_disk).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (17, 9));
        assert_eq!(decoded.as_raw(), img.as_raw());

        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(entries.len(), 1, "no temp files may remain after a write");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_existing_file_without_temp_leftovers() {
        let dir = unique_dir("atomic");
        let path = dir.join("cache.png");
        std::fs::write(&path, b"old-contents").unwrap();
        write_atomic(&path, b"new-contents").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new-contents");
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["cache.png".to_string()], "temp file leaked");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Seed detector/OCR/translation caches and a source image so that
    /// `process_page` runs fully on a deferred engine (no ONNX, no LLM).
    fn seed_page(
        store: &Store,
        cfg: &AppConfig,
        book_id: &str,
        idx: i32,
        jp: &str,
        cached_ko: Option<&str>,
    ) -> Page {
        let rel = format!("books/{book_id}/pages/{idx:03}.png");
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_pixel(40, 40, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&abs, &buf).unwrap();
        let sha = sha256_hex(&buf);

        let page = store.insert_page_parts(book_id, idx, &rel, 40, 40).unwrap();

        let bbox = BBox::new(2.0, 2.0, 20.0, 20.0);
        let mut mask = image::GrayImage::new(40, 40);
        for y in 2..20 {
            for x in 2..20 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let masks_dir = cfg.cache_dir().join("masks");
        std::fs::create_dir_all(&masks_dir).unwrap();
        mask.save_with_format(
            masks_dir.join(format!("{sha}.png")),
            image::ImageFormat::Png,
        )
        .unwrap();
        let detect = serialize_detect_cache(
            &[CachedRegion {
                bbox,
                class: RegionClass::Speech,
                confidence: None,
            }],
            "maskhash",
            &format!("cache/masks/{sha}.png"),
        );
        store.cache_put(&detect_cache_key(&sha), &detect).unwrap();

        let padded = bbox.pad(4.0, 40.0, 40.0);
        store.cache_put(&ocr_cache_key(&sha, &padded), jp).unwrap();

        if let Some(ko) = cached_ko {
            let input = llm::PageInput {
                regions: vec![llm::RegionInput {
                    id: 0,
                    jp: jp.to_string(),
                    class: "speech".to_string(),
                }],
                glossary: vec![],
                previous: vec![],
                memory: Vec::new(),
            };
            let key = llm::cache_key(&cfg.ollama_model, &input);
            store
                .cache_put(&key, &serialize_translations(&[(0, ko.to_string())]))
                .unwrap();
        }
        page
    }

    /// Needs the local (git-ignored) font asset, so it is opt-in:
    /// `cargo test -p translate-jap-server -- --ignored overlapped_success`.
    #[tokio::test]
    #[ignore = "requires assets/fonts/NotoSansKR-Variable.ttf (git-ignored local asset)"]
    async fn process_page_overlapped_success_renders_done_with_clean_and_translation() {
        let (_engine0, store, cfg0) = deferred_engine("overlap-ok");
        let font = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/fonts/NotoSansKR-Variable.ttf");
        let cfg = AppConfig {
            font_path: font,
            ..cfg0
        };
        let engine = PageEngine::load_deferred(cfg.clone(), store.clone()).unwrap();
        let book = store.create_book("Overlap OK", None).unwrap();
        let page = seed_page(&store, &cfg, &book.id, 0, "こんにちは", Some("안녕하세요"));
        let (tx, mut rx) = broadcast::channel::<JobEvent>(64);

        let outcome = engine
            .process_page_with_events(
                &page.id,
                &PageOptions::default(),
                &CancellationToken::new(),
                Some(&tx),
            )
            .await
            .unwrap();

        assert!(outcome.cache_hit_translate);
        let stored = store.get_page(&page.id).unwrap();
        assert_eq!(stored.status, PageStatus::Rendered);
        assert!(stored.error.is_none());
        let translated = cfg.resolve_data_path(stored.translated_path.as_deref().unwrap());
        assert!(translated.is_file(), "rendered webp must exist");
        // Deferred engine (no LaMa): the white-fill background is used for
        // the render and is not cached, so only the render output is checked.
        assert_eq!(outcome.regions[0].ko.as_deref(), Some("안녕하세요"));

        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        let pos_t = events
            .iter()
            .position(|e| matches!(e, JobEvent::PageTranslated { .. }))
            .expect("PageTranslated emitted");
        let pos_r = events
            .iter()
            .position(|e| matches!(e, JobEvent::PageRendered { .. }))
            .expect("PageRendered emitted");
        assert!(pos_t < pos_r, "PageTranslated must precede PageRendered");

        let t = &outcome.timings;
        assert!(
            t.total_ms >= t.translate_ms.max(t.inpaint_ms),
            "total wall clock must cover each overlapped stage: {t:?}"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_translation_failure_keeps_clean_cache_and_marks_failed() {
        // No translation cache and the LLM endpoint is closed, so the
        // translate stage fails while the clean stage still completes.
        let (engine, store, cfg) = deferred_engine("overlap-fail");
        let book = store.create_book("Overlap Fail", None).unwrap();
        let page = seed_page(&store, &cfg, &book.id, 0, "こんにちは", None);

        let err = engine
            .process_page(&page.id, &PageOptions::default(), &CancellationToken::new())
            .await;
        assert!(err.is_err(), "translation must fail: {err:?}");

        let stored = store.get_page(&page.id).unwrap();
        assert_eq!(stored.status, PageStatus::Failed);
        assert!(stored.error.is_some(), "error must be stored");
        assert!(stored.translated_path.is_none(), "no render on failure");
        // No LaMa model here, so the white-fill fallback is not cached; the
        // clean stage must still have completed without leaving temp files.
        let clean_dir = cfg.cache_dir().join("clean");
        if clean_dir.exists() {
            for entry in std::fs::read_dir(&clean_dir).unwrap() {
                let name = entry.unwrap().file_name().to_string_lossy().to_string();
                assert!(!name.starts_with('.'), "temp file leaked: {name}");
            }
        }
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    // ---- mask/region consistency helpers ----

    fn filled_mask(w: u32, h: u32, rects: &[(u32, u32, u32, u32)]) -> image::GrayImage {
        let mut m = image::GrayImage::new(w, h);
        for &(x1, y1, x2, y2) in rects {
            for y in y1..y2 {
                for x in x1..x2 {
                    m.put_pixel(x, y, image::Luma([255]));
                }
            }
        }
        m
    }

    fn count_nonzero(m: &image::GrayImage) -> usize {
        m.as_raw().iter().filter(|&&v| v > 0).count()
    }

    /// Cache path `clean_background` uses for `image_sha` + `mask`.
    fn clean_cache_path(
        cfg: &AppConfig,
        image_sha: &str,
        mask: &image::GrayImage,
    ) -> std::path::PathBuf {
        let key = clean_bg_cache_key(image_sha, &sha256_hex(mask.as_raw()));
        cfg.cache_dir()
            .join("clean")
            .join(format!("{}.png", key.replace(':', "_")))
    }

    #[test]
    fn mask_filter_removes_region_without_mask_pixels() {
        // The p1 false positive: a bbox that sits on an empty part of the
        // mask must not reach OCR/translation/render.
        let mask = filled_mask(40, 40, &[(2, 2, 20, 20)]);
        let covered = CachedRegion {
            bbox: BBox::new(2.0, 2.0, 20.0, 20.0),
            class: RegionClass::Speech,
            confidence: None,
        };
        let uncovered = CachedRegion {
            bbox: BBox::new(25.0, 25.0, 38.0, 38.0),
            class: RegionClass::Speech,
            confidence: None,
        };
        let kept = filter_regions_by_mask(&mask, vec![covered.clone(), uncovered]);
        assert_eq!(kept, vec![covered]);
    }

    #[test]
    fn mask_filter_keeps_region_with_one_mask_pixel() {
        let mut mask = image::GrayImage::new(10, 10);
        mask.put_pixel(5, 5, image::Luma([1]));
        let region = CachedRegion {
            bbox: BBox::new(4.0, 4.0, 6.0, 6.0),
            class: RegionClass::Speech,
            confidence: None,
        };
        let kept = filter_regions_by_mask(&mask, vec![region.clone()]);
        assert_eq!(kept, vec![region], "a single non-zero mask pixel keeps it");
        assert_eq!(
            mask_pixels_in_bbox(&mask, &BBox::new(4.0, 4.0, 6.0, 6.0)),
            1
        );
    }

    #[test]
    fn mask_pixels_in_bbox_handles_empty_and_out_of_bounds_boxes() {
        let mask = filled_mask(10, 10, &[(0, 0, 4, 4)]);
        assert_eq!(
            mask_pixels_in_bbox(&mask, &BBox::new(0.0, 0.0, 0.0, 0.0)),
            0
        );
        assert_eq!(
            mask_pixels_in_bbox(&mask, &BBox::new(20.0, 20.0, 30.0, 30.0)),
            0
        );
        assert_eq!(
            mask_pixels_in_bbox(&mask, &BBox::new(-5.0, -5.0, 2.0, 2.0)),
            4
        );
        // The box is clamped to the mask bounds (9,9 is the last pixel).
        assert_eq!(
            mask_pixels_in_bbox(&mask, &BBox::new(0.0, 0.0, 100.0, 100.0)),
            16
        );
    }

    #[test]
    fn scope_mask_keeps_only_pixels_inside_padded_region_boxes() {
        let mask = filled_mask(30, 20, &[(0, 0, 10, 10), (20, 10, 28, 18)]);
        let scoped = scope_mask_to_regions(&mask, &[BBox::new(2.0, 2.0, 10.0, 10.0)], 2.0);
        assert_eq!(count_nonzero(&scoped), 10 * 10, "first cluster stays");
        assert_eq!(scoped.get_pixel(5, 5).0[0], 255);
        assert_eq!(scoped.get_pixel(0, 0).0[0], 255, "pad is included");
        assert_eq!(
            scoped.get_pixel(1, 1).0[0],
            255,
            "pad pixel from the mask kept"
        );
        assert_eq!(scoped.get_pixel(12, 12).0[0], 0, "outside the padded box");
        assert_eq!(scoped.get_pixel(20, 12).0[0], 0, "other cluster is dropped");
        assert_eq!(scoped.dimensions(), mask.dimensions());
    }

    #[test]
    fn scope_mask_preserves_mask_values_inside_boxes() {
        let mut mask = image::GrayImage::new(10, 10);
        mask.put_pixel(5, 5, image::Luma([7]));
        mask.put_pixel(1, 1, image::Luma([200]));
        let scoped = scope_mask_to_regions(&mask, &[BBox::new(4.0, 4.0, 6.0, 6.0)], 0.0);
        assert_eq!(
            scoped.get_pixel(5, 5).0[0],
            7,
            "values are preserved, not binarized"
        );
        assert_eq!(scoped.get_pixel(1, 1).0[0], 0);
    }

    #[test]
    fn scope_mask_pad_is_clamped_to_page_bounds() {
        let mask = filled_mask(20, 20, &[(0, 0, 20, 20)]);
        let scoped = scope_mask_to_regions(&mask, &[BBox::new(0.0, 0.0, 5.0, 5.0)], MASK_SCOPE_PAD);
        // Padded box (0,0,7,7) clamped into the page: 7x7 pixels.
        assert_eq!(count_nonzero(&scoped), 7 * 7);
        assert_eq!(scoped.get_pixel(6, 6).0[0], 255);
        assert_eq!(scoped.get_pixel(7, 7).0[0], 0);
    }

    #[test]
    fn scope_mask_without_targets_is_empty() {
        let mask = filled_mask(10, 10, &[(0, 0, 10, 10)]);
        let scoped = scope_mask_to_regions(&mask, &[], MASK_SCOPE_PAD);
        assert_eq!(count_nonzero(&scoped), 0);
    }

    #[test]
    fn translatable_boxes_exclude_regions_without_japanese_text() {
        let mut none = core_region("p0", 0, "");
        none.jp = None;
        let mut blank = core_region("p0", 1, "");
        blank.jp = Some("   ".to_string());
        let mut japanese = core_region("p0", 2, "こんにちは");
        japanese.bbox = BBox::new(5.0, 5.0, 15.0, 15.0);
        assert_eq!(translatable_boxes(&[none, blank]), Vec::<BBox>::new());
        assert_eq!(translatable_boxes(&[japanese.clone()]), vec![japanese.bbox]);
    }

    // --- OCR text cleanup: repeated marks and symbol-only regions ---

    #[test]
    fn normalize_ocr_text_collapses_repeated_long_vowel_mark() {
        // p3 r7: the trailing ー column OCR'd as a 195-char run that buried
        // the actual sentence.
        let raw = format!("時には夜になってからも{}", "ー".repeat(195));
        let out = normalize_ocr_text(&raw);
        assert_eq!(out, "時には夜になってからもーー");
        assert!(out.chars().count() < raw.chars().count() / 10);
    }

    #[test]
    fn normalize_ocr_text_preserves_intended_text() {
        // Ellipses, small kana, symbols, numbers and Latin must survive.
        for s in [
            "いったい......",
            "あ......ああ...っ",
            "はっ",
            "ママ♪",
            "33",
            "A1",
            "け・・・元気",
            "……",
            "ジェーン・ドウ",
        ] {
            assert_eq!(normalize_ocr_text(s), s, "must stay unchanged: {s:?}");
        }
    }

    #[test]
    fn normalize_ocr_text_caps_very_long_repeats() {
        // 100+ copies of one mark are OCR noise, but a <=6 dot ellipsis is not.
        assert_eq!(normalize_ocr_text(&".".repeat(120)), "......");
        assert_eq!(normalize_ocr_text(&"ー".repeat(120)), "ーー");
        assert_eq!(normalize_ocr_text(&"・".repeat(40)), "・・・");
        assert_eq!(normalize_ocr_text(&"…".repeat(10)), "………");
        assert_eq!(normalize_ocr_text("............っ"), "......っ");
        assert_eq!(normalize_ocr_text("あ......ああ...っ"), "あ......ああ...っ");
    }

    #[test]
    fn normalize_ocr_text_strips_zero_width_and_trims() {
        assert_eq!(
            normalize_ocr_text("\u{200b}  こんにちは\u{3000}\u{feff}"),
            "こんにちは"
        );
        assert_eq!(normalize_ocr_text(" \u{200d}\t\n"), "");
        assert_eq!(normalize_ocr_text(""), "");
    }

    #[test]
    fn symbol_only_ocr_text_is_not_translatable() {
        for s in ["・・・・・・・・", "...", "……", "~~~", "!", "ーー", "♪"] {
            assert!(!needs_translation(s), "{s:?} has no translatable character");
        }
        for s in ["っ", "A1", "こんにちは", "ママ♪", "漢字"] {
            assert!(needs_translation(s), "{s:?} must stay translatable");
        }
        assert!(!needs_translation("33"));
    }

    #[test]
    fn needs_translation_requires_kana_kanji_or_latin_letters() {
        for text in ["33", "123", "♪", "…", "!?", "ーー"] {
            assert!(!needs_translation(text), "{text:?} must be preserved");
        }
        for text in ["はっ", "東京", "abc", "A1"] {
            assert!(needs_translation(text), "{text:?} has translatable text");
        }
    }

    #[test]
    fn equal_translation_text_restores_original_pixels_and_is_not_rendered() {
        let original = image::RgbImage::from_pixel(8, 8, image::Rgb([21, 32, 43]));
        let clean = image::RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255]));
        let region = core_region("p0", 0, "♪");
        let mut same = region.clone();
        same.bbox = BBox::new(1.0, 1.0, 5.0, 5.0);
        same.jp = Some("♪".into());
        same.ko = Some(" ♪ ".into());
        let restored = restore_unchanged_regions(&original, &clean, &[same.clone()]);
        assert_eq!(restored.get_pixel(3, 3).0, [21, 32, 43]);
        assert_eq!(restored.get_pixel(7, 7).0, [255, 255, 255]);
        assert!(!should_render_region(&same));
        let changed = Region {
            ko: Some("노래".into()),
            ..same
        };
        assert!(should_render_region(&changed));
    }

    #[test]
    fn matching_ignores_spacing_and_punctuation_but_not_text() {
        assert!(translation_matches_source(" ♪ 33 ", "♪33"));
        assert!(!translation_matches_source("노래", "♪"));
        assert!(!translation_matches_source("abc", "abd"));
    }

    #[test]
    fn mask_scope_uses_two_pixel_padding_and_clamps_edges() {
        let mask = filled_mask(20, 20, &[(0, 0, 20, 20)]);
        let scoped = scope_mask_to_regions(&mask, &[BBox::new(0.0, 0.0, 5.0, 5.0)], MASK_SCOPE_PAD);
        assert_eq!(count_nonzero(&scoped), 7 * 7);
        assert_eq!(scoped.get_pixel(6, 6).0[0], 255);
        assert_eq!(scoped.get_pixel(7, 7).0[0], 0);
        let empty = scope_mask_to_regions(&mask, &[], MASK_SCOPE_PAD);
        assert_eq!(count_nonzero(&empty), 0);
    }

    #[test]
    fn scope_mask_keeps_author_text_outside_the_numbered_region() {
        // p33-like: the raw detector mask covers the whole author note but
        // the only translated region is the page number '33'.
        let mask = filled_mask(100, 200, &[(0, 0, 100, 200)]);
        let number_region = BBox::new(10.0, 10.0, 30.0, 20.0);
        let scoped = scope_mask_to_regions(&mask, &[number_region], MASK_SCOPE_PAD);
        assert_eq!(scoped.get_pixel(12, 12).0[0], 255, "'33' is kept");
        assert_eq!(
            scoped.get_pixel(80, 150).0[0],
            0,
            "author text far from the region must survive"
        );
        assert_eq!(count_nonzero(&scoped), 24 * 14, "only the padded region");
    }

    #[test]
    fn clean_cache_key_changes_with_the_scoped_mask() {
        let mask = filled_mask(30, 30, &[(2, 2, 8, 8), (20, 20, 28, 28)]);
        let a = scope_mask_to_regions(&mask, &[BBox::new(2.0, 2.0, 8.0, 8.0)], 0.0);
        let b = scope_mask_to_regions(&mask, &[BBox::new(20.0, 20.0, 28.0, 28.0)], 0.0);
        let hash = |m: &image::GrayImage| sha256_hex(m.as_raw());
        assert_ne!(hash(&a), hash(&b));
        assert_ne!(hash(&mask), hash(&a), "raw mask key must not collide");
        assert_ne!(
            clean_bg_cache_key("img", &hash(&a)),
            clean_bg_cache_key("img", &hash(&b))
        );
        assert_eq!(
            clean_bg_cache_key("img", &hash(&a)),
            clean_bg_cache_key("img", &hash(&a)),
            "deterministic"
        );
    }

    #[tokio::test]
    async fn clean_background_empty_mask_keeps_original_and_writes_no_cache() {
        let (engine, _store, cfg) = deferred_engine("emptymask");
        let img = image::RgbImage::from_fn(8, 8, |x, y| image::Rgb([x as u8, y as u8, 7]));
        let mask = image::GrayImage::new(8, 8);
        let out = engine
            .clean_background(&img, &mask, "emptysha", false)
            .await
            .unwrap();
        assert_eq!(
            out.as_raw(),
            img.as_raw(),
            "nothing to erase: the page must stay byte-identical"
        );
        assert!(
            !clean_cache_path(&cfg, "emptysha", &mask).is_file(),
            "no inpaint work means no clean cache entry"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn clean_background_nonempty_mask_white_fills_and_caches() {
        let (engine, _store, cfg) = deferred_engine("nonemptymask");
        let img = image::RgbImage::from_pixel(8, 8, image::Rgb([10, 20, 30]));
        let mut mask = image::GrayImage::new(8, 8);
        mask.put_pixel(1, 2, image::Luma([255]));
        let out = engine
            .clean_background(&img, &mask, "nonemptysha", true)
            .await
            .unwrap();
        assert_eq!(out.get_pixel(1, 2).0, [255, 255, 255]);
        assert_eq!(out.get_pixel(0, 0).0, [10, 20, 30]);
        assert!(clean_cache_path(&cfg, "nonemptysha", &mask).is_file());
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_drops_detected_region_without_mask_coverage() {
        // Wiring check: the detector cache still holds both regions, but the
        // region whose bbox has zero mask pixels must never be upserted.
        let (engine, store, cfg) = deferred_engine("maskfilter");
        let book = store.create_book("Mask Filter", None).unwrap();
        let rel = format!("books/{}/pages/000.png", book.id);
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_pixel(40, 40, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&abs, &buf).unwrap();
        let sha = sha256_hex(&buf);
        let page = store.insert_page_parts(&book.id, 0, &rel, 40, 40).unwrap();

        let mask = filled_mask(40, 40, &[(2, 2, 20, 20)]);
        let masks_dir = cfg.cache_dir().join("masks");
        std::fs::create_dir_all(&masks_dir).unwrap();
        mask.save_with_format(
            masks_dir.join(format!("{sha}.png")),
            image::ImageFormat::Png,
        )
        .unwrap();
        let covered = BBox::new(2.0, 2.0, 20.0, 20.0);
        let uncovered = BBox::new(25.0, 25.0, 38.0, 38.0);
        let detect = serialize_detect_cache(
            &[
                CachedRegion {
                    bbox: covered,
                    class: RegionClass::Speech,
                    confidence: None,
                },
                CachedRegion {
                    bbox: uncovered,
                    class: RegionClass::Speech,
                    confidence: None,
                },
            ],
            "maskhash",
            &format!("cache/masks/{sha}.png"),
        );
        store.cache_put(&detect_cache_key(&sha), &detect).unwrap();
        store
            .cache_put(
                &ocr_cache_key(&sha, &covered.pad(4.0, 40.0, 40.0)),
                "こんにちは",
            )
            .unwrap();

        // Translation is uncached and the LLM port is closed, so the page
        // fails after regions/OCR were written.
        let started = std::time::Instant::now();
        let err = engine
            .process_page(&page.id, &PageOptions::default(), &CancellationToken::new())
            .await;
        assert!(
            err.is_err(),
            "expected the unreachable LLM to fail: {err:?}"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "connection retries must not sleep in tests: {:?}",
            started.elapsed()
        );

        let regions = store.list_regions(&page.id).unwrap();
        assert_eq!(
            regions.len(),
            1,
            "zero-coverage region must be dropped before upsert"
        );
        assert_eq!(regions[0].bbox, covered);
        assert_eq!(regions[0].jp.as_deref(), Some("こんにちは"));
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_scopes_clean_mask_to_translated_regions() {
        // Wiring check: with skip_inpaint the clean background is cached; its
        // key must come from the region-scoped mask, not the raw detector mask.
        let (engine, store, cfg) = deferred_engine("maskscope");
        let book = store.create_book("Mask Scope", None).unwrap();
        let rel = format!("books/{}/pages/000.png", book.id);
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_pixel(40, 40, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&abs, &buf).unwrap();
        let sha = sha256_hex(&buf);
        let page = store.insert_page_parts(&book.id, 0, &rel, 40, 40).unwrap();

        // Mask under the region plus a far cluster that belongs to no region.
        let mask = filled_mask(40, 40, &[(2, 2, 20, 20), (30, 30, 38, 38)]);
        let masks_dir = cfg.cache_dir().join("masks");
        std::fs::create_dir_all(&masks_dir).unwrap();
        mask.save_with_format(
            masks_dir.join(format!("{sha}.png")),
            image::ImageFormat::Png,
        )
        .unwrap();
        let bbox = BBox::new(2.0, 2.0, 20.0, 20.0);
        let detect = serialize_detect_cache(
            &[CachedRegion {
                bbox,
                class: RegionClass::Speech,
                confidence: None,
            }],
            "maskhash",
            &format!("cache/masks/{sha}.png"),
        );
        store.cache_put(&detect_cache_key(&sha), &detect).unwrap();
        store
            .cache_put(
                &ocr_cache_key(&sha, &bbox.pad(4.0, 40.0, 40.0)),
                "こんにちは",
            )
            .unwrap();
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(0, "안녕하세요".to_string())]),
            )
            .unwrap();

        let opts = PageOptions {
            skip_inpaint: true,
            ..Default::default()
        };
        // Rendering still needs the (git-ignored) font asset, so the page
        // ends failed after the clean stage has been written.
        let err = engine
            .process_page(&page.id, &opts, &CancellationToken::new())
            .await;
        assert!(
            err.is_err(),
            "expected the missing font to fail render: {err:?}"
        );

        let scoped = scope_mask_to_regions(&mask, &[bbox], MASK_SCOPE_PAD);
        let scoped_path = clean_cache_path(&cfg, &sha, &scoped);
        let raw_path = clean_cache_path(&cfg, &sha, &mask);
        assert_ne!(scoped_path, raw_path, "scope must change the clean key");
        assert!(
            scoped_path.is_file(),
            "clean cache must be keyed by the scoped mask"
        );
        assert!(
            !raw_path.is_file(),
            "the raw detector mask must not drive the clean cache"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_splits_tall_detected_strip_at_mask_gap() {
        // Wiring check: the detector cache holds one tall strip with two mask
        // bands. OCR must run on the two split boxes, so the page gets two
        // regions with the OCR text cached for each split bbox.
        let (engine, store, cfg) = deferred_engine("tallsplit");
        let book = store.create_book("Tall Split", None).unwrap();
        let rel = format!("books/{}/pages/000.png", book.id);
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_pixel(100, 400, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&abs, &buf).unwrap();
        let sha = sha256_hex(&buf);
        let page = store
            .insert_page_parts(&book.id, 0, &rel, 100, 400)
            .unwrap();

        // Two stacked bubbles with a 100px empty run between them.
        let mask = filled_mask(100, 400, &[(10, 50, 60, 150), (10, 250, 60, 350)]);
        let masks_dir = cfg.cache_dir().join("masks");
        std::fs::create_dir_all(&masks_dir).unwrap();
        mask.save_with_format(
            masks_dir.join(format!("{sha}.png")),
            image::ImageFormat::Png,
        )
        .unwrap();
        let strip = BBox::new(10.0, 20.0, 60.0, 380.0);
        let detect = serialize_detect_cache(
            &[CachedRegion {
                bbox: strip,
                class: RegionClass::Speech,
                confidence: None,
            }],
            "maskhash",
            &format!("cache/masks/{sha}.png"),
        );
        store.cache_put(&detect_cache_key(&sha), &detect).unwrap();

        let top = BBox::new(10.0, 50.0, 60.0, 150.0);
        let bottom = BBox::new(10.0, 250.0, 60.0, 350.0);
        store
            .cache_put(&ocr_cache_key(&sha, &top.pad(4.0, 100.0, 400.0)), "いち")
            .unwrap();
        store
            .cache_put(&ocr_cache_key(&sha, &bottom.pad(4.0, 100.0, 400.0)), "に")
            .unwrap();

        // Translation is uncached and the LLM port is closed, so the page
        // fails after regions/OCR were written.
        let started = std::time::Instant::now();
        let err = engine
            .process_page(&page.id, &PageOptions::default(), &CancellationToken::new())
            .await;
        assert!(
            err.is_err(),
            "expected the unreachable LLM to fail: {err:?}"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "connection retries must not sleep in tests: {:?}",
            started.elapsed()
        );

        let regions = store.list_regions(&page.id).unwrap();
        assert_eq!(
            regions.len(),
            2,
            "tall strip must become two regions: {regions:?}"
        );
        assert_eq!(regions[0].bbox, top);
        assert_eq!(regions[0].jp.as_deref(), Some("いち"));
        assert_eq!(regions[1].bbox, bottom);
        assert_eq!(regions[1].jp.as_deref(), Some("に"));
        assert!(
            regions.iter().all(|r| r.confidence.is_none()),
            "cached confidence option must be preserved"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_skips_symbol_only_ocr_region() {
        // Wiring check: a region whose OCR text is only punctuation must not
        // reach the LLM, the renderer or the scoped inpaint mask, while the
        // real text region next to it keeps working.
        let (engine, store, cfg) = deferred_engine("symbolonly");
        let book = store.create_book("Symbol Only", None).unwrap();
        let rel = format!("books/{}/pages/000.png", book.id);
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_pixel(40, 40, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&abs, &buf).unwrap();
        let sha = sha256_hex(&buf);
        let page = store.insert_page_parts(&book.id, 0, &rel, 40, 40).unwrap();

        let mask = filled_mask(40, 40, &[(2, 2, 20, 20), (22, 22, 38, 38)]);
        let masks_dir = cfg.cache_dir().join("masks");
        std::fs::create_dir_all(&masks_dir).unwrap();
        mask.save_with_format(
            masks_dir.join(format!("{sha}.png")),
            image::ImageFormat::Png,
        )
        .unwrap();
        let text_bbox = BBox::new(2.0, 2.0, 20.0, 20.0);
        let symbol_bbox = BBox::new(22.0, 22.0, 38.0, 38.0);
        let detect = serialize_detect_cache(
            &[
                CachedRegion {
                    bbox: text_bbox,
                    class: RegionClass::Speech,
                    confidence: None,
                },
                CachedRegion {
                    bbox: symbol_bbox,
                    class: RegionClass::Speech,
                    confidence: None,
                },
            ],
            "maskhash",
            &format!("cache/masks/{sha}.png"),
        );
        store.cache_put(&detect_cache_key(&sha), &detect).unwrap();
        store
            .cache_put(
                &ocr_cache_key(&sha, &text_bbox.pad(4.0, 40.0, 40.0)),
                "こんにちは",
            )
            .unwrap();
        store
            .cache_put(
                &ocr_cache_key(&sha, &symbol_bbox.pad(4.0, 40.0, 40.0)),
                "・・・・・・・・",
            )
            .unwrap();
        // Only the real text region is sent to the LLM; its answer is cached.
        let input = llm::PageInput {
            regions: vec![llm::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let key = llm::cache_key(&cfg.ollama_model, &input);
        store
            .cache_put(
                &key,
                &serialize_translations(&[(0, "안녕하세요".to_string())]),
            )
            .unwrap();

        let opts = PageOptions {
            skip_inpaint: true,
            ..Default::default()
        };
        let err = engine
            .process_page(&page.id, &opts, &CancellationToken::new())
            .await;
        assert!(
            err.is_err(),
            "expected the missing font to fail render: {err:?}"
        );

        let regions = store.list_regions(&page.id).unwrap();
        assert_eq!(regions.len(), 2, "{regions:?}");
        let real = regions.iter().find(|r| r.bbox == text_bbox).unwrap();
        assert_eq!(real.jp.as_deref(), Some("こんにちは"));
        assert_eq!(real.ko.as_deref(), Some("안녕하세요"));
        let symbol = regions.iter().find(|r| r.bbox == symbol_bbox).unwrap();
        assert_eq!(symbol.jp, None, "symbol-only OCR text must be dropped");
        assert_eq!(symbol.ko, None, "nothing may be rendered for it");

        // Inpainting stays scoped to the region that was actually translated.
        let scoped = scope_mask_to_regions(&mask, &[text_bbox], MASK_SCOPE_PAD);
        assert!(
            clean_cache_path(&cfg, &sha, &scoped).is_file(),
            "clean cache must be keyed by the scoped mask"
        );
        assert!(
            !clean_cache_path(&cfg, &sha, &mask).is_file(),
            "the symbol-only region must not widen the clean mask"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    // ---- completed-page fast path ----

    /// Insert a page whose original file exists but is deliberately not a
    /// decodable image: only a path that never decodes it can succeed.
    fn seed_fast_path_page(
        store: &Store,
        cfg: &AppConfig,
        book_id: &str,
        idx: i32,
        regions: &[(&str, &str)],
    ) -> Page {
        let rel = format!("books/{book_id}/pages/{idx:03}.png");
        let abs = cfg.resolve_data_path(&rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, b"not a decodable image").unwrap();
        let page = store.insert_page_parts(book_id, idx, &rel, 40, 40).unwrap();
        let new_regions: Vec<NewRegion> = regions
            .iter()
            .enumerate()
            .map(|(i, (jp, ko))| {
                let mut nr = NewRegion::new(
                    i as i32,
                    BBox::new(2.0, 2.0, 20.0, 20.0),
                    RegionClass::Speech,
                );
                nr.jp = Some((*jp).to_string());
                nr.ko = Some((*ko).to_string());
                nr
            })
            .collect();
        if !new_regions.is_empty() {
            store.upsert_regions(&page.id, &new_regions).unwrap();
        }
        page
    }

    /// Leave `page` as a finished run would: output files on disk, rendered
    /// status/paths in the DB and the render cache entry for its regions.
    fn seed_rendered_outputs(store: &Store, cfg: &AppConfig, page: &Page) -> (String, String) {
        let regions = store.list_regions(&page.id).unwrap();
        let translated_rel = format!("books/{}/translated/{:03}.webp", page.book_id, page.idx);
        let thumb_rel = format!("books/{}/thumbs/{:03}.webp", page.book_id, page.idx);
        for rel in [&translated_rel, &thumb_rel] {
            let abs = cfg.resolve_data_path(rel);
            std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
            std::fs::write(&abs, b"webp-bytes").unwrap();
        }
        store
            .update_page_rendered(&page.id, &translated_rel, &thumb_rel)
            .unwrap();
        store
            .cache_put(
                &render_cache_key_for(&page.id, &regions, &cfg.font_path),
                &translated_rel,
            )
            .unwrap();
        (translated_rel, thumb_rel)
    }

    #[tokio::test]
    async fn process_page_fast_path_reuses_rendered_page_without_models() {
        // The deferred engine has no detector/OCR/LaMa and the original file is
        // not decodable, so a successful call proves no stage ran at all.
        let (engine, store, cfg) = deferred_engine("fastpath");
        let book = store.create_book("Fast Path", None).unwrap();
        let page = seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        let (translated_rel, thumb_rel) = seed_rendered_outputs(&store, &cfg, &page);
        assert!(cfg.resolve_data_path(&translated_rel).is_file());
        assert!(cfg.resolve_data_path(&thumb_rel).is_file());
        let rendered = store.get_page(&page.id).unwrap();
        let (tx, mut rx) = broadcast::channel::<JobEvent>(64);

        let outcome = engine
            .process_page_with_events(
                &page.id,
                &PageOptions::default(),
                &CancellationToken::new(),
                Some(&tx),
            )
            .await
            .expect("fast path must succeed without any model");

        assert_eq!(
            store.get_page(&page.id).unwrap(),
            rendered,
            "fast path must not touch the page row"
        );
        assert_eq!(
            outcome.regions,
            store.list_regions(&page.id).unwrap(),
            "outcome regions are the stored ones"
        );
        assert_eq!(outcome.regions[0].ko.as_deref(), Some("안녕하세요"));
        assert!(outcome.cache_hit_translate, "fast path is a cache hit");
        let t = &outcome.timings;
        assert_eq!(
            (
                t.decode_ms,
                t.detect_ms,
                t.ocr_ms,
                t.translate_ms,
                t.inpaint_ms,
                t.typeset_ms
            ),
            (0, 0, 0, 0, 0, 0),
            "no stage may run on the fast path: {t:?}"
        );
        assert!(t.total_ms < 500, "fast path must be near-instant: {t:?}");

        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        // SSE consumers still expect the per-page events.
        let translated = events
            .iter()
            .find_map(|e| match e {
                JobEvent::PageTranslated { cache_hit, ms, .. } => Some((*cache_hit, *ms)),
                _ => None,
            })
            .expect("PageTranslated must be emitted on the fast path");
        assert!(translated.0, "fast path is a translate cache hit");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, JobEvent::PageRendered { .. })),
            "PageRendered must be emitted: {events:?}"
        );
        assert!(
            events.iter().any(|e| matches!(e, JobEvent::PageOcr { .. })),
            "PageOcr must be emitted: {events:?}"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_skipped_when_forced() {
        let (engine, store, cfg) = deferred_engine("fastpath-force");
        let book = store.create_book("Fast Path Force", None).unwrap();
        let page = seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &page);

        let err = engine
            .process_page(
                &page.id,
                &PageOptions {
                    force: true,
                    ..Default::default()
                },
                &CancellationToken::new(),
            )
            .await;
        assert!(
            err.is_err(),
            "--force must recompute instead of taking the fast path: {err:?}"
        );
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_invalidated_by_region_edit() {
        let (engine, store, cfg) = deferred_engine("fastpath-edit");
        let book = store.create_book("Fast Path Edit", None).unwrap();
        let ko_page =
            seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &ko_page);
        let bbox_page =
            seed_fast_path_page(&store, &cfg, &book.id, 1, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &bbox_page);

        let ko_region = store.list_regions(&ko_page.id).unwrap()[0].clone();
        store
            .update_region(
                &ko_region.id,
                &RegionPatch {
                    ko: Some(Some("수정된 번역".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();
        let bbox_region = store.list_regions(&bbox_page.id).unwrap()[0].clone();
        store
            .update_region(
                &bbox_region.id,
                &RegionPatch {
                    bbox: Some(BBox::new(3.0, 3.0, 21.0, 21.0)),
                    ..Default::default()
                },
            )
            .unwrap();

        for page in [&ko_page, &bbox_page] {
            let err = engine
                .process_page(
                    page.id.as_str(),
                    &PageOptions::default(),
                    &CancellationToken::new(),
                )
                .await;
            assert!(
                err.is_err(),
                "an edited region must invalidate the render fast path: {err:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_invalidated_by_missing_output_file() {
        let (engine, store, cfg) = deferred_engine("fastpath-missing");
        let book = store.create_book("Fast Path Missing", None).unwrap();
        let no_translated =
            seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        let (translated_rel, _) = seed_rendered_outputs(&store, &cfg, &no_translated);
        std::fs::remove_file(cfg.resolve_data_path(&translated_rel)).unwrap();
        let no_thumb =
            seed_fast_path_page(&store, &cfg, &book.id, 1, &[("こんにちは", "안녕하세요")]);
        let (_, thumb_rel) = seed_rendered_outputs(&store, &cfg, &no_thumb);
        std::fs::remove_file(cfg.resolve_data_path(&thumb_rel)).unwrap();

        for page in [&no_translated, &no_thumb] {
            let err = engine
                .process_page(
                    page.id.as_str(),
                    &PageOptions::default(),
                    &CancellationToken::new(),
                )
                .await;
            assert!(
                err.is_err(),
                "a deleted output must force a recompute: {err:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_invalidated_by_page_status() {
        let (engine, store, cfg) = deferred_engine("fastpath-status");
        let book = store.create_book("Fast Path Status", None).unwrap();
        let failed =
            seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &failed);
        store.set_page_failed(&failed.id, "boom").unwrap();
        let translated =
            seed_fast_path_page(&store, &cfg, &book.id, 1, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &translated);
        store
            .update_page_status(&translated.id, PageStatus::Translated, None)
            .unwrap();

        for page in [&failed, &translated] {
            let err = engine
                .process_page(
                    page.id.as_str(),
                    &PageOptions::default(),
                    &CancellationToken::new(),
                )
                .await;
            assert!(
                err.is_err(),
                "a non-rendered page must be retried, not skipped: {err:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_applies_to_page_without_regions() {
        // A cover page (no text regions) is still `Rendered` with a render
        // cache entry over an empty region list.
        let (engine, store, cfg) = deferred_engine("fastpath-empty");
        let book = store.create_book("Fast Path Empty", None).unwrap();
        let page = seed_fast_path_page(&store, &cfg, &book.id, 0, &[]);
        seed_rendered_outputs(&store, &cfg, &page);

        let outcome = engine
            .process_page(&page.id, &PageOptions::default(), &CancellationToken::new())
            .await
            .expect("empty-region rendered page must be skipped too");
        assert!(outcome.regions.is_empty());
        assert!(outcome.cache_hit_translate);
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn process_page_fast_path_with_skip_inpaint() {
        let (engine, store, cfg) = deferred_engine("fastpath-skipinpaint");
        let book = store.create_book("Fast Path Skip Inpaint", None).unwrap();
        let page = seed_fast_path_page(&store, &cfg, &book.id, 0, &[("こんにちは", "안녕하세요")]);
        seed_rendered_outputs(&store, &cfg, &page);

        let outcome = engine
            .process_page(
                &page.id,
                &PageOptions {
                    skip_inpaint: true,
                    ..Default::default()
                },
                &CancellationToken::new(),
            )
            .await
            .expect("skip_inpaint must not conflict with the fast path");
        assert!(outcome.cache_hit_translate);
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }

    #[tokio::test]
    async fn translate_book_warm_run_fast_paths_every_rendered_page() {
        let (engine, store, cfg) = deferred_engine("fastpath-batch");
        let book = store.create_book("Warm Batch", None).unwrap();
        const PAGES: i32 = 36;
        for idx in 0..PAGES {
            let page =
                seed_fast_path_page(&store, &cfg, &book.id, idx, &[("こんにちは", "안녕하세요")]);
            seed_rendered_outputs(&store, &cfg, &page);
        }
        let (tx, mut rx) = broadcast::channel::<JobEvent>(4096);
        let seen: Arc<std::sync::Mutex<Vec<BatchProgress>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let cb_seen = seen.clone();
        let progress: ProgressCallback = Arc::new(move |p: &BatchProgress| {
            cb_seen.lock().unwrap().push(*p);
        });

        let start = Instant::now();
        let summary = engine
            .translate_book_with_progress(
                &book.id,
                0,
                PAGES - 1,
                &PageOptions::default(),
                &CancellationToken::new(),
                Some(tx),
                Some(progress),
            )
            .await
            .unwrap();
        let elapsed = start.elapsed();

        assert_eq!(
            (summary.total, summary.done, summary.failed),
            (PAGES as usize, PAGES as usize, 0)
        );
        assert!(!summary.cancelled);
        assert_eq!(summary.timings.len(), PAGES as usize);
        assert!(summary.timings.iter().all(|t| t.cache_hit_translate));
        assert!(
            summary.timings.iter().all(|t| t.timings.decode_ms == 0
                && t.timings.detect_ms == 0
                && t.timings.ocr_ms == 0
                && t.timings.translate_ms == 0
                && t.timings.inpaint_ms == 0
                && t.timings.typeset_ms == 0),
            "warm batch must not run any stage"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "warm batch must be near-instant, took {elapsed:?}"
        );

        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        let started = events
            .iter()
            .filter(|e| matches!(e, JobEvent::PageStarted { .. }))
            .count();
        let translated = events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    JobEvent::PageTranslated {
                        cache_hit: true,
                        ..
                    }
                )
            })
            .count();
        let rendered = events
            .iter()
            .filter(|e| matches!(e, JobEvent::PageRendered { .. }))
            .count();
        assert_eq!(started, PAGES as usize);
        assert_eq!(translated, PAGES as usize);
        assert_eq!(rendered, PAGES as usize);
        assert!(!events
            .iter()
            .any(|e| matches!(e, JobEvent::PageFailed { .. })));

        // One "page started" and one "page done" snapshot per page.
        let progress = seen.lock().unwrap();
        assert_eq!(progress.len(), PAGES as usize * 2);
        assert_eq!(progress.last().unwrap().done, PAGES as usize);
        assert_eq!(progress.last().unwrap().failed, 0);
        let _ = std::fs::remove_dir_all(&cfg.data_dir);
    }
}
