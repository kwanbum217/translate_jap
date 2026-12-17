use std::fs;
use std::path::PathBuf;

use image::{Rgb, RgbImage};
use translate_jap_core::{BBox, RegionClass};
use translate_jap_render::{encode_png, render_page, RenderOptions, RenderRegion};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf"));

    let bg = RgbImage::from_pixel(800, 1200, Rgb([255, 255, 255]));
    let regions = vec![
        RenderRegion {
            bbox: BBox::new(80.0, 80.0, 320.0, 180.0),
            ko: "안녕!".to_string(),
            class: RegionClass::Speech,
            font_size: None,
            bold: None,
        },
        RenderRegion {
            bbox: BBox::new(420.0, 120.0, 740.0, 320.0),
            ko: "이건 조금 더 긴 대사입니다. 말풍선 안에서 자연스럽게 줄바꿈되어야 하고, 가운데 정렬도 유지되어야 합니다.".to_string(),
            class: RegionClass::Speech,
            font_size: None,
            bold: None,
        },
        RenderRegion {
            bbox: BBox::new(120.0, 420.0, 260.0, 500.0),
            ko: "작은 칸에도 맞춰야 하는 긴 텍스트".to_string(),
            class: RegionClass::Narration,
            font_size: None,
            bold: Some(true),
        },
    ];

    let opts = RenderOptions {
        font_path,
        ..RenderOptions::default()
    };
    let out = render_page(&bg, &regions, &opts)?;

    let out_path = PathBuf::from("data/debug/render-sample.png");
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let png = encode_png(&out)?;
    fs::write(&out_path, &png)?;

    let non_white = out
        .pixels()
        .filter(|p| p.0 != [255, 255, 255])
        .count();
    println!("rendered: {}x{}", out.width(), out.height());
    println!("non_white_pixels: {non_white}");
    println!("output: {}", out_path.display());
    println!("bytes: {}", png.len());
    Ok(())
}
