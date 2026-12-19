use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use image::RgbImage;
use serde::Serialize;
use translate_jap_ml::{dilate_mask, group_and_order, Detector, Lama, MangaOcr, ModelPaths};

#[derive(Debug, Serialize)]
struct OcrEntry {
    index: usize,
    class: String,
    bbox: [f32; 4],
    text: String,
    ms: u64,
}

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

fn draw_boxes(mut img: RgbImage, regions: &[translate_jap_ml::TextRegion]) -> RgbImage {
    for r in regions.iter() {
        let color = match r.class {
            translate_jap_core::RegionClass::Speech => image::Rgb([255u8, 50, 50]),
            translate_jap_core::RegionClass::Narration => image::Rgb([50, 120, 255]),
            translate_jap_core::RegionClass::Sfx => image::Rgb([50, 200, 80]),
            translate_jap_core::RegionClass::Other => image::Rgb([240, 200, 40]),
        };
        let (w, h) = img.dimensions();
        let x1 = (r.bbox.x1.max(0.0) as u32).min(w.saturating_sub(1));
        let y1 = (r.bbox.y1.max(0.0) as u32).min(h.saturating_sub(1));
        let x2 = (r.bbox.x2.max(0.0) as u32).min(w.saturating_sub(1));
        let y2 = (r.bbox.y2.max(0.0) as u32).min(h.saturating_sub(1));
        for x in x1..=x2 {
            for t in 0..2u32 {
                if y1 + t < h {
                    img.put_pixel(x, y1 + t, color);
                }
                if y2 >= t && y2 - t < h {
                    img.put_pixel(x, y2 - t, color);
                }
            }
        }
        for y in y1..=y2 {
            for t in 0..2u32 {
                if x1 + t < w {
                    img.put_pixel(x1 + t, y, color);
                }
                if x2 >= t && x2 - t < w {
                    img.put_pixel(x2 - t, y, color);
                }
            }
        }
    }
    img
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
    println!("size: {}x{}", w, h);
    fs::create_dir_all("data/debug").context("create data/debug")?;

    let t0 = Instant::now();
    let detector = Detector::load(&paths.detector).context("load detector")?;
    let det_load_ms = t0.elapsed().as_millis();
    let t0 = Instant::now();
    let det = detector.detect(&img, 0.4, 0.5).context("detect")?;
    let det_ms = t0.elapsed().as_millis();
    println!("detector loaded: {} ms", det_load_ms);
    println!(
        "detector: raw_boxes={} detect_ms={}",
        det.regions.len(),
        det_ms
    );

    det.mask
        .save("data/debug/detect-mask.png")
        .context("save mask")?;
    println!("mask: data/debug/detect-mask.png");

    let regions = group_and_order(det.regions.clone(), w, h);
    println!("grouped regions: {}", regions.len());
    for (i, r) in regions.iter().enumerate() {
        println!(
            "  [{}] class={} conf={:.3} bbox=({:.1},{:.1},{:.1},{:.1}) size={:.0}x{:.0}",
            i,
            r.class.as_str(),
            r.confidence,
            r.bbox.x1,
            r.bbox.y1,
            r.bbox.x2,
            r.bbox.y2,
            r.bbox.width(),
            r.bbox.height()
        );
    }

    let boxed = draw_boxes(img.clone(), &regions);
    boxed.save("data/debug/boxes.png").context("save boxes")?;
    println!("boxes: data/debug/boxes.png");

    let t0 = Instant::now();
    let ocr = MangaOcr::load(&paths.ocr_dir).context("load ocr")?;
    let ocr_load_ms = t0.elapsed().as_millis();
    println!("ocr loaded: {} ms", ocr_load_ms);

    let mut ocr_entries: Vec<OcrEntry> = Vec::new();
    let mut ocr_total_ms: u64 = 0;
    for (i, r) in regions.iter().enumerate() {
        let crop = pad_crop(&img, r.bbox, 4.0);
        let crop_path = format!("data/debug/region-{:02}.png", i);
        crop.save(&crop_path)
            .with_context(|| format!("save {crop_path}"))?;
        let t0 = Instant::now();
        let text = ocr
            .recognize(&crop)
            .with_context(|| format!("ocr region {i}"))?;
        let ms = t0.elapsed().as_millis() as u64;
        ocr_total_ms += ms;
        println!("  ocr[{}] {}ms: {}", i, ms, text);
        ocr_entries.push(OcrEntry {
            index: i,
            class: r.class.as_str().to_string(),
            bbox: r.bbox.to_array(),
            text,
            ms,
        });
    }
    let ocr_json = serde_json::to_string_pretty(&ocr_entries)?;
    fs::write("data/debug/ocr.json", ocr_json).context("write ocr.json")?;
    println!(
        "ocr total: {}ms for {} regions",
        ocr_total_ms,
        regions.len()
    );
    println!("ocr json: data/debug/ocr.json");

    let t0 = Instant::now();
    let lama = Lama::load(&paths.lama).context("load lama")?;
    let lama_load_ms = t0.elapsed().as_millis();
    println!("lama loaded: {} ms", lama_load_ms);
    let mask = dilate_mask(&det.mask, 2);
    mask.save("data/debug/detect-mask-dilated.png").ok();
    let t0 = Instant::now();
    let clean = lama.inpaint(&img, &mask).context("inpaint")?;
    let inpaint_ms = t0.elapsed().as_millis();
    clean.save("data/debug/clean.png").context("save clean")?;
    println!("inpaint: {} ms", inpaint_ms);
    println!("clean: data/debug/clean.png");
    println!("DONE");
    Ok(())
}
