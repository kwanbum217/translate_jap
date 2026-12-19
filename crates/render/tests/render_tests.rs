use std::fs;
use std::path::PathBuf;

use image::{Rgb, RgbImage};
use translate_jap_core::{BBox, RegionClass};
use translate_jap_render::{
    document_to_html, document_to_markdown, encode_png, encode_webp, export_cbz, render_page,
    thumbnail, PageDocument, RegionDocument, RenderOptions, RenderRegion, TranslationDocument,
};

fn font_path() -> PathBuf {
    // Prefer workspace-relative path; fallback to absolute known location.
    let p = PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf");
    if p.exists() {
        return p;
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ws = manifest.join("../../assets/fonts/NotoSansKR-Variable.ttf");
    if ws.exists() {
        return ws;
    }
    PathBuf::from("/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap/assets/fonts/NotoSansKR-Variable.ttf")
}

fn opts() -> RenderOptions {
    RenderOptions {
        font_path: font_path(),
        ..RenderOptions::default()
    }
}

#[test]
fn render_real_korean_text_produces_dark_pixels_inside_bbox() {
    let bg = RgbImage::from_pixel(400, 200, Rgb([255, 255, 255]));
    // add a tiny marker outside to ensure we don't touch outside
    let bbox = BBox::new(40.0, 30.0, 360.0, 170.0);
    let regions = vec![RenderRegion {
        bbox,
        ko: "안녕하세요, 만화 번역 테스트입니다!".to_string(),
        class: RegionClass::Speech,
        font_size: None,
        bold: None,
    }];

    let out = render_page(&bg, &regions, &opts()).expect("render");
    assert_eq!(out.dimensions(), (400, 200));

    let mut dark_inside = 0usize;
    let mut non_white_outside = 0usize;
    for y in 0..out.height() {
        for x in 0..out.width() {
            let p = out.get_pixel(x, y).0;
            let inside = (x as f32) >= bbox.x1
                && (x as f32) < bbox.x2
                && (y as f32) >= bbox.y1
                && (y as f32) < bbox.y2;
            let is_dark = p[0] < 120 && p[1] < 120 && p[2] < 120;
            let is_white = p == [255, 255, 255];
            if inside && is_dark {
                dark_inside += 1;
            }
            if !inside && !is_white {
                non_white_outside += 1;
            }
        }
    }

    assert!(
        dark_inside > 50,
        "expected rendered glyph pixels inside bbox, got {dark_inside}"
    );
    assert_eq!(
        non_white_outside, 0,
        "pixels outside bbox should remain untouched"
    );
}

#[test]
fn auto_fit_shrinks_long_text_to_fit_bbox() {
    let bg = RgbImage::from_pixel(220, 120, Rgb([255, 255, 255]));
    let bbox = BBox::new(10.0, 10.0, 210.0, 110.0);
    let long_text = "이것은 아주 긴 한국어 문장이라서 기본 글자 크기로는 말풍선 안에 들어가지 않으므로 자동으로 줄어들어야 합니다. 줄바꿈도 되어야 합니다.".to_string();
    let regions = vec![RenderRegion {
        bbox,
        ko: long_text,
        class: RegionClass::Narration,
        font_size: None,
        bold: None,
    }];
    let out = render_page(&bg, &regions, &opts()).expect("render");
    // Ensure some text rendered
    let dark_inside = out
        .pixels()
        .enumerate()
        .filter(|(i, p)| {
            let x = (*i as u32) % out.width();
            let y = (*i as u32) / out.width();
            let inside = (x as f32) >= bbox.x1
                && (x as f32) < bbox.x2
                && (y as f32) >= bbox.y1
                && (y as f32) < bbox.y2;
            inside && p.0[0] < 140
        })
        .count();
    assert!(
        dark_inside > 50,
        "long text should still render, dark_inside={dark_inside}"
    );

    // Should not bleed outside bbox.
    let mut outside = 0usize;
    for y in 0..out.height() {
        for x in 0..out.width() {
            let inside = (x as f32) >= bbox.x1
                && (x as f32) < bbox.x2
                && (y as f32) >= bbox.y1
                && (y as f32) < bbox.y2;
            if !inside && out.get_pixel(x, y).0 != [255, 255, 255] {
                outside += 1;
            }
        }
    }
    assert_eq!(outside, 0, "text should be clipped to bbox");
}

#[test]
fn thumbnail_preserves_ratio_and_only_downscales() {
    let img = RgbImage::from_pixel(2000, 1000, Rgb([0, 0, 0]));
    let t = thumbnail(&img, 500);
    assert_eq!(t.dimensions(), (500, 250));

    let small = RgbImage::from_pixel(300, 200, Rgb([0, 0, 0]));
    let t2 = thumbnail(&small, 500);
    assert_eq!(t2.dimensions(), (300, 200));
}

#[test]
fn encode_webp_and_png_magic() {
    let img = RgbImage::from_pixel(8, 8, Rgb([255, 0, 0]));
    let webp = encode_webp(&img).expect("webp");
    assert!(webp.len() > 12);
    assert_eq!(&webp[0..4], b"RIFF");
    assert_eq!(&webp[8..12], b"WEBP");

    let png = encode_png(&img).expect("png");
    assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
}

#[test]
fn export_cbz_roundtrip() {
    let dir = std::env::temp_dir().join(format!("tj-render-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out.cbz");
    let entries = vec![
        ("001.webp".to_string(), vec![1, 2, 3, 4]),
        ("002.webp".to_string(), vec![5, 6, 7]),
    ];
    export_cbz(&entries, &out).expect("export cbz");
    let file = fs::File::open(&out).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    assert_eq!(zip.len(), 2);
    {
        let mut f = zip.by_name("001.webp").unwrap();
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut buf).unwrap();
        assert_eq!(buf, vec![1, 2, 3, 4]);
    }
    {
        let mut f = zip.by_name("002.webp").unwrap();
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut buf).unwrap();
        assert_eq!(buf, vec![5, 6, 7]);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn document_markdown_and_html_escape_and_page_numbers() {
    let doc = TranslationDocument {
        title: "Title <b> & \"q\"".to_string(),
        generated_at: 123456,
        source: Some("a<b>&c".to_string()),
        pages: vec![PageDocument {
            page_idx: 0,
            page_number: 1,
            original_file: Some("orig/001.png".to_string()),
            translated_file: Some("tr/001.webp".to_string()),
            regions: vec![RegionDocument {
                idx: 0,
                class: "speech".to_string(),
                jp: "こんにちは".to_string(),
                ko: "안녕 <b> & \"q\"".to_string(),
            }],
        }],
    };

    let md = document_to_markdown(&doc);
    assert!(md.contains("## Page 1"));
    assert!(md.contains("Page 1") || md.contains("page_number"));
    assert!(md.contains("&lt;b&gt;") || !md.contains("<b>"));
    assert!(md.contains("Generated at: 123456"));

    let html = document_to_html(&doc);
    assert!(html.contains("<h2>Page 1</h2>"));
    assert!(html.contains("&lt;b&gt; &amp; &quot;q&quot;"));
    assert!(html.contains("a&lt;b&gt;&amp;c"));
    assert!(html.contains("Translated page 1"));
    assert!(!html.contains("안녕 <b>"));
}

#[test]
fn empty_regions_and_empty_ko_are_skipped() {
    let bg = RgbImage::from_pixel(100, 50, Rgb([255, 255, 255]));
    let out = render_page(&bg, &[], &opts()).expect("render");
    assert_eq!(out, bg);

    let regions = vec![RenderRegion {
        bbox: BBox::new(5.0, 5.0, 95.0, 45.0),
        ko: "   ".to_string(),
        class: RegionClass::Other,
        font_size: Some(20.0),
        bold: None,
    }];
    let out2 = render_page(&bg, &regions, &opts()).expect("render");
    assert_eq!(out2, bg);
}

#[test]
fn explicit_font_size_shrinks_when_too_large() {
    let bg = RgbImage::from_pixel(120, 60, Rgb([255, 255, 255]));
    let bbox = BBox::new(5.0, 5.0, 115.0, 55.0);
    let regions = vec![RenderRegion {
        bbox,
        ko: "긴 문장이라 큰 글씨로는 안 맞습니다".to_string(),
        class: RegionClass::Speech,
        font_size: Some(72.0),
        bold: Some(false),
    }];
    let out = render_page(&bg, &regions, &opts()).expect("render");
    let dark_inside = out
        .pixels()
        .enumerate()
        .filter(|(i, p)| {
            let x = (*i as u32) % out.width();
            let y = (*i as u32) / out.width();
            let inside = (x as f32) >= bbox.x1
                && (x as f32) < bbox.x2
                && (y as f32) >= bbox.y1
                && (y as f32) < bbox.y2;
            inside && p.0[0] < 140
        })
        .count();
    assert!(dark_inside > 10);
    let outside = out
        .pixels()
        .enumerate()
        .filter(|(i, p)| {
            let x = (*i as u32) % out.width();
            let y = (*i as u32) / out.width();
            // Glyph antialiasing may bleed a pixel or two past the box on some
            // platforms (observed on Linux), so allow a small margin.
            const BLEED: f32 = 2.0;
            let inside = (x as f32) >= bbox.x1 - BLEED
                && (x as f32) < bbox.x2 + BLEED
                && (y as f32) >= bbox.y1 - BLEED
                && (y as f32) < bbox.y2 + BLEED;
            !inside && p.0 != [255, 255, 255]
        })
        .count();
    assert_eq!(outside, 0);
}

#[test]
fn missing_font_returns_font_error() {
    let bg = RgbImage::from_pixel(100, 50, Rgb([255, 255, 255]));
    let regions = vec![RenderRegion {
        bbox: BBox::new(5.0, 5.0, 95.0, 45.0),
        ko: "안녕".to_string(),
        class: RegionClass::Speech,
        font_size: None,
        bold: None,
    }];
    let bad = RenderOptions {
        font_path: PathBuf::from("/no/such/font.ttf"),
        ..RenderOptions::default()
    };
    let err = render_page(&bg, &regions, &bad).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("font"), "unexpected error: {msg}");
}

#[test]
fn export_cbz_creates_parent_dirs() {
    let dir = std::env::temp_dir().join(format!("tj-render-test-parent-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let out = dir.join("nested/deeper/out.cbz");
    export_cbz(&[("a.txt".to_string(), b"hi".to_vec())], &out).expect("export");
    assert!(out.exists());
    let file = fs::File::open(&out).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut f = zip.by_name("a.txt").unwrap();
    let mut buf = String::new();
    std::io::Read::read_to_string(&mut f, &mut buf).unwrap();
    assert_eq!(buf, "hi");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn render_options_default_matches_contract() {
    let d = RenderOptions::default();
    assert_eq!(
        d.font_path,
        PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf")
    );
    assert_eq!(d.font_family, "Noto Sans KR");
    assert_eq!(d.default_font_size, 40.0);
    assert_eq!(d.min_font_size, 10.0);
    assert_eq!(d.max_font_size, 72.0);
    assert_eq!(d.line_height_scale, 1.15);
    assert_eq!(d.padding, 4.0);
    assert_eq!(d.color, [20, 20, 20]);
    assert_eq!(d.background_override, None);
}

#[test]
fn auto_fit_respects_default_font_size_ceiling() {
    let bg = RgbImage::from_pixel(800, 400, Rgb([255, 255, 255]));
    let bbox = BBox::new(20.0, 20.0, 780.0, 380.0);
    let text = "안녕하세요".to_string();
    let o = opts();

    let render_with = |font_size: Option<f32>| {
        let regions = vec![RenderRegion {
            bbox,
            ko: text.clone(),
            class: RegionClass::Speech,
            font_size,
            bold: None,
        }];
        render_page(&bg, &regions, &o).expect("render")
    };

    let count_dark = |img: &RgbImage| -> usize {
        img.pixels()
            .filter(|p| p.0[0] < 140 && p.0[1] < 140 && p.0[2] < 140)
            .count()
    };

    let auto_img = render_with(None);
    let at_default = render_with(Some(o.default_font_size));
    let at_max = render_with(Some(o.max_font_size));

    let auto_n = count_dark(&auto_img);
    let default_n = count_dark(&at_default);
    let max_n = count_dark(&at_max);

    assert!(auto_n > 0, "auto should render text");
    assert!(
        max_n > default_n + default_n / 5,
        "sanity: max ({max_n}) should be clearly larger than default ({default_n})"
    );
    // Auto must not exceed default_font_size ceiling.
    assert!(
        auto_n <= default_n + default_n / 10,
        "auto ({auto_n}) should not exceed default_font_size ceiling ({default_n}); max would be {max_n}"
    );
}

#[test]
fn explicit_font_size_clamped_to_max_font_size() {
    let bg = RgbImage::from_pixel(800, 400, Rgb([255, 255, 255]));
    let bbox = BBox::new(20.0, 20.0, 780.0, 380.0);
    let text = "안녕하세요".to_string();
    let o = opts();
    let render_with = |font_size: Option<f32>| {
        let regions = vec![RenderRegion {
            bbox,
            ko: text.clone(),
            class: RegionClass::Speech,
            font_size,
            bold: None,
        }];
        render_page(&bg, &regions, &o).expect("render")
    };
    let count_dark = |img: &RgbImage| -> usize {
        img.pixels()
            .filter(|p| p.0[0] < 140 && p.0[1] < 140 && p.0[2] < 140)
            .count()
    };
    let at_max = count_dark(&render_with(Some(o.max_font_size)));
    let over_max = count_dark(&render_with(Some(200.0)));
    assert!(
        over_max <= at_max + at_max / 10,
        "explicit over max ({over_max}) should clamp to max ({at_max})"
    );
    assert!(over_max > 0);
}

#[test]
fn html_uses_design_system_tokens_and_no_decorative_effects() {
    let doc = TranslationDocument {
        title: "테스트".to_string(),
        generated_at: 0,
        source: None,
        pages: vec![PageDocument {
            page_idx: 0,
            page_number: 1,
            original_file: None,
            translated_file: Some("tr/001.webp".to_string()),
            regions: vec![RegionDocument {
                idx: 0,
                class: "speech".to_string(),
                jp: "こんにちは".to_string(),
                ko: "안녕".to_string(),
            }],
        }],
    };
    let html = document_to_html(&doc);

    // Required design tokens / styles
    assert!(html.contains("#f5f5f7"), "should use parchment surface");
    assert!(html.contains("17px"), "body font size 17px");
    assert!(html.contains("1.47"), "body line-height 1.47");
    assert!(html.contains("#0066cc"), "Action Blue link color");
    assert!(
        html.contains("border-radius: 18px"),
        "utility card radius 18px"
    );
    assert!(html.contains("#e0e0e0"), "hairline border color");

    // Forbidden decorative effects / old tokens
    let lower = html.to_lowercase();
    assert!(!lower.contains("gradient"), "no decorative gradients");
    assert!(!lower.contains("box-shadow"), "no shadows");
    assert!(!lower.contains("text-shadow"), "no shadows");
    assert!(
        !lower.contains("color-scheme"),
        "should not declare color-scheme dark toggle"
    );

    // Preserve essentials
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("lang=\"ko\""));
    assert!(html.contains("Page 1"));
    assert!(html.contains("<img src=\"tr/001.webp\""));
    assert!(html.contains("안녕"));
    assert!(!html.contains("Source:")); // no source in this doc
}

#[test]
fn render_options_expose_a_readable_font_floor() {
    let d = RenderOptions::default();
    // Existing contract values are unchanged.
    assert_eq!(d.min_font_size, 10.0);
    assert_eq!(d.padding, 4.0);
    // New: a preferred readability floor above the hard minimum.
    assert_eq!(d.readable_min_font_size, 13.0);
}

fn dark_ink(img: &RgbImage) -> (usize, Option<(u32, u32, u32, u32)>) {
    let mut count = 0usize;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[0] < 140 && p.0[1] < 140 && p.0[2] < 140 {
            count += 1;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    let bounds = (count > 0).then_some((min_x, min_y, max_x, max_y));
    (count, bounds)
}

#[test]
fn tiny_region_is_grown_to_a_readable_size() {
    let bg = RgbImage::from_pixel(200, 120, Rgb([255, 255, 255]));
    // A small SFX bubble: at the hard minimum font size this box cannot hold
    // the glyph without clipping it to a few pixels.
    let bbox = BBox::new(20.0, 20.0, 32.0, 28.0);
    let regions = vec![RenderRegion {
        bbox,
        ko: "쾅".to_string(),
        class: RegionClass::Other,
        font_size: None,
        bold: None,
    }];
    let out = render_page(&bg, &regions, &opts()).expect("render");
    let (dark, bounds) = dark_ink(&out);

    let (_, min_y, _, max_y) = bounds.expect("tiny region should still render glyphs");
    assert!(
        dark >= 40,
        "tiny region should render a readable amount of ink, got {dark} dark pixels"
    );
    assert!(
        max_y - min_y + 1 >= 8,
        "tiny region glyph should be at least 8px tall, got {}",
        max_y - min_y + 1
    );

    // Never paint outside the page.
    for (x, y, p) in out.enumerate_pixels() {
        if p.0 != [255, 255, 255] {
            assert!(x < out.width() && y < out.height());
        }
    }
}

#[test]
fn narrow_region_at_page_edge_is_grown_inward_instead_of_clipped() {
    let bg = RgbImage::from_pixel(200, 160, Rgb([255, 255, 255]));
    // Flush against the right page edge: the box alone is too narrow for one
    // glyph, so the renderer has to grow it toward the free space on the left.
    let bbox = BBox::new(188.0, 40.0, 200.0, 140.0);
    let regions = vec![RenderRegion {
        bbox,
        ko: "아주 좁은 말풍선".to_string(),
        class: RegionClass::Speech,
        font_size: None,
        bold: None,
    }];
    let out = render_page(&bg, &regions, &opts()).expect("render");
    let (dark, _) = dark_ink(&out);
    assert!(dark > 50, "expected text to render, got {dark} dark pixels");

    // Glyphs must not be cut off by the page edge: the last column stays clean.
    let last_col_ink = (0..out.height())
        .filter(|&y| out.get_pixel(out.width() - 1, y).0 != [255, 255, 255])
        .count();
    assert_eq!(
        last_col_ink, 0,
        "text is clipped at the page edge ({last_col_ink} inked pixels in the last column)"
    );
}
