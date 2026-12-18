//! LaMa manga inpainting (ONNX) with tiled blending.

use std::cmp::{max, min};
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
        let session = crate::build_session(model_path)?;
        info!(path = %model_path.display(), "lama model loaded");
        Ok(Self { session: Mutex::new(session) })
    }

    /// Inpaint masked regions of `image`.
    ///
    /// Mask convention: non-zero pixel means "inpaint this pixel".
    /// Pixels outside the mask are preserved exactly.
    pub fn inpaint(&self, image: &RgbImage, mask: &GrayImage) -> Result<RgbImage> {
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

        let t0 = Instant::now();
        let tile = max(32, TILE);
        let ovl = min(OVERLAP, tile.saturating_sub(1));
        let stride = tile.saturating_sub(ovl);

        let mut acc_r = vec![0f32; (w * h) as usize];
        let mut acc_g = vec![0f32; (w * h) as usize];
        let mut acc_b = vec![0f32; (w * h) as usize];
        let mut acc_w = vec![0f32; (w * h) as usize];

        for y0 in tile_starts(h, tile, stride) {
            for x0 in tile_starts(w, tile, stride) {
                let x1 = min(x0 + tile, w);
                let y1 = min(y0 + tile, h);
                let eff_w = x1 - x0;
                let eff_h = y1 - y0;

                let mut any_masked = false;
                'mask_check: for yy in 0..eff_h {
                    for xx in 0..eff_w {
                        if mask.get_pixel(x0 + xx, y0 + yy)[0] > 0 {
                            any_masked = true;
                            break 'mask_check;
                        }
                    }
                }
                if !any_masked {
                    continue;
                }

                let (tile_img, tile_mask) = extract_reflect_padded_tile(image, mask, x0, y0, eff_w, eff_h, tile);
                let tile_out = self.infer_tile(&tile_img, &tile_mask, tile)?;
                let weights = make_tile_weights(eff_w, eff_h, ovl);

                for yy in 0..eff_h {
                    for xx in 0..eff_w {
                        let gx = x0 + xx;
                        let gy = y0 + yy;
                        if mask.get_pixel(gx, gy)[0] == 0 {
                            continue;
                        }
                        let wgt = weights[(yy * eff_w + xx) as usize];
                        if wgt <= 0.0 {
                            continue;
                        }
                        let idx = (gy * w + gx) as usize;
                        let p = tile_out.get_pixel(xx, yy);
                        acc_r[idx] += p[0] as f32 * wgt;
                        acc_g[idx] += p[1] as f32 * wgt;
                        acc_b[idx] += p[2] as f32 * wgt;
                        acc_w[idx] += wgt;
                    }
                }
            }
        }

        let mut out = image.clone();
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                if mask.get_pixel(x, y)[0] == 0 {
                    continue;
                }
                let wsum = acc_w[idx];
                if wsum > 0.0 {
                    let r = (acc_r[idx] / wsum).clamp(0.0, 255.0) as u8;
                    let g = (acc_g[idx] / wsum).clamp(0.0, 255.0) as u8;
                    let b = (acc_b[idx] / wsum).clamp(0.0, 255.0) as u8;
                    out.put_pixel(x, y, image::Rgb([r, g, b]));
                }
            }
        }

        debug!(ms = t0.elapsed().as_millis(), w, h, "lama inpaint done");
        Ok(out)
    }

    fn infer_tile(&self, tile_img: &RgbImage, tile_mask: &GrayImage, tile: u32) -> Result<RgbImage> {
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

fn tile_starts(full: u32, tile: u32, stride: u32) -> Vec<u32> {
    if full == 0 { return vec![0]; }
    if full <= tile { return vec![0]; }
    let mut starts = Vec::new();
    let mut pos: u32 = 0;
    while pos + tile < full {
        starts.push(pos);
        let next = pos.saturating_add(stride);
        if next == pos { break; }
        pos = next;
        if starts.len() > (full as usize + 2) { break; }
    }
    let last = full - tile;
    if starts.last().copied() != Some(last) {
        starts.push(last);
    }
    starts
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
            let rx = if eff_w == 0 { 0 } else { reflect_index(xx, eff_w) };
            out_img.put_pixel(xx, yy, *out_img.get_pixel(rx, yy));
            out_msk.put_pixel(xx, yy, *out_msk.get_pixel(rx, yy));
        }
    }
    // Reflect bottom.
    for yy in eff_h..tile {
        let sy = if eff_h == 0 { 0 } else { reflect_index(yy, eff_h) };
        for xx in 0..tile {
            out_img.put_pixel(xx, yy, *out_img.get_pixel(xx, sy));
            out_msk.put_pixel(xx, yy, *out_msk.get_pixel(xx, sy));
        }
    }
    (out_img, out_msk)
}

fn reflect_index(i: u32, len: u32) -> u32 {
    if len <= 1 { return 0; }
    let period = 2 * len - 2;
    let mut m = i % period;
    if m >= len { m = period - m; }
    m.min(len - 1)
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

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<Lama>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_starts_cover_range() {
        let starts = tile_starts(1000, 512, 384);
        assert_eq!(starts.first().copied(), Some(0));
        assert_eq!(starts.last().copied(), Some(488));
        assert!(*starts.last().unwrap() + 512 >= 1000);
        for w in starts.windows(2) { assert!(w[0] < w[1]); }
    }

    #[test]
    fn tile_starts_small_image() {
        assert_eq!(tile_starts(100, 512, 384), vec![0]);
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
}
