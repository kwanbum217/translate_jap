//! Visual probe for text placement: renders a few awkward regions and writes
//! the resulting PNGs so before/after can be compared by eye.
//!
//! Usage:
//!   cargo run -p translate-jap-render --example render_fit_probe -- /tmp/render_fit_after

use std::fs;
use std::path::PathBuf;

use image::{Rgb, RgbImage};
use translate_jap_core::{BBox, RegionClass};
use translate_jap_render::{encode_png, render_page, RenderOptions, RenderRegion};

fn main() -> anyhow::Result<()> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/render_fit_after"));
    fs::create_dir_all(&out_dir)?;

    let opts = RenderOptions::default();
    let scenarios: Vec<(&str, u32, u32, BBox, &str)> = vec![
        (
            "long_narrow",
            300,
            200,
            BBox::new(20.0, 20.0, 120.0, 180.0),
            "아주 좁고 긴 말풍선에 긴 문장이 들어갑니다. 줄바꿈과 자동 축소가 함께 동작해야 합니다.",
        ),
        (
            "tiny_sfx",
            200,
            120,
            BBox::new(20.0, 20.0, 32.0, 28.0),
            "쾅",
        ),
        (
            "page_edge",
            300,
            200,
            BBox::new(280.0, 40.0, 300.0, 160.0),
            "페이지 가장자리에서 잘리지 않아야 합니다",
        ),
        (
            "tight",
            220,
            120,
            BBox::new(10.0, 10.0, 210.0, 60.0),
            "이것은 아주 긴 한국어 문장이라서 기본 글자 크기로는 말풍선 안에 들어가지 않으므로 자동으로 줄어들어야 합니다. 줄바꿈도 되어야 합니다.",
        ),
    ];

    for (name, width, height, bbox, text) in scenarios {
        let background = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
        let regions = vec![RenderRegion {
            bbox,
            ko: text.to_string(),
            class: RegionClass::Speech,
            font_size: None,
            bold: None,
        }];
        let rendered = render_page(&background, &regions, &opts)?;
        let path = out_dir.join(format!("{name}.png"));
        fs::write(&path, encode_png(&rendered)?)?;
        println!("{} -> {}", name, path.display());
    }

    // Paired visual evidence: the text region is smaller than a white bubble
    // with a dark outline, so only the in-bubble margin is available to grow.
    for (name, bubble_bbox, text) in [
        (
            "bubble_60x50",
            BBox::new(100.0, 80.0, 160.0, 130.0),
            "앗, 정말 좋아요",
        ),
        (
            "bubble_80x70",
            BBox::new(100.0, 80.0, 180.0, 150.0),
            "기분이 좋아서 흐음",
        ),
    ] {
        let mut background = RgbImage::from_pixel(320, 230, Rgb([35, 35, 35]));
        let outline = BBox::new(
            bubble_bbox.x1 - 10.0,
            bubble_bbox.y1 - 10.0,
            bubble_bbox.x2 + 10.0,
            bubble_bbox.y2 + 10.0,
        );
        for y in outline.y1 as u32..outline.y2 as u32 {
            for x in outline.x1 as u32..outline.x2 as u32 {
                let border = x == outline.x1 as u32
                    || x + 1 == outline.x2 as u32
                    || y == outline.y1 as u32
                    || y + 1 == outline.y2 as u32;
                background.put_pixel(
                    x,
                    y,
                    if border {
                        Rgb([0, 0, 0])
                    } else {
                        Rgb([255, 255, 255])
                    },
                );
            }
        }
        let regions = vec![RenderRegion {
            bbox: bubble_bbox,
            ko: text.to_string(),
            class: RegionClass::Speech,
            font_size: None,
            bold: None,
        }];
        let mut before_opts = opts.clone();
        before_opts.small_expand_max_px = 0.0;
        for (suffix, render_opts) in [("before", &before_opts), ("after", &opts)] {
            let rendered = render_page(&background, &regions, render_opts)?;
            let path = out_dir.join(format!("{name}_{suffix}.png"));
            fs::write(&path, encode_png(&rendered)?)?;
            println!("{} -> {}", name, path.display());
        }
    }
    Ok(())
}
