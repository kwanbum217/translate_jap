//! LaMa manga inpainting (ONNX) with tiled blending.

use std::cmp::min;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use image::{GrayImage, RgbImage};
use ndarray::Array4;
use ort::inputs;
use ort::session::Session;
use ort::value::TensorRef;
use tracing::{debug, info};

use crate::error::{MlError, Result};

const TILE: u32 = 512;
const OVERLAP: u32 = 128;

/// LaMa inpainting model. Session is behind a mutex for `&self` API.
pub struct Lama {
    session: Mutex<Session>,
}

impl Lama {
    /// Load the LaMa ONNX model.
    pub fn load(model_path: &Path) -> Result<Self> {
        let session = crate::build_session_for_lama(model_path)?;
        info!(path = %model_path.display(), "lama model loaded");
        Ok(Self {
            session: Mutex::new(session),
        })
    }

    /// Inpaint masked regions of `image`.
    ///
    /// Mask convention: non-zero pixel means "inpaint this pixel".
    /// Pixels outside the mask are preserved exactly.
    pub fn inpaint(&self, image: &RgbImage, mask: &GrayImage) -> Result<RgbImage> {
        self.inpaint_report(image, mask).map(|(out, _)| out)
    }

    /// Same as [`Lama::inpaint`], also returning planning and timing counters.
    pub fn inpaint_report(
        &self,
        image: &RgbImage,
        mask: &GrayImage,
    ) -> Result<(RgbImage, InpaintReport)> {
        let t0 = Instant::now();
        let (out, report) = inpaint_core(image, mask, |tile_img, tile_mask| {
            self.infer_tile(tile_img, tile_mask, TILE)
        })?;
        debug!(
            ms = t0.elapsed().as_millis(),
            windows = report.planned_windows,
            infer_ms = report.infer_ms,
            "lama inpaint done"
        );
        Ok((out, report))
    }

    fn infer_tile(
        &self,
        tile_img: &RgbImage,
        tile_mask: &GrayImage,
        tile: u32,
    ) -> Result<RgbImage> {
        let (tw, th) = (tile as usize, tile as usize);
        let mut image_data = Array4::<f32>::zeros((1, 3, th, tw));
        let mut mask_data = Array4::<f32>::zeros((1, 1, th, tw));

        for y in 0..tile {
            for x in 0..tile {
                let p = tile_img.get_pixel(x, y);
                let (ux, uy) = (x as usize, y as usize);
                image_data[[0, 0, uy, ux]] = p[0] as f32 / 255.0;
                image_data[[0, 1, uy, ux]] = p[1] as f32 / 255.0;
                image_data[[0, 2, uy, ux]] = p[2] as f32 / 255.0;
                let m = tile_mask.get_pixel(x, y)[0];
                mask_data[[0, 0, uy, ux]] = if m > 0 { 1.0 } else { 0.0 };
            }
        }

        let mut session = self
            .session
            .lock()
            .map_err(|_| MlError::Inference("lama session mutex poisoned".into()))?;
        let outputs = session.run(inputs![
            "image" => TensorRef::from_array_view(image_data.view())?,
            "mask" => TensorRef::from_array_view(mask_data.view())?
        ])?;
        let output = outputs["output"].try_extract_array::<f32>()?;
        let output = output.view();

        let mut out_img = RgbImage::new(tile, tile);
        for y in 0..tile {
            for x in 0..tile {
                let (ux, uy) = (x as usize, y as usize);
                let r = (output[[0, 0, uy, ux]] * 255.0).clamp(0.0, 255.0) as u8;
                let g = (output[[0, 1, uy, ux]] * 255.0).clamp(0.0, 255.0) as u8;
                let b = (output[[0, 2, uy, ux]] * 255.0).clamp(0.0, 255.0) as u8;
                out_img.put_pixel(x, y, image::Rgb([r, g, b]));
            }
        }
        Ok(out_img)
    }
}

fn extract_reflect_padded_tile(
    img: &RgbImage,
    mask: &GrayImage,
    x0: u32,
    y0: u32,
    eff_w: u32,
    eff_h: u32,
    tile: u32,
) -> (RgbImage, GrayImage) {
    let mut out_img = RgbImage::new(tile, tile);
    let mut out_msk = GrayImage::new(tile, tile);

    for yy in 0..eff_h {
        for xx in 0..eff_w {
            out_img.put_pixel(xx, yy, *img.get_pixel(x0 + xx, y0 + yy));
            out_msk.put_pixel(xx, yy, *mask.get_pixel(x0 + xx, y0 + yy));
        }
    }
    // Reflect right.
    for yy in 0..eff_h {
        for xx in eff_w..tile {
            let rx = if eff_w == 0 {
                0
            } else {
                reflect_index(xx as i64, eff_w)
            };
            out_img.put_pixel(xx, yy, *out_img.get_pixel(rx, yy));
            out_msk.put_pixel(xx, yy, *out_msk.get_pixel(rx, yy));
        }
    }
    // Reflect bottom.
    for yy in eff_h..tile {
        let sy = if eff_h == 0 {
            0
        } else {
            reflect_index(yy as i64, eff_h)
        };
        for xx in 0..tile {
            out_img.put_pixel(xx, yy, *out_img.get_pixel(xx, sy));
            out_msk.put_pixel(xx, yy, *out_msk.get_pixel(xx, sy));
        }
    }
    (out_img, out_msk)
}

fn reflect_index(i: i64, len: u32) -> u32 {
    if len <= 1 {
        return 0;
    }
    let len_i = len as i64;
    let period = 2 * len_i - 2;
    let mut m = ((i % period) + period) % period;
    if m >= len_i {
        m = period - m;
    }
    m.min(len_i - 1) as u32
}

fn make_tile_weights(w: u32, h: u32, overlap: u32) -> Vec<f32> {
    use std::f32::consts::PI;
    let mut weights = vec![1.0f32; (w * h) as usize];
    if overlap == 0 || w == 0 || h == 0 {
        return weights;
    }
    let half = (overlap as f32) / 2.0;
    for y in 0..h {
        for x in 0..w {
            let dx = min(x, w - 1 - x) as f32;
            let dy = min(y, h - 1 - y) as f32;
            let d = dx.min(dy);
            let wxy = if d >= half || half <= 1e-3 {
                1.0
            } else {
                let t = (d / half).clamp(0.0, 1.0);
                0.5 * (1.0 - (PI * t).cos())
            };
            weights[(y * w + x) as usize] = wxy;
        }
    }
    weights
}

/// One 512×512 (or image-sized, when the image is smaller) inference window.
/// `x0,y0` is the top-left corner in page pixels; `w,h` is the effective size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InpaintWindow {
    pub x0: u32,
    pub y0: u32,
    pub w: u32,
    pub h: u32,
}

/// Counters describing one inpaint call (used by the bench example).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InpaintReport {
    pub planned_windows: usize,
    pub inferred_windows: usize,
    pub infer_ms: u128,
}

/// Context margin (px) added around every masked cluster before windowing.
const CONTEXT: u32 = 48;
/// Stride between tiles when a cluster is larger than one window.
const STRIDE: u32 = TILE - OVERLAP;
/// Floor for blend weights of masked pixels, so every masked pixel that is
/// covered by a window receives a value even at the window's feathered edge.
const MIN_BLEND_WEIGHT: f32 = 1e-3;

/// Half-open rectangle `[x1,x2) x [y1,y2)` in page pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x1: u32,
    y1: u32,
    x2: u32,
    y2: u32,
}

impl Rect {
    fn width(&self) -> u32 {
        self.x2 - self.x1
    }
    fn height(&self) -> u32 {
        self.y2 - self.y1
    }
    fn union(&self, o: &Rect) -> Rect {
        Rect {
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
            x2: self.x2.max(o.x2),
            y2: self.y2.max(o.y2),
        }
    }
    fn expand(&self, margin: u32, w: u32, h: u32) -> Rect {
        Rect {
            x1: self.x1.saturating_sub(margin),
            y1: self.y1.saturating_sub(margin),
            x2: (self.x2 + margin).min(w),
            y2: (self.y2 + margin).min(h),
        }
    }
}

/// 8-connected components of non-zero mask pixels, as tight bounding boxes.
fn mask_components(mask: &GrayImage) -> Vec<Rect> {
    let (w, h) = mask.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let raw = mask.as_raw();
    let mut visited = vec![false; wu * hu];
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..wu * hu {
        if raw[start] == 0 || visited[start] {
            continue;
        }
        visited[start] = true;
        stack.push(start);
        let (sx, sy) = ((start % wu) as u32, (start / wu) as u32);
        let mut bb = Rect {
            x1: sx,
            y1: sy,
            x2: sx + 1,
            y2: sy + 1,
        };
        while let Some(i) = stack.pop() {
            let x = (i % wu) as u32;
            let y = (i / wu) as u32;
            bb = bb.union(&Rect {
                x1: x,
                y1: y,
                x2: x + 1,
                y2: y + 1,
            });
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= wu as i64 || ny >= hu as i64 {
                        continue;
                    }
                    let j = ny as usize * wu + nx as usize;
                    if raw[j] > 0 && !visited[j] {
                        visited[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        out.push(bb);
    }
    out
}

/// Greedily pack context-expanded rects into groups whose union still fits
/// one 512 window. Rects that are larger than a window stay alone and are
/// tiled later.
fn pack_groups(mut rects: Vec<Rect>) -> Vec<Rect> {
    rects.sort_by_key(|r| (r.y1, r.x1));
    let mut groups: Vec<Rect> = Vec::new();
    for r in rects {
        let mut placed = false;
        for g in groups.iter_mut() {
            let u = g.union(&r);
            if u.width() <= TILE && u.height() <= TILE {
                *g = u;
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(r);
        }
    }
    groups
}

/// Window starts/lengths covering `[a,b)` along one axis of length `full`.
/// A span that fits one tile gets a single window centred on the span and
/// clamped to the image; a longer span is tiled with `STRIDE` steps and the
/// last tile ends exactly at `b`, so the span is never left uncovered.
fn axis_windows(a: u32, b: u32, full: u32) -> Vec<(u32, u32)> {
    let len = min(TILE, full);
    if b - a <= len {
        let lo = (b as i64 - len as i64).max(0);
        let hi = (a as i64).min(full as i64 - len as i64).max(lo);
        let centre = (a as i64 + b as i64) / 2 - len as i64 / 2;
        let start = centre.clamp(lo, hi) as u32;
        return vec![(start, len)];
    }
    let mut starts = Vec::new();
    let mut pos = a;
    while pos + TILE < b {
        starts.push(pos);
        pos += STRIDE;
    }
    starts.push(b - TILE);
    starts.into_iter().map(|s| (s, TILE)).collect()
}

/// Plan the inference windows needed to cover every non-zero mask pixel.
///
/// Masked pixels are grouped into 8-connected components, each padded by
/// `CONTEXT`; padded rects are packed into shared 512 windows when their union
/// still fits. Components larger than a window are tiled only inside their own
/// padded extent. The whole page is never scanned.
pub fn plan_inpaint_windows(mask: &GrayImage) -> Vec<InpaintWindow> {
    let (w, h) = mask.dimensions();
    let rects: Vec<Rect> = mask_components(mask)
        .iter()
        .map(|c| c.expand(CONTEXT, w, h))
        .collect();
    let mut windows: Vec<InpaintWindow> = Vec::new();
    for g in pack_groups(rects) {
        for &(x0, ww) in &axis_windows(g.x1, g.x2, w) {
            for &(y0, hh) in &axis_windows(g.y1, g.y2, h) {
                windows.push(InpaintWindow {
                    x0,
                    y0,
                    w: ww,
                    h: hh,
                });
            }
        }
    }
    windows.sort_by_key(|win| (win.y0, win.x0, win.w, win.h));
    windows.dedup();
    windows
}

/// Shared inpaint driver: plans windows, runs `infer` once per window that
/// contains mask pixels, and blends results into masked pixels only.
fn inpaint_core_windowed<F>(
    image: &RgbImage,
    mask: &GrayImage,
    mut infer: F,
) -> Result<(RgbImage, InpaintReport)>
where
    F: FnMut(&RgbImage, &GrayImage) -> Result<RgbImage>,
{
    let (w, h) = image.dimensions();
    let (mw, mh) = mask.dimensions();
    if (w, h) != (mw, mh) {
        return Err(MlError::InvalidModel(format!(
            "image/mask size mismatch: image={}x{}, mask={}x{}",
            w, h, mw, mh
        )));
    }
    if w == 0 || h == 0 {
        return Err(MlError::InvalidModel("input image is empty".into()));
    }

    let windows = plan_inpaint_windows(mask);
    let mut report = InpaintReport {
        planned_windows: windows.len(),
        ..Default::default()
    };
    let mut out = image.clone();
    if windows.is_empty() {
        return Ok((out, report));
    }

    let n = (w * h) as usize;
    let mut acc_r = vec![0f32; n];
    let mut acc_g = vec![0f32; n];
    let mut acc_b = vec![0f32; n];
    let mut acc_w = vec![0f32; n];

    for win in &windows {
        if !window_has_mask(mask, win) {
            continue;
        }
        let (tile_img, tile_mask) =
            extract_reflect_padded_tile(image, mask, win.x0, win.y0, win.w, win.h, TILE);
        let t = Instant::now();
        let tile_out = infer(&tile_img, &tile_mask)?;
        report.infer_ms += t.elapsed().as_millis();
        report.inferred_windows += 1;
        if tile_out.dimensions() != (TILE, TILE) {
            return Err(MlError::Inference(format!(
                "lama output must be {TILE}x{TILE}, got {}x{}",
                tile_out.width(),
                tile_out.height()
            )));
        }

        let weights = make_tile_weights(win.w, win.h, OVERLAP);
        for yy in 0..win.h {
            for xx in 0..win.w {
                let gx = win.x0 + xx;
                let gy = win.y0 + yy;
                if mask.get_pixel(gx, gy)[0] == 0 {
                    continue;
                }
                let wgt = weights[(yy * win.w + xx) as usize].max(MIN_BLEND_WEIGHT);
                let idx = (gy * w + gx) as usize;
                let p = tile_out.get_pixel(xx, yy);
                acc_r[idx] += p[0] as f32 * wgt;
                acc_g[idx] += p[1] as f32 * wgt;
                acc_b[idx] += p[2] as f32 * wgt;
                acc_w[idx] += wgt;
            }
        }
    }

    for y in 0..h {
        for x in 0..w {
            if mask.get_pixel(x, y)[0] == 0 {
                continue;
            }
            let idx = (y * w + x) as usize;
            let wsum = acc_w[idx];
            if wsum <= 0.0 {
                return Err(MlError::Inference(format!(
                    "masked pixel ({x},{y}) not covered by any inference window"
                )));
            }
            let r = (acc_r[idx] / wsum).clamp(0.0, 255.0).round() as u8;
            let g = (acc_g[idx] / wsum).clamp(0.0, 255.0).round() as u8;
            let b = (acc_b[idx] / wsum).clamp(0.0, 255.0).round() as u8;
            out.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    Ok((out, report))
}

/// Dispatch inpaint by mode (default: coarse single-inference).
fn inpaint_core<F>(
    image: &RgbImage,
    mask: &GrayImage,
    infer: F,
) -> Result<(RgbImage, InpaintReport)>
where
    F: FnMut(&RgbImage, &GrayImage) -> Result<RgbImage>,
{
    match lama_mode_from_env() {
        LamaMode::Coarse => inpaint_core_coarse(image, mask, infer),
        LamaMode::Windowed => inpaint_core_windowed(image, mask, infer),
    }
}

fn window_has_mask(mask: &GrayImage, win: &InpaintWindow) -> bool {
    (win.y0..win.y0 + win.h).any(|y| (win.x0..win.x0 + win.w).any(|x| mask.get_pixel(x, y)[0] > 0))
}

/// Layout for coarse (full-page downscaled) inpaint into a fixed tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CoarseLayout {
    /// Scaled content width (<= tile).
    sw: u32,
    /// Scaled content height (<= tile).
    sh: u32,
    /// X offset of content in the tile canvas.
    ox: u32,
    /// Y offset of content in the tile canvas.
    oy: u32,
    /// Tile size (normally TILE=512).
    tile: u32,
}

/// Compute a letterboxed layout that fits `src_w x src_h` into `tile x tile`
/// preserving aspect ratio. The content is placed at top-left (ox=0, oy=0).
/// Images that already fit within the tile are not upscaled.
fn coarse_layout(src_w: u32, src_h: u32, tile: u32) -> CoarseLayout {
    let tile = tile.max(1);
    let src_w = src_w.max(1);
    let src_h = src_h.max(1);
    if src_w <= tile && src_h <= tile {
        return CoarseLayout {
            sw: src_w,
            sh: src_h,
            ox: 0,
            oy: 0,
            tile,
        };
    }
    let scale = (tile as f64 / src_w as f64).min(tile as f64 / src_h as f64);
    let sw = ((src_w as f64 * scale).round() as u32).clamp(1, tile);
    let sh = ((src_h as f64 * scale).round() as u32).clamp(1, tile);
    CoarseLayout {
        sw,
        sh,
        ox: 0,
        oy: 0,
        tile,
    }
}

/// Downscale a full-resolution mask to a `tile x tile` mask using the
/// "any source masked pixel -> nonzero destination pixel" rule (max-pool
/// coverage over each destination pixel's source range).
/// Unmasked padding is zero.
fn downscale_mask_covering(mask: &GrayImage, layout: CoarseLayout) -> GrayImage {
    let mut out = GrayImage::new(layout.tile, layout.tile);
    let (w, h) = mask.dimensions();
    if w == 0 || h == 0 || layout.sw == 0 || layout.sh == 0 {
        return out;
    }
    let w64 = w as u64;
    let h64 = h as u64;
    let sw64 = layout.sw as u64;
    let sh64 = layout.sh as u64;
    for dy in 0..layout.sh {
        let sy0 = ((dy as u64 * h64) / sh64) as u32;
        let mut sy1 = (((dy as u64 + 1) * h64 + sh64 - 1) / sh64) as u32;
        if sy1 <= sy0 {
            sy1 = sy0 + 1;
        }
        if sy1 > h {
            sy1 = h;
        }
        for dx in 0..layout.sw {
            let sx0 = ((dx as u64 * w64) / sw64) as u32;
            let mut sx1 = (((dx as u64 + 1) * w64 + sw64 - 1) / sw64) as u32;
            if sx1 <= sx0 {
                sx1 = sx0 + 1;
            }
            if sx1 > w {
                sx1 = w;
            }
            let mut on = false;
            'scan: for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    if mask.get_pixel(sx, sy)[0] > 0 {
                        on = true;
                        break 'scan;
                    }
                }
            }
            if on {
                out.put_pixel(layout.ox + dx, layout.oy + dy, image::Luma([255]));
            }
        }
    }
    out
}

/// Coarse inpaint: downscale page+mask to one tile, infer once, upscale, compose masked pixels only.
fn inpaint_core_coarse<F>(
    image: &RgbImage,
    mask: &GrayImage,
    mut infer: F,
) -> Result<(RgbImage, InpaintReport)>
where
    F: FnMut(&RgbImage, &GrayImage) -> Result<RgbImage>,
{
    let (w, h) = image.dimensions();
    let (mw, mh) = mask.dimensions();
    if (w, h) != (mw, mh) {
        return Err(MlError::InvalidModel(format!(
            "image/mask size mismatch: image={}x{}, mask={}x{}",
            w, h, mw, mh
        )));
    }
    if w == 0 || h == 0 {
        return Err(MlError::InvalidModel("input image is empty".into()));
    }

    let has_mask = mask.pixels().any(|p| p[0] > 0);
    if !has_mask {
        return Ok((image.clone(), InpaintReport::default()));
    }

    let layout = coarse_layout(w, h, TILE);
    let mut report = InpaintReport {
        planned_windows: 1,
        ..Default::default()
    };

    let small_img = if layout.sw == w && layout.sh == h {
        image.clone()
    } else {
        image::imageops::resize(
            image,
            layout.sw,
            layout.sh,
            image::imageops::FilterType::Triangle,
        )
    };
    let small_mask = downscale_mask_covering(mask, layout);

    // Build tile canvases with reflect padding around the content.
    let mut tile_img = RgbImage::new(TILE, TILE);
    let mut tile_mask = GrayImage::new(TILE, TILE);
    for ty in 0..TILE {
        let sy = reflect_index(ty as i64 - layout.oy as i64, layout.sh);
        for tx in 0..TILE {
            let sx = reflect_index(tx as i64 - layout.ox as i64, layout.sw);
            tile_img.put_pixel(tx, ty, *small_img.get_pixel(sx, sy));
            if tx >= layout.ox
                && tx < layout.ox + layout.sw
                && ty >= layout.oy
                && ty < layout.oy + layout.sh
            {
                tile_mask.put_pixel(tx, ty, *small_mask.get_pixel(tx, ty));
            }
        }
    }

    let t = Instant::now();
    let tile_out = infer(&tile_img, &tile_mask)?;
    report.infer_ms += t.elapsed().as_millis();
    report.inferred_windows += 1;
    if tile_out.dimensions() != (TILE, TILE) {
        return Err(MlError::Inference(format!(
            "lama output must be {TILE}x{TILE}, got {}x{}",
            tile_out.width(),
            tile_out.height()
        )));
    }

    let content =
        image::imageops::crop_imm(&tile_out, layout.ox, layout.oy, layout.sw, layout.sh).to_image();
    let upscaled = if layout.sw == w && layout.sh == h {
        content
    } else {
        image::imageops::resize(&content, w, h, image::imageops::FilterType::Triangle)
    };

    let mut out = image.clone();
    for (x, y, m) in mask.enumerate_pixels() {
        if m[0] > 0 {
            out.put_pixel(x, y, *upscaled.get_pixel(x, y));
        }
    }

    // Conservative thresholds avoid paying for windowed inference on normal
    // speech balloons: target near-white fills against dark boundary art, or
    // strong texture loss (>60 luminance std-dev levels) in a dark context.
    let mut suspect = GrayImage::new(w, h);
    // The native <=512 case already has full resolution, so quality gating
    // cannot add detail and would only add needless inference.
    if layout.sw != w || layout.sh != h {
        let mut worst: Option<(f64, Rect)> = None;
        for component in mask_components(mask) {
            let (needs_refinement, score) =
                coarse_component_quality(image, &upscaled, mask, &component);
            if needs_refinement && worst.as_ref().is_none_or(|(best, _)| score > *best) {
                worst = Some((score, component));
            }
        }
        if let Some((_, component)) = worst {
            mark_component(mask, &component, &mut suspect);
        }
    }
    if suspect.pixels().any(|p| p[0] > 0) {
        let (refined, refinement_report) =
            inpaint_core_windowed(image, &suspect, |a, b| infer(a, b))?;
        for (x, y, p) in suspect.enumerate_pixels() {
            if p[0] > 0 {
                out.put_pixel(x, y, *refined.get_pixel(x, y));
            }
        }
        report.planned_windows += refinement_report.planned_windows;
        report.inferred_windows += refinement_report.inferred_windows;
        report.infer_ms += refinement_report.infer_ms;
    }
    Ok((out, report))
}

fn mark_component(mask: &GrayImage, rect: &Rect, selected: &mut GrayImage) {
    // Tight component bboxes are disjoint unless their components touch; a
    // touching pair would be one 8-connected component.
    for y in rect.y1..rect.y2 {
        for x in rect.x1..rect.x2 {
            if mask.get_pixel(x, y)[0] > 0 {
                selected.put_pixel(x, y, image::Luma([255]));
            }
        }
    }
}

/// Compare each masked component's coarse fill to nearby unmasked source pixels.
/// Components without usable boundary samples are deliberately left coarse.
#[cfg(test)]
fn coarse_needs_refinement(original: &RgbImage, coarse: &RgbImage, mask: &GrayImage) -> bool {
    if original.dimensions() != coarse.dimensions() || original.dimensions() != mask.dimensions() {
        return false;
    }
    mask_components(mask)
        .iter()
        .any(|rect| coarse_component_quality(original, coarse, mask, rect).0)
}

fn coarse_component_quality(
    original: &RgbImage,
    coarse: &RgbImage,
    mask: &GrayImage,
    rect: &Rect,
) -> (bool, f64) {
    let mut boundary = Vec::new();
    let mut fill = Vec::new();
    for y in rect.y1..rect.y2 {
        for x in rect.x1..rect.x2 {
            if mask.get_pixel(x, y)[0] > 0 {
                fill.push(*coarse.get_pixel(x, y));
            }
        }
    }
    let ring = rect.expand(3, mask.width(), mask.height());
    for y in ring.y1..ring.y2 {
        for x in ring.x1..ring.x2 {
            if mask.get_pixel(x, y)[0] == 0 {
                boundary.push(*original.get_pixel(x, y));
            }
        }
    }
    if boundary.is_empty() || fill.is_empty() {
        return (false, 0.0);
    }
    let mean = |pixels: &[image::Rgb<u8>]| -> [f64; 3] {
        let mut sums = [0.0; 3];
        for p in pixels {
            for c in 0..3 {
                sums[c] += p[c] as f64;
            }
        }
        for v in &mut sums {
            *v /= pixels.len() as f64;
        }
        sums
    };
    let bm = mean(&boundary);
    let fm = mean(&fill);
    let color_delta =
        ((bm[0] - fm[0]).powi(2) + (bm[1] - fm[1]).powi(2) + (bm[2] - fm[2]).powi(2)).sqrt();
    let luminance =
        |p: &image::Rgb<u8>| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
    let variance = |pixels: &[image::Rgb<u8>], m: f64| {
        pixels
            .iter()
            .map(|p| (luminance(p) - m).powi(2))
            .sum::<f64>()
            / pixels.len() as f64
    };
    let b_lum = boundary.iter().map(luminance).sum::<f64>() / boundary.len() as f64;
    let f_lum = fill.iter().map(luminance).sum::<f64>() / fill.len() as f64;
    let texture_delta = (variance(&boundary, b_lum).sqrt() - variance(&fill, f_lum).sqrt()).abs();
    let white_patch = f_lum > 235.0 && b_lum < 145.0 && color_delta > 100.0;
    let smear = b_lum < 210.0 && texture_delta > 80.0;
    (white_patch || smear, color_delta.max(texture_delta))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LamaMode {
    Coarse,
    Windowed,
}

fn parse_lama_mode(value: &str) -> Result<LamaMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "coarse" => Ok(LamaMode::Coarse),
        "windowed" => Ok(LamaMode::Windowed),
        other => Err(MlError::InvalidModel(format!(
            "unsupported TRANSLATE_JAP_LAMA_MODE value {other:?} (expected \"coarse\" or \"windowed\")"
        ))),
    }
}

fn lama_mode_from_env_value(value: Option<String>) -> LamaMode {
    match value {
        None => LamaMode::Coarse,
        Some(v) => parse_lama_mode(&v).unwrap_or(LamaMode::Coarse),
    }
}

fn lama_mode_from_env() -> LamaMode {
    lama_mode_from_env_value(std::env::var("TRANSLATE_JAP_LAMA_MODE").ok())
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<Lama>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_windows_tile_long_span_to_exact_end() {
        let ws = axis_windows(0, 1000, 1000);
        assert_eq!(ws.first().copied(), Some((0, 512)));
        assert_eq!(ws.last().copied(), Some((488, 512)));
        for pair in ws.windows(2) {
            assert!(pair[0].0 < pair[1].0);
        }
    }

    #[test]
    fn axis_windows_small_span_clamped_inside_small_image() {
        assert_eq!(axis_windows(10, 20, 100), vec![(0, 100)]);
    }

    #[test]
    fn reflect_index_stays_in_bounds() {
        for i in 0..20 {
            let r = reflect_index(i, 5);
            assert!(r < 5, "i={i} r={r}");
        }
        assert_eq!(reflect_index(0, 5), 0);
        assert_eq!(reflect_index(4, 5), 4);
        assert_eq!(reflect_index(5, 5), 3);
        assert_eq!(reflect_index(6, 5), 2);
    }

    #[test]
    fn weights_center_is_one() {
        let w = make_tile_weights(100, 100, 20);
        assert!((w[50 * 100 + 50] - 1.0).abs() < 1e-6);
        // edge smaller
        assert!(w[0] < 0.1);
    }

    // ---- helpers -------------------------------------------------------

    /// Build a mask with white rectangles given as half-open (x1,y1,x2,y2).
    fn mask_with_rects(w: u32, h: u32, rects: &[(u32, u32, u32, u32)]) -> GrayImage {
        let mut m = GrayImage::new(w, h);
        for &(x1, y1, x2, y2) in rects {
            for y in y1..y2 {
                for x in x1..x2 {
                    m.put_pixel(x, y, image::Luma([255]));
                }
            }
        }
        m
    }

    fn covered_by(win: &InpaintWindow, x: u32, y: u32) -> bool {
        x >= win.x0 && x < win.x0 + win.w && y >= win.y0 && y < win.y0 + win.h
    }

    /// Every mask pixel must lie inside at least one planned window.
    fn assert_covers_mask(mask: &GrayImage, windows: &[InpaintWindow]) {
        for (x, y, p) in mask.enumerate_pixels() {
            if p[0] == 0 {
                continue;
            }
            assert!(
                windows.iter().any(|w| covered_by(w, x, y)),
                "mask pixel ({x},{y}) not covered by any window"
            );
        }
    }

    fn assert_windows_in_image(windows: &[InpaintWindow], w: u32, h: u32) {
        for win in windows {
            assert!(win.w >= 1 && win.h >= 1, "empty window {win:?}");
            assert!(
                win.w <= TILE && win.h <= TILE,
                "window larger than tile {win:?}"
            );
            assert!(win.x0 + win.w <= w, "window exceeds image width {win:?}");
            assert!(win.y0 + win.h <= h, "window exceeds image height {win:?}");
        }
    }

    // ---- plan_inpaint_windows -------------------------------------------

    #[test]
    fn plan_empty_mask_yields_no_windows() {
        let mask = GrayImage::new(1969, 2880);
        assert!(plan_inpaint_windows(&mask).is_empty());
    }

    #[test]
    fn plan_single_small_region_yields_one_512_window_with_context() {
        // Region x:[1000,1040) y:[1200,1230) on a 1969x2880 page.
        let mask = mask_with_rects(1969, 2880, &[(1000, 1200, 1040, 1230)]);
        let windows = plan_inpaint_windows(&mask);
        assert_eq!(
            windows.len(),
            1,
            "one small region must plan exactly one window: {windows:?}"
        );
        let win = windows[0];
        assert_eq!((win.w, win.h), (512, 512));
        // Window must contain the bbox plus >=48px context on every side.
        assert!(win.x0 <= 1000 - 48, "left context missing: {win:?}");
        assert!(win.x0 + 512 >= 1040 + 48, "right context missing: {win:?}");
        assert!(win.y0 <= 1200 - 48, "top context missing: {win:?}");
        assert!(win.y0 + 512 >= 1230 + 48, "bottom context missing: {win:?}");
        assert_windows_in_image(&windows, 1969, 2880);
        assert_covers_mask(&mask, &windows);
    }

    #[test]
    fn plan_two_distant_small_regions_yield_at_most_two_windows_covering_all() {
        let mask = mask_with_rects(
            1969,
            2880,
            &[(100, 100, 130, 130), (1700, 2500, 1740, 2540)],
        );
        let windows = plan_inpaint_windows(&mask);
        assert!(
            !windows.is_empty() && windows.len() <= 2,
            "got {} windows",
            windows.len()
        );
        assert_windows_in_image(&windows, 1969, 2880);
        assert_covers_mask(&mask, &windows);
    }

    #[test]
    fn plan_oversized_cluster_uses_bounded_multi_windows() {
        // 900x100 band: wider than one 512 tile, so it must be tiled, but
        // only inside the cluster's own (context-expanded) extent.
        let mask = mask_with_rects(1969, 2880, &[(200, 1000, 1100, 1100)]);
        let windows = plan_inpaint_windows(&mask);
        assert!(
            (2..=3).contains(&windows.len()),
            "got {} windows: {windows:?}",
            windows.len()
        );
        assert_windows_in_image(&windows, 1969, 2880);
        assert_covers_mask(&mask, &windows);
        for win in &windows {
            assert!(
                win.x0 >= 200 - 48,
                "window starts left of cluster context: {win:?}"
            );
            assert!(
                win.x0 + win.w <= 1100 + 48,
                "window extends past cluster context: {win:?}"
            );
        }
    }

    #[test]
    fn plan_region_at_page_corners_stays_inside_image() {
        let mask = mask_with_rects(1969, 2880, &[(0, 0, 10, 10), (1959, 2870, 1969, 2880)]);
        let windows = plan_inpaint_windows(&mask);
        assert_windows_in_image(&windows, 1969, 2880);
        assert_covers_mask(&mask, &windows);
    }

    #[test]
    fn plan_small_image_window_is_image_sized() {
        let mask = mask_with_rects(100, 80, &[(10, 10, 20, 20)]);
        let windows = plan_inpaint_windows(&mask);
        assert_eq!(windows.len(), 1);
        assert_eq!((windows[0].w, windows[0].h), (100, 80));
        assert_covers_mask(&mask, &windows);
    }

    // ---- inpaint_core (fake inference, no model) --------------------------

    fn red_tile(_: &RgbImage, _: &GrayImage) -> Result<RgbImage> {
        Ok(RgbImage::from_pixel(TILE, TILE, image::Rgb([255, 0, 0])))
    }

    #[test]
    fn inpaint_rejects_size_mismatch_without_inference() {
        let image = RgbImage::new(10, 10);
        let mask = GrayImage::new(10, 9);
        let mut calls = 0usize;
        let r = inpaint_core(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        });
        assert!(matches!(r, Err(MlError::InvalidModel(_))));
        assert_eq!(calls, 0);
    }

    #[test]
    fn inpaint_rejects_empty_image() {
        let image = RgbImage::new(0, 0);
        let mask = GrayImage::new(0, 0);
        let r = inpaint_core(&image, &mask, red_tile);
        assert!(matches!(r, Err(MlError::InvalidModel(_))));
    }

    #[test]
    fn inpaint_empty_mask_returns_original_without_inference() {
        let image = RgbImage::from_pixel(50, 40, image::Rgb([30, 60, 90]));
        let mask = GrayImage::new(50, 40);
        let mut calls = 0usize;
        let (out, report) = inpaint_core(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        })
        .expect("empty mask must succeed");
        assert_eq!(calls, 0);
        assert_eq!(report.planned_windows, 0);
        assert_eq!(out.as_raw(), image.as_raw());
    }

    #[test]
    fn inpaint_changes_only_masked_pixels() {
        let image = RgbImage::from_pixel(60, 50, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(60, 50, &[(5, 5, 15, 15)]);
        let (out, _) = inpaint_core(&image, &mask, red_tile).expect("inpaint");
        assert_eq!(out.dimensions(), (60, 50));
        for (x, y, p) in out.enumerate_pixels() {
            if mask.get_pixel(x, y)[0] > 0 {
                assert_eq!(p.0, [255, 0, 0], "masked pixel ({x},{y}) not inpainted");
            } else {
                assert_eq!(p.0, [30, 60, 90], "unmasked pixel ({x},{y}) changed");
            }
        }
    }

    #[test]
    fn inpaint_masked_pixels_at_image_corners_are_all_filled() {
        // Pixels on the window edge get near-zero feather weight; they must
        // still be written (acc_w > 0), never left as the original colour.
        let (w, h) = (600, 700);
        let image = RgbImage::from_pixel(w, h, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(w, h, &[(0, 0, 3, 3), (w - 3, h - 3, w, h)]);
        let (out, _) = inpaint_core(&image, &mask, red_tile).expect("inpaint");
        for (x, y, m) in mask.enumerate_pixels() {
            if m[0] > 0 {
                assert_eq!(
                    out.get_pixel(x, y).0,
                    [255, 0, 0],
                    "corner pixel ({x},{y}) left unfilled"
                );
            }
        }
    }

    #[test]
    fn inpaint_small_image_pads_tile_to_512() {
        let image = RgbImage::from_pixel(100, 80, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(100, 80, &[(10, 10, 20, 20)]);
        let mut tile_sizes = Vec::new();
        let (out, _) = inpaint_core(&image, &mask, |a, b| {
            tile_sizes.push(a.dimensions());
            red_tile(a, b)
        })
        .expect("inpaint");
        assert_eq!(tile_sizes, vec![(TILE, TILE)]);
        assert_eq!(out.dimensions(), (100, 80));
        assert_eq!(out.get_pixel(15, 15).0, [255, 0, 0]);
    }

    #[test]
    fn inpaint_report_counts_inferred_windows() {
        let (w, h) = (600, 700);
        let image = RgbImage::from_pixel(w, h, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(w, h, &[(20, 20, 40, 40), (500, 600, 520, 620)]);
        let mut calls = 0usize;
        let (_, report) = inpaint_core(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        })
        .expect("inpaint");
        assert!(report.planned_windows >= 1);
        assert_eq!(report.inferred_windows, calls);
        assert_eq!(report.planned_windows, calls);
    }

    #[test]
    fn inpaint_propagates_inference_error() {
        let image = RgbImage::from_pixel(60, 50, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(60, 50, &[(5, 5, 15, 15)]);
        let r = inpaint_core(&image, &mask, |_, _| Err(MlError::Inference("boom".into())));
        assert!(matches!(r, Err(MlError::Inference(_))));
    }

    // ---- coarse (single full-page downscale) mode ----------------------

    #[test]
    fn coarse_layout_fits_large_page_preserving_aspect() {
        let l = coarse_layout(1969, 2880, 512);
        assert_eq!(l.tile, 512);
        assert!(l.sw <= 512 && l.sh <= 512, "must fit in tile: {l:?}");
        assert!(l.sw >= 1 && l.sh >= 1);
        // Aspect ratio preserved (within integer rounding).
        let src_ratio = 1969.0f64 / 2880.0;
        let dst_ratio = l.sw as f64 / l.sh as f64;
        assert!(
            (src_ratio - dst_ratio).abs() < 0.02,
            "aspect ratio drift: src={src_ratio} dst={dst_ratio} {l:?}"
        );
        // Must use the full tile on the limiting dimension.
        assert!(
            l.sw == 512 || l.sh == 512,
            "one dimension should fill tile: {l:?}"
        );
        assert!(l.ox + l.sw <= 512);
        assert!(l.oy + l.sh <= 512);
    }

    #[test]
    fn coarse_layout_small_image_fits_inside_tile() {
        let l = coarse_layout(100, 80, 512);
        assert_eq!(l.tile, 512);
        assert!(l.sw <= 512 && l.sh <= 512);
        assert!(l.sw >= 1 && l.sh >= 1);
        // No upscale beyond tile: small image may be scaled up to fit tile or kept; either is acceptable
        // as long as it fits and preserves aspect. We only require it fits.
        let src_ratio = 100.0f64 / 80.0;
        let dst_ratio = l.sw as f64 / l.sh as f64;
        assert!(
            (src_ratio - dst_ratio).abs() < 0.03,
            "aspect ratio drift: {l:?}"
        );
    }

    #[test]
    fn coarse_layout_exact_tile() {
        let l = coarse_layout(512, 512, 512);
        assert_eq!((l.sw, l.sh), (512, 512));
        assert_eq!((l.ox, l.oy), (0, 0));
    }

    #[test]
    fn downscale_mask_covering_marks_any_masked_source_pixel() {
        // Task requirement: "any mask pixel -> nonzero" after downscale.
        let (w, h) = (1969u32, 2880u32);
        let mut mask = GrayImage::new(w, h);
        // Scatter single pixels across the whole page, including corners/edges.
        let points: &[(u32, u32)] = &[
            (0, 0),
            (w - 1, 0),
            (0, h - 1),
            (w - 1, h - 1),
            (w / 2, h / 2),
            (10, 500),
            (1900, 2800),
            (500, 100),
            (123, 456),
            (777, 1999),
            (1500, 2500),
        ];
        for &(x, y) in points {
            mask.put_pixel(x, y, image::Luma([255]));
        }
        // Also a thin 1px horizontal line and a small rect.
        for x in 100..200 {
            mask.put_pixel(x, 1400, image::Luma([255]));
        }
        for y in 2000..2010 {
            for x in 300..320 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }

        let layout = coarse_layout(w, h, TILE);
        let small = downscale_mask_covering(&mask, layout);
        assert_eq!(small.dimensions(), (TILE, TILE));

        // Every masked source pixel must map to a nonzero destination pixel.
        for (x, y, p) in mask.enumerate_pixels() {
            if p[0] == 0 {
                continue;
            }
            let dx = layout.ox + ((x as u64 * layout.sw as u64) / w as u64) as u32;
            let dy = layout.oy + ((y as u64 * layout.sh as u64) / h as u64) as u32;
            let dx = dx.min(layout.ox + layout.sw.saturating_sub(1));
            let dy = dy.min(layout.oy + layout.sh.saturating_sub(1));
            assert!(
                small.get_pixel(dx, dy)[0] > 0,
                "masked source ({x},{y}) mapped to zero at ({dx},{dy}), layout={layout:?}"
            );
        }

        // Unmasked padding must remain zero.
        for y in 0..TILE {
            for x in 0..TILE {
                let inside = x >= layout.ox
                    && x < layout.ox + layout.sw
                    && y >= layout.oy
                    && y < layout.oy + layout.sh;
                if !inside {
                    assert_eq!(
                        small.get_pixel(x, y)[0],
                        0,
                        "padding pixel ({x},{y}) must be zero"
                    );
                }
            }
        }
    }

    #[test]
    fn coarse_inpaint_empty_mask_returns_original_without_inference() {
        let image = RgbImage::from_pixel(1969, 2880, image::Rgb([30, 60, 90]));
        let mask = GrayImage::new(1969, 2880);
        let mut calls = 0usize;
        let (out, report) = inpaint_core_coarse(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        })
        .expect("empty mask must succeed");
        assert_eq!(calls, 0);
        assert_eq!(out.as_raw(), image.as_raw());
        assert_eq!(report.inferred_windows, 0);
    }

    #[test]
    fn coarse_inpaint_changes_only_masked_pixels() {
        let image = RgbImage::from_pixel(60, 50, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(60, 50, &[(5, 5, 15, 15)]);
        let (out, report) = inpaint_core_coarse(&image, &mask, red_tile).expect("inpaint");
        assert_eq!(out.dimensions(), (60, 50));
        assert_eq!(report.inferred_windows, 1);
        for (x, y, p) in out.enumerate_pixels() {
            if mask.get_pixel(x, y)[0] > 0 {
                assert_eq!(p.0, [255, 0, 0], "masked pixel ({x},{y}) not inpainted");
            } else {
                assert_eq!(p.0, [30, 60, 90], "unmasked pixel ({x},{y}) changed");
            }
        }
    }

    #[test]
    fn coarse_inpaint_covers_all_masked_pixels_on_large_spread_mask() {
        // Simulates the real case: many small masked regions spread over a big page.
        let (w, h) = (800u32, 1200u32);
        let image = RgbImage::from_pixel(w, h, image::Rgb([30, 60, 90]));
        let mut rects = Vec::new();
        for row in 0..8 {
            for col in 0..4 {
                rects.push((
                    col * 180 + 20,
                    row * 140 + 20,
                    col * 180 + 60,
                    row * 140 + 50,
                ));
            }
        }
        let mask = mask_with_rects(w, h, &rects);
        let mut calls = 0usize;
        let (out, report) = inpaint_core_coarse(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        })
        .expect("inpaint");
        assert_eq!(calls, 1, "non-white coarse fill should stay on coarse path");
        assert_eq!(report.inferred_windows, 1);
        for (x, y, m) in mask.enumerate_pixels() {
            if m[0] > 0 {
                assert_eq!(
                    out.get_pixel(x, y).0,
                    [255, 0, 0],
                    "masked pixel ({x},{y}) not covered"
                );
            } else {
                assert_eq!(
                    out.get_pixel(x, y).0,
                    [30, 60, 90],
                    "unmasked pixel ({x},{y}) changed"
                );
            }
        }
    }

    #[test]
    fn coarse_inpaint_keeps_one_inference_when_fill_matches_boundary() {
        let image = RgbImage::from_pixel(900, 500, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(900, 500, &[(100, 100, 140, 140)]);
        let mut calls = 0;
        let (out, report) = inpaint_core_coarse(&image, &mask, |_, _| {
            calls += 1;
            Ok(RgbImage::from_pixel(TILE, TILE, image::Rgb([30, 60, 90])))
        })
        .expect("coarse-only path");
        assert_eq!(calls, 1);
        assert_eq!(report.inferred_windows, 1);
        assert_eq!(out.get_pixel(110, 110).0, [30, 60, 90]);
        assert_eq!(out.get_pixel(500, 300).0, [30, 60, 90]);
    }

    #[test]
    fn coarse_inpaint_rejects_size_mismatch() {
        let image = RgbImage::new(10, 10);
        let mask = GrayImage::new(10, 9);
        let mut calls = 0usize;
        let r = inpaint_core_coarse(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        });
        assert!(matches!(r, Err(MlError::InvalidModel(_))));
        assert_eq!(calls, 0);
    }

    #[test]
    fn coarse_inpaint_small_image_pads_tile_to_512() {
        let image = RgbImage::from_pixel(100, 80, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(100, 80, &[(10, 10, 20, 20)]);
        let mut tile_sizes = Vec::new();
        let (out, report) = inpaint_core_coarse(&image, &mask, |a, b| {
            tile_sizes.push(a.dimensions());
            red_tile(a, b)
        })
        .expect("inpaint");
        assert_eq!(tile_sizes, vec![(TILE, TILE)]);
        assert_eq!(out.dimensions(), (100, 80));
        assert_eq!(report.inferred_windows, 1);
        assert_eq!(out.get_pixel(15, 15).0, [255, 0, 0]);
    }

    #[test]
    fn coarse_quality_rejects_white_fill_against_dark_boundary_but_accepts_matching_fill() {
        let image = RgbImage::from_pixel(40, 40, image::Rgb([25, 30, 35]));
        let mask = mask_with_rects(40, 40, &[(10, 10, 30, 30)]);
        let white = RgbImage::from_pixel(40, 40, image::Rgb([245, 245, 245]));
        assert!(coarse_needs_refinement(&image, &white, &mask));
        let matching = RgbImage::from_pixel(40, 40, image::Rgb([25, 30, 35]));
        assert!(!coarse_needs_refinement(&image, &matching, &mask));
    }

    #[test]
    fn coarse_quality_skips_empty_mask_and_components_without_boundary() {
        let image = RgbImage::from_pixel(8, 8, image::Rgb([20, 20, 20]));
        let empty = GrayImage::new(8, 8);
        let white = RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255]));
        assert!(!coarse_needs_refinement(&image, &white, &empty));
        let full = GrayImage::from_pixel(8, 8, image::Luma([255]));
        assert!(!coarse_needs_refinement(&image, &white, &full));
    }

    #[test]
    fn coarse_refines_only_suspect_cluster_and_preserves_unmasked_pixels() {
        let mut image = RgbImage::from_pixel(900, 500, image::Rgb([20, 20, 20]));
        for y in 80..160 {
            for x in 680..760 {
                image.put_pixel(x, y, image::Rgb([255, 255, 255]));
            }
        }
        let mask = mask_with_rects(900, 500, &[(100, 100, 140, 140), (700, 100, 740, 140)]);
        let mut calls = 0usize;
        let (out, report) = inpaint_core_coarse(&image, &mask, |tile, tile_mask| {
            calls += 1;
            if calls == 1 {
                Ok(RgbImage::from_pixel(
                    TILE,
                    TILE,
                    image::Rgb([255, 255, 255]),
                ))
            } else {
                red_tile(tile, tile_mask)
            }
        })
        .expect("selective refinement");
        assert_eq!(
            calls, 2,
            "one coarse inference and one suspect-cluster window"
        );
        assert_eq!(report.inferred_windows, 2);
        assert_eq!(out.get_pixel(110, 110).0, [255, 0, 0]);
        assert_eq!(out.get_pixel(710, 110).0, [255, 255, 255]);
        assert_eq!(out.get_pixel(500, 300).0, [20, 20, 20]);
    }

    #[test]
    fn parse_lama_mode_values() {
        assert_eq!(parse_lama_mode("coarse").unwrap(), LamaMode::Coarse);
        assert_eq!(parse_lama_mode("windowed").unwrap(), LamaMode::Windowed);
        assert!(matches!(lama_mode_from_env_value(None), LamaMode::Coarse));
        assert!(matches!(
            lama_mode_from_env_value(Some("windowed".into())),
            LamaMode::Windowed
        ));
        assert!(parse_lama_mode("bogus").is_err());
    }

    #[test]
    fn windowed_inpaint_changes_only_masked_pixels() {
        let image = RgbImage::from_pixel(60, 50, image::Rgb([30, 60, 90]));
        let mask = mask_with_rects(60, 50, &[(5, 5, 15, 15)]);
        let (out, report) = inpaint_core_windowed(&image, &mask, red_tile).expect("inpaint");
        assert_eq!(out.dimensions(), (60, 50));
        assert_eq!(report.inferred_windows, 1);
        for (x, y, p) in out.enumerate_pixels() {
            if mask.get_pixel(x, y)[0] > 0 {
                assert_eq!(p.0, [255, 0, 0], "masked pixel ({x},{y}) not inpainted");
            } else {
                assert_eq!(p.0, [30, 60, 90], "unmasked pixel ({x},{y}) changed");
            }
        }
    }

    #[test]
    fn windowed_inpaint_spread_mask_plans_multiple_windows() {
        let (w, h) = (1969u32, 2880u32);
        let image = RgbImage::from_pixel(w, h, image::Rgb([30, 60, 90]));
        let mut rects = Vec::new();
        for row in 0..8 {
            for col in 0..4 {
                rects.push((
                    col * 400 + 20,
                    row * 320 + 20,
                    col * 400 + 60,
                    row * 320 + 50,
                ));
            }
        }
        let mask = mask_with_rects(w, h, &rects);
        let mut calls = 0usize;
        let (out, report) = inpaint_core_windowed(&image, &mask, |a, b| {
            calls += 1;
            red_tile(a, b)
        })
        .expect("inpaint");
        assert!(
            report.inferred_windows > 1,
            "spread mask should need multiple windows: {report:?}"
        );
        assert_eq!(report.inferred_windows, calls);
        for (x, y, m) in mask.enumerate_pixels() {
            if m[0] > 0 {
                assert_eq!(
                    out.get_pixel(x, y).0,
                    [255, 0, 0],
                    "masked pixel ({x},{y}) not covered"
                );
            } else {
                assert_eq!(
                    out.get_pixel(x, y).0,
                    [30, 60, 90],
                    "unmasked pixel ({x},{y}) changed"
                );
            }
        }
    }
}
