//! Visual probe for small-bubble readability and auto-bold short digits.
//!
//! Writes PNGs with the region bboxes outlined in grey so the typeset text can
//! be compared by eye:
//! - `tiny_before.png`: small readability floor set back to 13px (previous behaviour, approximated)
//! - `tiny_after.png`: current defaults (small floor 18px, small growth cap 32px)
//! - `digits_auto_vs_normal.png`: left `33` with no style (auto bold), right `33` with explicit `bold: Some(false)`
//!
//! Usage:
//!   cargo run -p translate-jap-render --example render_tiny_probe -- /tmp/render_tiny

use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};
use translate_jap_core::{BBox, RegionClass};
use translate_jap_render::{encode_png, render_page, RenderOptions, RenderRegion};

const TEXTS: [&str; 4] = [
    "앗",
    "꺄앗하",
    "기분이 좋아서 흐음",
    "자, 다음 이곳은 좋아요♪",
];

fn region(bbox: BBox, text: &str, bold: Option<bool>) -> RenderRegion {
    RenderRegion {
        bbox,
        ko: text.to_string(),
        class: RegionClass::Speech,
        font_size: None,
        bold,
    }
}

/// Draw a 1px grey outline around `bbox` (probe-only annotation).
fn outline(canvas: &mut RgbImage, bbox: &BBox) {
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    let (x1, y1) = (bbox.x1.round() as i32, bbox.y1.round() as i32);
    let (x2, y2) = (bbox.x2.round() as i32, bbox.y2.round() as i32);
    for x in x1..=x2 {
        for y in [y1, y2] {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                canvas.put_pixel(x as u32, y as u32, Rgb([160, 160, 160]));
            }
        }
    }
    for y in y1..=y2 {
        for x in [x1, x2] {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                canvas.put_pixel(x as u32, y as u32, Rgb([160, 160, 160]));
            }
        }
    }
}

fn write_png(path: &Path, img: &RgbImage) -> anyhow::Result<()> {
    fs::write(path, encode_png(img)?)?;
    println!("wrote {}", path.display());
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/render_tiny"));
    fs::create_dir_all(&out_dir)?;

    let font = PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf");
    let after = RenderOptions {
        font_path: font.clone(),
        ..RenderOptions::default()
    };
    let before = RenderOptions {
        font_path: font,
        small_readable_min_font_size: 13.0,
        small_readable_page_height_ratio: 0.008,
        small_readable_min_bound: 20.0,
        small_readable_max_bound: 32.0,
        small_expand_max_px: 40.0,
        ..RenderOptions::default()
    };

    let width = 20 + TEXTS.len() as u32 * 150;
    let bubbles: Vec<BBox> = (0..TEXTS.len())
        .map(|i| {
            let x = 20.0 + i as f32 * 150.0;
            BBox::new(x, 20.0, x + 60.0, 70.0)
        })
        .collect();
    let regions: Vec<RenderRegion> = bubbles
        .iter()
        .zip(TEXTS)
        .map(|(bbox, text)| region(*bbox, text, None))
        .collect();

    for (name, opts) in [("tiny_before.png", &before), ("tiny_after.png", &after)] {
        let background = RgbImage::from_pixel(width, 100, Rgb([255, 255, 255]));
        let mut rendered = render_page(&background, &regions, opts)?;
        for bbox in &bubbles {
            outline(&mut rendered, bbox);
        }
        write_png(&out_dir.join(name), &rendered)?;
    }

    let digits_bg = RgbImage::from_pixel(240, 120, Rgb([255, 255, 255]));
    let digit_regions = vec![
        region(BBox::new(20.0, 20.0, 100.0, 100.0), "33", None),
        region(BBox::new(140.0, 20.0, 220.0, 100.0), "33", Some(false)),
    ];
    let mut digits = render_page(&digits_bg, &digit_regions, &after)?;
    for region in &digit_regions {
        outline(&mut digits, &region.bbox);
    }
    write_png(&out_dir.join("digits_auto_vs_normal.png"), &digits)?;
    Ok(())
}
