use std::fs;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use image::{imageops::FilterType, Rgb, RgbImage};

use crate::error::{RenderError, Result};
use crate::types::{RenderOptions, RenderRegion};

/// Render translated regions onto a background image.
///
/// The returned image is a copy of `background` with each non-empty region's
/// Korean text laid out inside its bounding box.
pub fn render_page(
    background: &RgbImage,
    regions: &[RenderRegion],
    opts: &RenderOptions,
) -> Result<RgbImage> {
    let mut canvas = background.clone();

    let mut font_system = load_font_system(opts)?;
    let mut swash_cache = SwashCache::new();

    let img_w = canvas.width() as f32;
    let img_h = canvas.height() as f32;

    for region in regions {
        let text = region.ko.trim();
        if text.is_empty() {
            continue;
        }

        let bbox = region.bbox.clamp(img_w, img_h);
        if bbox.is_empty() {
            continue;
        }

        let inner_x = bbox.x1 + opts.padding;
        let inner_y = bbox.y1 + opts.padding;
        let inner_w = (bbox.width() - opts.padding * 2.0).max(1.0);
        let inner_h = (bbox.height() - opts.padding * 2.0).max(1.0);

        if let Some(bg) = opts.background_override {
            fill_rect(&mut canvas, &bbox, bg);
        }

        let weight = if region.bold.unwrap_or(false) {
            Weight::BOLD
        } else {
            Weight::NORMAL
        };
        let attrs = Attrs::new()
            .family(Family::Name(&opts.font_family))
            .weight(weight);

        let font_size = fit_font_size(
            &mut font_system,
            text,
            &attrs,
            inner_w,
            inner_h,
            region.font_size,
            opts,
        );

        draw_text(
            &mut canvas,
            &mut font_system,
            &mut swash_cache,
            text,
            &attrs,
            font_size,
            inner_x,
            inner_y,
            inner_w,
            inner_h,
            &bbox,
            opts,
        );

        // Simple bold fallback for fonts where weight change is subtle:
        // overdraw with a 1px x offset when bold is requested.
        if region.bold.unwrap_or(false) {
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut swash_cache,
                text,
                &attrs,
                font_size,
                inner_x + 1.0,
                inner_y,
                inner_w,
                inner_h,
                &bbox,
                opts,
            );
        }
    }

    Ok(canvas)
}

fn load_font_system(opts: &RenderOptions) -> Result<FontSystem> {
    let data = fs::read(&opts.font_path).map_err(|source| RenderError::Font {
        path: opts.font_path.clone(),
        source,
    })?;
    let mut font_system = FontSystem::new_with_fonts(std::iter::empty());
    font_system.db_mut().load_font_data(data);
    // Ensure the configured family name resolves predictably.
    font_system
        .db_mut()
        .set_sans_serif_family(opts.font_family.clone());
    if font_system.db().faces().next().is_none() {
        return Err(RenderError::FontFaceMissing {
            path: opts.font_path.clone(),
        });
    }
    Ok(font_system)
}

fn fit_font_size(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    inner_w: f32,
    inner_h: f32,
    explicit_font_size: Option<f32>,
    opts: &RenderOptions,
) -> f32 {
    let min_size = opts.min_font_size.max(1.0);
    let max_size = opts.max_font_size.max(min_size);

    if let Some(explicit) = explicit_font_size {
        let start = explicit.clamp(min_size, max_size);
        if text_fits(font_system, text, attrs, inner_w, inner_h, start, opts) {
            return start;
        }
        return shrink_to_fit(font_system, text, attrs, inner_w, inner_h, min_size, start, opts);
    }

    // No explicit size: pick largest size in [min, default_font_size ceiling] that fits.
    let auto_max = opts.default_font_size.clamp(min_size, max_size);
    if text_fits(font_system, text, attrs, inner_w, inner_h, min_size, opts) {
        let mut lo = min_size;
        let mut hi = auto_max;
        let mut best = min_size;
        while lo <= hi {
            let mid = ((lo + hi) / 2.0).floor();
            let mid = mid.clamp(min_size, auto_max);
            if text_fits(font_system, text, attrs, inner_w, inner_h, mid, opts) {
                best = mid;
                lo = mid + 1.0;
            } else {
                if mid <= min_size {
                    break;
                }
                hi = mid - 1.0;
            }
            if lo > auto_max {
                break;
            }
        }
        best
    } else {
        min_size
    }
}

fn shrink_to_fit(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    inner_w: f32,
    inner_h: f32,
    min_size: f32,
    start: f32,
    opts: &RenderOptions,
) -> f32 {
    let mut lo = min_size;
    let mut hi = start;
    let mut best = min_size;
    while lo <= hi {
        let mid = ((lo + hi) / 2.0).floor();
        let mid = mid.clamp(min_size, start);
        if text_fits(font_system, text, attrs, inner_w, inner_h, mid, opts) {
            best = mid;
            lo = mid + 1.0;
        } else {
            if mid <= min_size {
                break;
            }
            hi = mid - 1.0;
        }
        if lo > start {
            break;
        }
    }
    best
}

fn text_fits(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    inner_w: f32,
    inner_h: f32,
    font_size: f32,
    opts: &RenderOptions,
) -> bool {
    let (total_h, max_w) = measure_text(font_system, text, attrs, inner_w, font_size, opts);
    total_h <= inner_h + 0.5 && max_w <= inner_w + 1.0
}

fn measure_text(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    inner_w: f32,
    font_size: f32,
    opts: &RenderOptions,
) -> (f32, f32) {
    let metrics = Metrics::relative(font_size, opts.line_height_scale);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_wrap(Wrap::WordOrGlyph);
    buffer.set_size(Some(inner_w.max(1.0)), None);
    buffer.set_text(text, attrs, Shaping::Advanced, Some(cosmic_text::Align::Center));
    buffer.shape_until_scroll(font_system, false);

    let mut total_h: f32 = 0.0;
    let mut max_w: f32 = 0.0;
    for run in buffer.layout_runs() {
        total_h = total_h.max(run.line_top + run.line_height);
        max_w = max_w.max(run.line_w);
        for glyph in run.glyphs.iter() {
            max_w = max_w.max(glyph.x + glyph.w);
            // also consider x_offset-adjusted extents
            let xoff = glyph.font_size * glyph.x_offset;
            max_w = max_w.max(glyph.x + xoff + glyph.w);
        }
    }
    if total_h == 0.0 {
        // no layout runs (e.g. empty) - treat as zero
        total_h = 0.0;
    }
    (total_h, max_w)
}

fn draw_text(
    canvas: &mut RgbImage,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    attrs: &Attrs,
    font_size: f32,
    inner_x: f32,
    inner_y: f32,
    inner_w: f32,
    inner_h: f32,
    clip_bbox: &translate_jap_core::BBox,
    opts: &RenderOptions,
) {
    let metrics = Metrics::relative(font_size, opts.line_height_scale);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_wrap(Wrap::WordOrGlyph);
    buffer.set_size(Some(inner_w.max(1.0)), None);
    buffer.set_text(text, attrs, Shaping::Advanced, Some(cosmic_text::Align::Center));
    buffer.shape_until_scroll(font_system, false);

    // Compute total text height for vertical centering.
    let mut total_h: f32 = 0.0;
    // We need to scan runs; but layout_runs() is an iterator tied to buffer.
    for run in buffer.layout_runs() {
        total_h = total_h.max(run.line_top + run.line_height);
    }
    let y_offset = inner_y + ((inner_h - total_h) / 2.0).max(0.0);
    let x_offset = inner_x;

    let text_color = Color::rgb(opts.color[0], opts.color[1], opts.color[2]);

    for run in buffer.layout_runs() {
        for glyph in run.glyphs.iter() {
            let physical = glyph.physical((x_offset, y_offset + run.line_y), 1.0);
            let color = glyph.color_opt.unwrap_or(text_color);
            if let Some(image) = swash_cache.get_image(font_system, physical.cache_key) {
                let gx = physical.x + image.placement.left;
                let gy = physical.y - image.placement.top;
                draw_swash_image(canvas, gx, gy, image, color, clip_bbox);
            }
        }
    }
}

fn draw_swash_image(
    canvas: &mut RgbImage,
    gx: i32,
    gy: i32,
    image: &cosmic_text::SwashImage,
    color: Color,
    clip: &translate_jap_core::BBox,
) {
    let w = image.placement.width as i32;
    let h = image.placement.height as i32;
    let canvas_w = canvas.width() as i32;
    let canvas_h = canvas.height() as i32;
    let clip_x1 = clip.x1.floor() as i32;
    let clip_y1 = clip.y1.floor() as i32;
    let clip_x2 = clip.x2.ceil() as i32;
    let clip_y2 = clip.y2.ceil() as i32;

    match image.content {
        cosmic_text::SwashContent::Mask => {
            let mut i: usize = 0;
            for row in 0..h {
                for col in 0..w {
                    let alpha = image.data.get(i).copied().unwrap_or(0);
                    i += 1;
                    if alpha == 0 {
                        continue;
                    }
                    let px = gx + col;
                    let py = gy + row;
                    if px < 0 || py < 0 || px >= canvas_w || py >= canvas_h {
                        continue;
                    }
                    if px < clip_x1 || py < clip_y1 || px >= clip_x2 || py >= clip_y2 {
                        continue;
                    }
                    blend_pixel(canvas, px as u32, py as u32, color.r(), color.g(), color.b(), alpha);
                }
            }
        }
        cosmic_text::SwashContent::Color => {
            let mut i: usize = 0;
            for row in 0..h {
                for col in 0..w {
                    let r = image.data.get(i).copied().unwrap_or(0);
                    let g = image.data.get(i + 1).copied().unwrap_or(0);
                    let b = image.data.get(i + 2).copied().unwrap_or(0);
                    let a = image.data.get(i + 3).copied().unwrap_or(0);
                    i += 4;
                    if a == 0 {
                        continue;
                    }
                    let px = gx + col;
                    let py = gy + row;
                    if px < 0 || py < 0 || px >= canvas_w || py >= canvas_h {
                        continue;
                    }
                    if px < clip_x1 || py < clip_y1 || px >= clip_x2 || py >= clip_y2 {
                        continue;
                    }
                    blend_pixel(canvas, px as u32, py as u32, r, g, b, a);
                }
            }
        }
        cosmic_text::SwashContent::SubpixelMask => {
            // Fallback: treat as alpha using average; rare for our use case.
            let mut i: usize = 0;
            for row in 0..h {
                for col in 0..w {
                    let r = image.data.get(i).copied().unwrap_or(0);
                    let g = image.data.get(i + 1).copied().unwrap_or(0);
                    let b = image.data.get(i + 2).copied().unwrap_or(0);
                    let a = image.data.get(i + 3).copied().unwrap_or(0);
                    i += 4;
                    if a == 0 {
                        continue;
                    }
                    let px = gx + col;
                    let py = gy + row;
                    if px < 0 || py < 0 || px >= canvas_w || py >= canvas_h {
                        continue;
                    }
                    if px < clip_x1 || py < clip_y1 || px >= clip_x2 || py >= clip_y2 {
                        continue;
                    }
                    // use alpha channel as coverage
                    let cov = ((r as u16 + g as u16 + b as u16) / 3) as u8;
                    let alpha = ((cov as u16 * a as u16) / 255) as u8;
                    blend_pixel(canvas, px as u32, py as u32, color.r(), color.g(), color.b(), alpha);
                }
            }
        }
    }
}

fn blend_pixel(canvas: &mut RgbImage, x: u32, y: u32, r: u8, g: u8, b: u8, alpha: u8) {
    if alpha == 0 {
        return;
    }
    let pixel = canvas.get_pixel_mut(x, y);
    if alpha == 255 {
        pixel[0] = r;
        pixel[1] = g;
        pixel[2] = b;
        return;
    }
    let a = alpha as u16;
    let inv = 255u16 - a;
    pixel[0] = ((r as u16 * a + pixel[0] as u16 * inv) / 255) as u8;
    pixel[1] = ((g as u16 * a + pixel[1] as u16 * inv) / 255) as u8;
    pixel[2] = ((b as u16 * a + pixel[2] as u16 * inv) / 255) as u8;
}

fn fill_rect(canvas: &mut RgbImage, bbox: &translate_jap_core::BBox, color: [u8; 3]) {
    let x1 = bbox.x1.floor().max(0.0) as u32;
    let y1 = bbox.y1.floor().max(0.0) as u32;
    let x2 = (bbox.x2.ceil() as u32).min(canvas.width());
    let y2 = (bbox.y2.ceil() as u32).min(canvas.height());
    for y in y1..y2 {
        for x in x1..x2 {
            canvas.put_pixel(x, y, Rgb(color));
        }
    }
}

/// Resize an image so its longest edge is at most `max_edge` pixels.
///
/// Aspect ratio is preserved. Images smaller than `max_edge` are returned unchanged.
pub fn thumbnail(image: &RgbImage, max_edge: u32) -> RgbImage {
    let (w, h) = image.dimensions();
    let long = w.max(h);
    if long <= max_edge || max_edge == 0 {
        return image.clone();
    }
    let scale = max_edge as f32 / long as f32;
    let new_w = ((w as f32 * scale).round() as u32).max(1);
    let new_h = ((h as f32 * scale).round() as u32).max(1);
    image::imageops::resize(image, new_w, new_h, FilterType::Lanczos3)
}

/// Encode an image as lossless WebP bytes.
pub fn encode_webp(image: &RgbImage) -> Result<Vec<u8>> {
    use std::io::Cursor;
    let mut buf = Cursor::new(Vec::new());
    let encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut buf);
    encoder.encode(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(buf.into_inner())
}

/// Encode an image as PNG bytes.
pub fn encode_png(image: &RgbImage) -> Result<Vec<u8>> {
    use image::ImageEncoder;
    use std::io::Cursor;
    let mut buf = Cursor::new(Vec::new());
    let encoder = image::codecs::png::PngEncoder::new(&mut buf);
    encoder.write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(buf.into_inner())
}
