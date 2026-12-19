//! Reproduction example for the macOS CoreML EP failure.
//!
//! Loads all three ONNX models (detector, manga-ocr, lama) the same way the CLI
//! and server do at startup, then runs `Detector::detect` and
//! `MangaOcr::recognize` on the sample page. With all three models resident,
//! ORT used to pick the CoreML execution provider for some sessions, which
//! failed with the ONNX Runtime CoreML EP error
//! (`Unable to compute the prediction ... error code: -1`).
//!
//! Usage:
//! ```text
//! cargo run -p translate-jap-ml --example coreml_repro -- --models-dir data/models --image ~/Downloads/山姫の実 好美 第3話/01.webp
//! ```

use std::path::PathBuf;

use anyhow::{Context, Result};
use image::RgbImage;
use translate_jap_ml::{Detector, Lama, MangaOcr, ModelPaths};

fn default_image() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Downloads/山姫の実 好美 第3話/01.webp")
}

fn parse_args() -> (PathBuf, PathBuf) {
    let mut args = std::env::args().skip(1);
    let mut image: Option<PathBuf> = None;
    let mut models_dir = PathBuf::from("data/models");
    while let Some(a) = args.next() {
        if a == "--models-dir" {
            if let Some(v) = args.next() {
                models_dir = PathBuf::from(v);
            }
        } else if !a.starts_with('-') && image.is_none() {
            image = Some(PathBuf::from(a));
        }
    }
    (image.unwrap_or_else(default_image), models_dir)
}

fn pad_crop(image: &RgbImage, bbox: translate_jap_core::BBox, pad: f32) -> RgbImage {
    let (w, h) = image.dimensions();
    let b = bbox.pad(pad, w as f32, h as f32);
    let x = b.x1.floor().max(0.0) as u32;
    let y = b.y1.floor().max(0.0) as u32;
    let x2 = b.x2.ceil().min(w as f32) as u32;
    let y2 = b.y2.ceil().min(h as f32) as u32;
    let cw = (x2.saturating_sub(x)).max(1);
    let ch = (y2.saturating_sub(y)).max(1);
    image::imageops::crop_imm(image, x, y, cw, ch).to_image()
}

fn main() -> Result<()> {
    let (image_path, models_dir) = parse_args();
    println!("image: {}", image_path.display());
    println!("models_dir: {}", models_dir.display());

    let paths = ModelPaths::from_models_dir(&models_dir);
    let missing = paths.missing();
    if !missing.is_empty() {
        anyhow::bail!("missing model files: {:?}", missing);
    }

    let img = image::open(&image_path)
        .with_context(|| format!("open image {}", image_path.display()))?
        .to_rgb8();
    let (w, h) = img.dimensions();
    println!("image size: {}x{}", w, h);

    // Load all three models, like the CLI/서버 startup does.
    let detector = Detector::load(&paths.detector).context("load detector")?;
    let ocr = MangaOcr::load(&paths.ocr_dir).context("load ocr")?;
    let _lama = Lama::load(&paths.lama).context("load lama")?; // all three models must be resident
    println!("all three models loaded (detector, ocr, lama)");

    // Detector::detect on the sample page.
    let det = detector.detect(&img, 0.4, 0.5).context("detect")?;
    println!("detect ok: {} regions", det.regions.len());

    // MangaOcr::recognize on the first grouped region crop (if any).
    let regions = translate_jap_ml::group_and_order(det.regions.clone(), w, h);
    if let Some(r) = regions.first() {
        let crop = pad_crop(&img, r.bbox, 4.0);
        let text = ocr.recognize(&crop).context("recognize")?;
        println!("ocr first region: {:?}", text);
    } else {
        println!("recognize skipped (no regions)");
    }
    Ok(())
}
