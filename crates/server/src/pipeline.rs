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
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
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
}

/// Translation engine shared by the CLI and the HTTP job manager.
///
/// Cheap to clone; all clones share one LLM semaphore (permit = 1) so at
/// most one Ollama request is ever in flight, across pages and jobs.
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
    let style_version = sha256_hex_str(&format!(
        "{}:{}:{}:{}",
        font_path.display(),
        defaults.default_font_size,
        defaults.min_font_size,
        defaults.max_font_size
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
    let dyn_img = image::DynamicImage::ImageRgb8(img.clone());
    let mut buf = Vec::new();
    dyn_img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)?;
    Ok(buf)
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
        Ok(Self {
            inner: Arc::new(EngineInner {
                config,
                store,
                detector: Some(detector),
                ocr: Some(ocr),
                lama: Some(lama),
                ollama,
                llm_semaphore: Arc::new(Semaphore::new(1)),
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
        Ok(Self {
            inner: Arc::new(EngineInner {
                config,
                store,
                detector,
                ocr,
                lama,
                ollama,
                llm_semaphore: Arc::new(Semaphore::new(1)),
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
                let trimmed = text.trim();
                let jp = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
                store.update_region(
                    &region.id,
                    &RegionPatch {
                        jp: Some(jp.clone()),
                        ..Default::default()
                    },
                )?;
                region.jp = jp;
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

        // 5. Translate.
        let translate_start = Instant::now();
        let target_positions: Vec<usize> = regions
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.jp.as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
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
            let previous = self.previous_context(&book_id, page.idx);
            let (translations, hit) = self
                .translate_targets(&book_id, &targets, previous, opts.force, cancel)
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
        timings.translate_ms = elapsed_ms(translate_start);
        emit(
            events,
            JobEvent::PageTranslated {
                page: page.idx,
                page_id: page_id.to_string(),
                regions: target_positions.len(),
                cache_hit,
                ms: timings.translate_ms,
            },
        );
        check_cancelled(cancel)?;

        // 6. Inpaint (clean background cache / white-fill fallback).
        let inpaint_start = Instant::now();
        let clean = self
            .clean_background(&image, &mask, &image_sha, opts.skip_inpaint)
            .await?;
        timings.inpaint_ms = elapsed_ms(inpaint_start);
        check_cancelled(cancel)?;

        // 7. Typeset + save.
        let fresh_regions = store.list_regions(page_id)?;
        timings.typeset_ms = self.render_and_save(&page, &fresh_regions, &clean).await?;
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

    /// Inpainted background, reusing the clean-background file cache.
    /// Falls back to a white-filled mask area when LaMa fails.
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

        let mask_empty = !mask.pixels().any(|p| p.0[0] > 0);
        if mask_empty || skip_inpaint {
            let bg = if mask_empty {
                image.clone()
            } else {
                white_fill_mask(image, mask)
            };
            tokio::fs::create_dir_all(&clean_dir).await?;
            tokio::fs::write(&clean_path, encode_png_rgb(&bg)?).await?;
            return Ok(bg);
        }

        let Some(lama) = self.inner.lama.clone() else {
            tracing::warn!(
                "lama model not loaded (deferred engine); falling back to white-filled mask area"
            );
            return Ok(white_fill_mask(image, mask));
        };
        let img = image.clone();
        let mask_clone = mask.clone();
        let result = tokio::task::spawn_blocking(move || lama.inpaint(&img, &mask_clone)).await?;
        match result {
            Ok(bg) => {
                tokio::fs::create_dir_all(&clean_dir).await?;
                tokio::fs::write(&clean_path, encode_png_rgb(&bg)?).await?;
                Ok(bg)
            }
            Err(e) => {
                tracing::warn!(error = %e, "LaMa inpainting failed; falling back to white-filled mask area");
                Ok(white_fill_mask(image, mask))
            }
        }
    }

    /// Typeset current translations onto `clean`, save webp + thumbnail and
    /// record render outputs in the DB. Returns typeset duration in ms.
    async fn render_and_save(
        &self,
        page: &Page,
        regions: &[Region],
        clean: &image::RgbImage,
    ) -> Result<u64> {
        let start = Instant::now();
        let cfg = self.config();
        let render_regions: Vec<translate_jap_render::RenderRegion> = regions
            .iter()
            .filter_map(|r| {
                let ko = r.ko.clone()?;
                if ko.trim().is_empty() {
                    return None;
                }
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
        let clean_clone = clean.clone();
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
                    jp: r.jp.clone().unwrap_or_default(),
                    class: r.class.as_str().to_string(),
                })
                .collect(),
            glossary: matched,
            previous,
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
        self.render_and_save(&page, &regions, &clean).await?;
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
                    .translate_targets(&page.book_id, &[region.clone()], Vec::new(), force, cancel)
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
                    .filter(|r| {
                        r.jp.as_deref()
                            .map(|s| !s.trim().is_empty())
                            .unwrap_or(false)
                    })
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
}
