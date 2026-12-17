//! Comic text detector (ONNX) wrapper.

use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use image::{DynamicImage, GrayImage, RgbImage};
use ndarray::Array4;
use ort::inputs;
use ort::session::Session;
use ort::value::TensorRef;
use tracing::{debug, info};

use translate_jap_core::{BBox, RegionClass};

use crate::error::{MlError, Result};
use crate::postprocess::{nms, DetectedRegion};

const INPUT_SIZE: u32 = 1024;
const MASK_THRESHOLD: f32 = 30.0;

/// ONNX text detector. Holds a single session behind a mutex.
pub struct Detector {
    session: Mutex<Session>,
}

impl Detector {
    /// Load the detector model from an ONNX file.
    pub fn load(model_path: &Path) -> Result<Self> {
        if !model_path.is_file() {
            return Err(MlError::MissingModel(model_path.to_path_buf()));
        }
        let session = Session::builder()?
            .with_optimization_level(ort::session::builder::GraphOptimizationLevel::Level3)?
            .commit_from_file(model_path)?;
        info!(path = %model_path.display(), "detector model loaded");
        Ok(Self {
            session: Mutex::new(session),
        })
    }

    /// Detect text regions and produce a text mask.
    ///
    /// - `conf_threshold`: minimum confidence (e.g. 0.4)
    /// - `nms_threshold`: IoU threshold for per-class NMS (e.g. 0.5)
    pub fn detect(
        &self,
        image: &RgbImage,
        conf_threshold: f32,
        nms_threshold: f32,
    ) -> Result<DetectionOutput> {
        let (orig_w, orig_h) = image.dimensions();
        if orig_w == 0 || orig_h == 0 {
            return Err(MlError::InvalidModel("input image is empty".into()));
        }

        let t0 = Instant::now();
        let resized = image::imageops::resize(
            image,
            INPUT_SIZE,
            INPUT_SIZE,
            image::imageops::FilterType::CatmullRom,
        );

        let mut input = Array4::<f32>::zeros((1, 3, INPUT_SIZE as usize, INPUT_SIZE as usize));
        for (x, y, pixel) in resized.enumerate_pixels() {
            let x = x as usize;
            let y = y as usize;
            input[[0, 0, y, x]] = pixel[0] as f32 / 255.0;
            input[[0, 1, y, x]] = pixel[1] as f32 / 255.0;
            input[[0, 2, y, x]] = pixel[2] as f32 / 255.0;
        }

        let mut session = self
            .session
            .lock()
            .map_err(|_| MlError::Inference("detector session mutex poisoned".into()))?;

        let outputs = session.run(inputs![
            "images" => TensorRef::from_array_view(input.view())?
        ])?;

        let blk = outputs["blk"].try_extract_array::<f32>()?;
        let blk = blk.view();

        let w_ratio = orig_w as f32 / INPUT_SIZE as f32;
        let h_ratio = orig_h as f32 / INPUT_SIZE as f32;

        let mut regions: Vec<DetectedRegion> = Vec::new();
        let n = blk.shape().get(1).copied().unwrap_or(0);
        for i in 0..n {
            let conf = blk[[0, i, 4]];
            if conf < conf_threshold {
                continue;
            }
            let score0 = blk[[0, i, 5]];
            let score1 = blk[[0, i, 6]];
            let class = if score1 > score0 {
                RegionClass::Narration
            } else {
                RegionClass::Speech
            };

            let cx = blk[[0, i, 0]] * w_ratio;
            let cy = blk[[0, i, 1]] * h_ratio;
            let bw = blk[[0, i, 2]] * w_ratio;
            let bh = blk[[0, i, 3]] * h_ratio;
            let bbox = BBox::new(cx - bw / 2.0, cy - bh / 2.0, cx + bw / 2.0, cy + bh / 2.0)
                .clamp(orig_w as f32, orig_h as f32);
            if bbox.is_empty() {
                continue;
            }
            regions.push(DetectedRegion {
                bbox,
                confidence: conf,
                class,
            });
        }

        let before_nms = regions.len();
        let regions = nms(regions, nms_threshold);

        // Mask output: [1,1,1024,1024] -> threshold -> resize back to original.
        let seg = outputs["seg"].try_extract_array::<f32>()?;
        let seg = seg.view();
        // Build 1024x1024 GrayImage.
        let mut mask_small = GrayImage::new(INPUT_SIZE, INPUT_SIZE);
        for y in 0..INPUT_SIZE as usize {
            for x in 0..INPUT_SIZE as usize {
                let v = seg[[0, 0, y, x]];
                let val = (255.0 * v).round();
                let px = if val < MASK_THRESHOLD { 0u8 } else { val.clamp(0.0, 255.0) as u8 };
                mask_small.put_pixel(x as u32, y as u32, image::Luma([px]));
            }
        }
        let mask = DynamicImage::ImageLuma8(mask_small)
            .resize_exact(orig_w, orig_h, image::imageops::FilterType::CatmullRom)
            .into_luma8();

        let ms = t0.elapsed().as_millis();
        debug!(
            raw_boxes = before_nms,
            kept = regions.len(),
            ms = ms,
            "detector inference done"
        );

        Ok(DetectionOutput { regions, mask })
    }
}

/// Full detector output.
#[derive(Debug, Clone)]
pub struct DetectionOutput {
    /// Detected regions (after confidence filter + NMS), in original pixel coords.
    pub regions: Vec<DetectedRegion>,
    /// Text mask at original image size (255 = text).
    pub mask: GrayImage,
}

// Compile-time Send + Sync assertion.
#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<Detector>();
}
