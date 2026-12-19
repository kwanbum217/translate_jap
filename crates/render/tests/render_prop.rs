//! Tests for `render_page` edge cases (empty text, long text,
//! extreme/degenerate boxes).

use image::{Rgb, RgbImage};
use translate_jap_core::{BBox, RegionClass};
use translate_jap_render::{render_page, RenderOptions, RenderRegion};

fn font_path() -> std::path::PathBuf {
    let p = std::path::PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf");
    if p.exists() {
        return p;
    }
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ws = manifest.join("../../assets/fonts/NotoSansKR-Variable.ttf");
    if ws.exists() {
        return ws;
    }
    std::path::PathBuf::from("/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap/assets/fonts/NotoSansKR-Variable.ttf")
}

fn opts() -> RenderOptions {
    RenderOptions {
        font_path: font_path(),
        ..RenderOptions::default()
    }
}

fn bg() -> RgbImage {
    RgbImage::from_pixel(50, 40, Rgb([255, 255, 255]))
}

fn region(ko: &str, bbox: BBox) -> RenderRegion {
    RenderRegion {
        bbox,
        ko: ko.to_string(),
        class: RegionClass::Speech,
        font_size: None,
        bold: None,
    }
}

#[test]
fn render_page_with_empty_region_text_keeps_background() {
    let b = bg();
    let regions = vec![region("", BBox::new(5.0, 5.0, 45.0, 35.0))];
    let out = render_page(&b, &regions, &opts()).expect("render");
    // Correct: boxes outside the image and degenerate boxes are skipped,
    // so the output stays the background.
    assert_eq!(out, b);
}

#[test]
fn render_page_with_long_text_does_not_panic() {
    let b = bg();
    let regions = vec![region(&"가".repeat(400), BBox::new(5.0, 5.0, 45.0, 35.0))];
    let out = render_page(&b, &regions, &opts()).expect("render");
    // Correct: long text still renders within the page bounds (no panic).
    assert_eq!(out.dimensions(), (50, 40));
}

#[test]
fn render_page_with_extreme_bbox_keeps_background() {
    let b = bg();
    let regions = vec![
        region("안녕", BBox::new(1000.0, 1000.0, 1100.0, 1100.0)),
        region("안녕", BBox::new(10.0, 10.0, 10.0, 20.0)),
    ];
    let out = render_page(&b, &regions, &opts()).expect("render");
    // Correct: boxes outside the image and degenerate boxes are skipped,
    // so the output stays the background.
    assert_eq!(out, b);
}
