//! Real-model LaMa inpaint benchmark (release build recommended).
//!
//! Usage:
//!   cargo run -p translate-jap-ml --release --example lama_bench -- [--models-dir DIR] [--out-dir DIR] [--mode both|coarse|windowed] [IMAGE ...]
//!
//! - If no IMAGE is given, defaults to 3 representative sample pages (01/14/33.webp).
//! - MASK is resolved by image bytes SHA-256 -> `data/cache/masks/{sha}.png` (same as pipeline).
//! - Use `--mask PATH` after an image to override mask for that image (positional pair: IMAGE MASK).
//! - Outputs are saved under `data/debug/`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{bail, Context, Result};
use image::GrayImage;
use translate_jap_core::sha256_hex;
use translate_jap_ml::{Lama, ModelPaths};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Coarse,
    Windowed,
    Both,
}

impl Mode {
    fn parse(s: &str) -> Self {
        match s {
            "coarse" => Self::Coarse,
            "windowed" => Self::Windowed,
            _ => Self::Both,
        }
    }
}

struct Args {
    images: Vec<PathBuf>,
    explicit_mask: Option<PathBuf>,
    models_dir: PathBuf,
    out_dir: PathBuf,
    mode: Mode,
}

fn default_images() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let base = home.join("Downloads/山姫の実 好美 第3話");
    ["01.webp", "14.webp", "33.webp"]
        .into_iter()
        .map(|n| base.join(n))
        .collect()
}

fn parse_args() -> Args {
    let mut positional: Vec<PathBuf> = Vec::new();
    let mut models_dir = PathBuf::from("data/models");
    let mut out_dir = PathBuf::from("data/debug");
    let mut mode = Mode::Both;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--models-dir" => {
                if let Some(v) = it.next() {
                    models_dir = PathBuf::from(v);
                }
            }
            "--out-dir" => {
                if let Some(v) = it.next() {
                    out_dir = PathBuf::from(v);
                }
            }
            "--mode" => {
                if let Some(v) = it.next() {
                    mode = Mode::parse(&v);
                }
            }
            _ if !a.starts_with('-') => positional.push(PathBuf::from(a)),
            _ => {}
        }
    }
    // Back-compat: if exactly 2 positional args and second is a png, treat as image+mask.
    let (images, explicit_mask) = if positional.len() == 2
        && positional[1].extension().and_then(|s| s.to_str()) == Some("png")
    {
        (vec![positional[0].clone()], Some(positional[1].clone()))
    } else if positional.is_empty() {
        (default_images(), None)
    } else {
        (positional, None)
    };
    Args { images, explicit_mask, models_dir, out_dir, mode }
}

fn find_mask_for_image(image_path: &Path) -> Result<PathBuf> {
    let bytes = std::fs::read(image_path).with_context(|| format!("read {}", image_path.display()))?;
    let sha = sha256_hex(&bytes);
    let p = Path::new("data/cache/masks").join(format!("{sha}.png"));
    if p.is_file() {
        return Ok(p);
    }
    bail!(
        "no cached mask for {} (sha256={sha}, expected {})",
        image_path.display(),
        p.display()
    );
}

fn mask_coverage(mask: &GrayImage) -> f64 {
    let total = (mask.width() as u64) * (mask.height() as u64);
    if total == 0 {
        return 0.0;
    }
    let on = mask.pixels().filter(|p| p[0] > 0).count() as u64;
    (on as f64) * 100.0 / (total as f64)
}

fn run_one_mode(
    lama: &Lama,
    img: &image::RgbImage,
    mask: &GrayImage,
    mode: &str,
) -> Result<(image::RgbImage, usize, usize, u128, u128)> {
    // The library dispatches by env var.
    std::env::set_var("TRANSLATE_JAP_LAMA_MODE", mode);
    let t0 = Instant::now();
    let (out, report) = lama.inpaint_report(img, mask).with_context(|| format!("inpaint ({mode})"))?;
    let total_ms = t0.elapsed().as_millis();
    Ok((out, report.planned_windows, report.inferred_windows, report.infer_ms, total_ms))
}

fn main() -> Result<()> {
    let args = parse_args();
    std::fs::create_dir_all(&args.out_dir).with_context(|| format!("create {}", args.out_dir.display()))?;

    let paths = ModelPaths::from_models_dir(&args.models_dir);
    let missing = paths.missing();
    if !missing.is_empty() {
        bail!("missing model files: {:?}", missing);
    }
    let lama = Lama::load(&paths.lama).context("load lama")?;

    println!("mode={:?} images={}", args.mode, args.images.len());
    println!("image\tmask_coverage\tmode\tplanned\tinferred\tinfer_ms\ttotal_ms\toutput");

    for image_path in &args.images {
        let img = image::open(image_path)
            .with_context(|| format!("open image {}", image_path.display()))?
            .to_rgb8();
        let (w, h) = img.dimensions();
        let mask_path = match &args.explicit_mask {
            Some(p) => p.clone(),
            None => find_mask_for_image(image_path)?,
        };
        let mask: GrayImage = image::open(&mask_path)
            .with_context(|| format!("open mask {}", mask_path.display()))?
            .to_luma8();
        if mask.dimensions() != (w, h) {
            bail!("mask {}x{} does not match image {}x{} ({})", mask.width(), mask.height(), w, h, image_path.display());
        }
        let cov = mask_coverage(&mask);
        let stem = image_path.file_stem().and_then(|s| s.to_str()).unwrap_or("img");

        let modes: Vec<&str> = match args.mode {
            Mode::Coarse => vec!["coarse"],
            Mode::Windowed => vec!["windowed"],
            Mode::Both => vec!["windowed", "coarse"],
        };
        for m in modes {
            let (out, planned, inferred, infer_ms, total_ms) = run_one_mode(&lama, &img, &mask, m)?;
            let out_name = format!("{stem}_{m}.png");
            let out_path = args.out_dir.join(&out_name);
            out.save(&out_path).with_context(|| format!("save {}", out_path.display()))?;
            println!(
                "{}\t{:.2}%\t{}\t{}\t{}\t{}\t{}\t{}",
                image_path.display(),
                cov,
                m,
                planned,
                inferred,
                infer_ms,
                total_ms,
                out_path.display()
            );
        }
    }
    println!("DONE");
    Ok(())
}
