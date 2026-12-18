use std::fs;

use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use image::{imageops::FilterType, Rgb, RgbImage};
use translate_jap_core::BBox;

use crate::error::{RenderError, Result};
use crate::layout::{self, ExpandCaps};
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

    // Page-clamped boxes, used both for placement and as the neighbour set
    // that limits how far a small region may grow.
    let clamped: Vec<Option<BBox>> = regions
        .iter()
        .map(|region| layout::clamp_to_page(&region.bbox, img_w, img_h))
        .collect();

    for (index, region) in regions.iter().enumerate() {
        let text = region.ko.trim();
        if text.is_empty() {
            continue;
        }
        let Some(bbox) = clamped[index] else {
            continue;
        };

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

        let others: Vec<BBox> = clamped
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .filter_map(|(_, other)| *other)
            .collect();

        // Text is laid out inside `inner`; `placement` is the hard drawing
        // boundary (page-clamped, includes the padding as slack for glyph
        // overhang).
        let (placement, inner) = place_text(
            &mut font_system,
            text,
            &attrs,
            &bbox,
            &others,
            img_w,
            img_h,
            region.font_size,
            opts,
        );

        let font_size = choose_text_size(
            &mut font_system,
            text,
            &attrs,
            &inner,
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
            &inner,
            &placement,
            opts,
        );

        // Simple bold fallback for fonts where weight change is subtle:
        // overdraw with a 1px x offset when bold is requested.
        if region.bold.unwrap_or(false) {
            let shifted = BBox::new(inner.x1 + 1.0, inner.y1, inner.x2 + 1.0, inner.y2);
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut swash_cache,
                text,
                &attrs,
                font_size,
                &shifted,
                &placement,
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

/// Lay out `text` into a shaped buffer for a given width and font size.
///
/// Measuring and drawing both go through this function so the two can never
/// disagree about wrapping or alignment.
fn layout_buffer(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    width: f32,
    font_size: f32,
    opts: &RenderOptions,
) -> Buffer {
    let metrics = Metrics::relative(font_size, opts.line_height_scale);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_wrap(Wrap::WordOrGlyph);
    buffer.set_size(Some(width.max(1.0)), None);
    buffer.set_text(text, attrs, Shaping::Advanced, Some(Align::Center));
    buffer.shape_until_scroll(font_system, false);
    buffer
}

/// Vertical font metrics (ascent above and descent below the baseline) in
/// pixels for `font_size`.
fn font_extents(font_system: &mut FontSystem, weight: Weight, font_size: f32) -> (f32, f32) {
    let fallback = (font_size, font_size * 0.25);
    let Some(face_id) = font_system.db().faces().next().map(|face| face.id) else {
        return fallback;
    };
    let Some(font) = font_system.get_font(face_id, weight) else {
        return fallback;
    };
    let metrics = font.as_swash().metrics(&[]);
    let units_per_em = metrics.units_per_em as f32;
    if units_per_em <= 0.0 {
        return fallback;
    }
    let scale = font_size / units_per_em;
    let ascent = (metrics.ascent * scale).max(0.0);
    // Swash reports the descent as a positive distance below the baseline.
    let descent = (metrics.descent * scale).max(0.0);
    (ascent, descent)
}

/// Ink extent of a shaped buffer relative to its layout origin.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TextExtent {
    /// Rightmost advance/offset edge.
    width: f32,
    /// Top of the glyph ink (may be negative: ascent exceeds the line box).
    top: f32,
    /// Bottom of the glyph ink.
    bottom: f32,
}

impl TextExtent {
    fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }
}

fn measure_buffer(buffer: &Buffer, ascent: f32, descent: f32) -> TextExtent {
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    let mut width: f32 = 0.0;
    for run in buffer.layout_runs() {
        // Ink of a line is anchored at its baseline, not at its line box: the
        // line box may be shorter than ascent + descent.
        top = top.min(run.line_y - ascent);
        bottom = bottom.max(run.line_y + descent);
        width = width.max(run.line_w);
        for glyph in run.glyphs.iter() {
            let x_offset = glyph.font_size * glyph.x_offset;
            width = width.max(glyph.x + x_offset + glyph.w);
        }
    }
    if !top.is_finite() || !bottom.is_finite() {
        return TextExtent {
            width: 0.0,
            top: 0.0,
            bottom: 0.0,
        };
    }
    TextExtent { width, top, bottom }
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
    let buffer = layout_buffer(font_system, text, attrs, inner_w, font_size, opts);
    let (ascent, descent) = font_extents(font_system, attrs.weight, font_size);
    let extent = measure_buffer(&buffer, ascent, descent);
    // Half a pixel of tolerance covers sub-pixel advance rounding.
    extent.height() <= inner_h + 0.5 && extent.width <= inner_w + 0.5
}

/// Decide where text may be drawn for one region.
///
/// Returns `(placement, inner)`: `placement` is the page-clamped box that also
/// bounds drawing (grown when a readable size does not fit), `inner` is the
/// padded area used for layout.
fn place_text(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    bbox: &BBox,
    others: &[BBox],
    page_w: f32,
    page_h: f32,
    explicit_font_size: Option<f32>,
    opts: &RenderOptions,
) -> (BBox, BBox) {
    let padding = opts.padding.max(0.0);
    let min_size = opts.min_font_size.max(1.0);
    let max_size = opts.max_font_size.max(min_size);
    let start = explicit_font_size
        .unwrap_or(opts.default_font_size)
        .clamp(min_size, max_size);
    // The readability floor never exceeds the requested size.
    let readable = opts.readable_min_font_size.max(min_size).min(start);

    let base_inner = layout::inner_area(bbox, padding, page_w, page_h);
    let needs_room = !text_fits(
        font_system,
        text,
        attrs,
        base_inner.width(),
        base_inner.height(),
        readable,
        opts,
    );
    let placement = if needs_room {
        layout::expand_bbox(bbox, others, page_w, page_h, ExpandCaps::default())
    } else {
        *bbox
    };
    let inner = layout::inner_area(&placement, padding, page_w, page_h);
    (placement, inner)
}

fn choose_text_size(
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs,
    inner: &BBox,
    explicit_font_size: Option<f32>,
    opts: &RenderOptions,
) -> f32 {
    let min_size = opts.min_font_size.max(1.0);
    let max_size = opts.max_font_size.max(min_size);
    let start = explicit_font_size
        .unwrap_or(opts.default_font_size)
        .clamp(min_size, max_size);
    layout::choose_font_size(start, min_size, opts.readable_min_font_size, |size| {
        text_fits(
            font_system,
            text,
            attrs,
            inner.width(),
            inner.height(),
            size,
            opts,
        )
    })
}

fn draw_text(
    canvas: &mut RgbImage,
    font_system: &mut FontSystem,
    swash_cache: &mut SwashCache,
    text: &str,
    attrs: &Attrs,
    font_size: f32,
    inner: &BBox,
    clip: &BBox,
    opts: &RenderOptions,
) {
    let buffer = layout_buffer(font_system, text, attrs, inner.width(), font_size, opts);
    let (ascent, descent) = font_extents(font_system, attrs.weight, font_size);
    let extent = measure_buffer(&buffer, ascent, descent);

    // Center the measured ink box inside `inner`. When the text is taller than
    // the area it overflows symmetrically into the padding instead of being
    // pinned to the top and cut off at the bottom.
    let y_offset = inner.y1 + (inner.height() - extent.height()) / 2.0 - extent.top;
    let x_offset = inner.x1;

    let text_color = Color::rgb(opts.color[0], opts.color[1], opts.color[2]);

    for run in buffer.layout_runs() {
        for glyph in run.glyphs.iter() {
            let physical = glyph.physical((x_offset, y_offset + run.line_y), 1.0);
            let color = glyph.color_opt.unwrap_or(text_color);
            if let Some(image) = swash_cache.get_image(font_system, physical.cache_key) {
                let gx = physical.x + image.placement.left;
                let gy = physical.y - image.placement.top;
                draw_swash_image(canvas, gx, gy, image, color, clip);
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
                    blend_pixel(
                        canvas,
                        px as u32,
                        py as u32,
                        color.r(),
                        color.g(),
                        color.b(),
                        alpha,
                    );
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
                    blend_pixel(
                        canvas,
                        px as u32,
                        py as u32,
                        color.r(),
                        color.g(),
                        color.b(),
                        alpha,
                    );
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn test_font_path() -> Option<std::path::PathBuf> {
        let candidates = [
            std::path::PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf"),
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/fonts/NotoSansKR-Variable.ttf"),
        ];
        candidates.into_iter().find(|p| p.exists())
    }

    fn test_opts() -> Option<RenderOptions> {
        Some(RenderOptions {
            font_path: test_font_path()?,
            ..RenderOptions::default()
        })
    }

    /// Bounding box (inclusive pixel bounds) of all non-background pixels.
    fn ink_bounds(canvas: &RgbImage) -> Option<(i32, i32, i32, i32)> {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for (x, y, pixel) in canvas.enumerate_pixels() {
            if pixel.0 != [255, 255, 255] {
                min_x = min_x.min(x as i32);
                min_y = min_y.min(y as i32);
                max_x = max_x.max(x as i32);
                max_y = max_y.max(y as i32);
            }
        }
        if max_x < min_x {
            None
        } else {
            Some((min_x, min_y, max_x, max_y))
        }
    }

    fn draw_unclipped(
        canvas: &mut RgbImage,
        font_system: &mut FontSystem,
        buffer: &Buffer,
        y_offset: f32,
    ) {
        let mut cache = SwashCache::new();
        let clip =
            translate_jap_core::BBox::new(0.0, 0.0, canvas.width() as f32, canvas.height() as f32);
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let physical = glyph.physical((0.0, y_offset + run.line_y), 1.0);
                if let Some(image) = cache.get_image(font_system, physical.cache_key) {
                    let gx = physical.x + image.placement.left;
                    let gy = physical.y - image.placement.top;
                    draw_swash_image(canvas, gx, gy, image, Color::rgb(0, 0, 0), &clip);
                }
            }
        }
    }

    #[test]
    fn measured_ink_covers_every_drawn_pixel() {
        let Some(opts) = test_opts() else {
            println!("skipping: test font not found");
            return;
        };
        let mut font_system = load_font_system(&opts).expect("font system");
        let attrs = Attrs::new().family(Family::Name(&opts.font_family));
        let text = "가나다라 마바사아 자차카타 파하";

        for size in [10.0_f32, 13.0, 24.0, 40.0] {
            for width in [24.0_f32, 60.0, 160.0] {
                let buffer = layout_buffer(&mut font_system, text, &attrs, width, size, &opts);
                let (ascent, descent) = font_extents(&mut font_system, attrs.weight, size);
                let extent = measure_buffer(&buffer, ascent, descent);

                let mut canvas = RgbImage::from_pixel(400, 400, Rgb([255, 255, 255]));
                // Align the measured ink top with y = 0.
                draw_unclipped(&mut canvas, &mut font_system, &buffer, -extent.top);
                let Some((min_x, min_y, max_x, max_y)) = ink_bounds(&canvas) else {
                    panic!("no ink drawn for size={size} width={width}");
                };

                assert!(
                    min_x >= -1 && min_y >= -1,
                    "ink starts before measured box: {:?} for size={size} width={width}",
                    (min_x, min_y)
                );
                assert!(
                    max_x as f32 <= extent.width + 1.0,
                    "ink width {} exceeds measured width {} for size={size} width={width}",
                    max_x,
                    extent.width
                );
                assert!(
                    max_y as f32 <= extent.height() + 1.0,
                    "ink height {} exceeds measured height {} for size={size} width={width}",
                    max_y,
                    extent.height()
                );
            }
        }
    }

    #[test]
    fn text_that_fits_is_drawn_inside_the_inner_area() {
        let Some(opts) = test_opts() else {
            println!("skipping: test font not found");
            return;
        };
        let mut font_system = load_font_system(&opts).expect("font system");
        let attrs = Attrs::new().family(Family::Name(&opts.font_family));
        let text = "가나다라마바사";
        // Deliberately tight: the line box fits but the glyph descent may not.
        let inner = translate_jap_core::BBox::new(10.0, 10.0, 110.0, 24.0);
        let page_clip = translate_jap_core::BBox::new(0.0, 0.0, 400.0, 400.0);

        let mut checked = 0usize;
        for size in 10..=24 {
            let size = size as f32;
            if !text_fits(
                &mut font_system,
                text,
                &attrs,
                inner.width(),
                inner.height(),
                size,
                &opts,
            ) {
                continue;
            }
            checked += 1;
            let mut canvas = RgbImage::from_pixel(400, 400, Rgb([255, 255, 255]));
            let mut cache = SwashCache::new();
            draw_text(
                &mut canvas,
                &mut font_system,
                &mut cache,
                text,
                &attrs,
                size,
                &inner,
                &page_clip,
                &opts,
            );
            let Some((min_x, min_y, max_x, max_y)) = ink_bounds(&canvas) else {
                panic!("no ink for size={size}");
            };
            assert!(
                min_x as f32 >= inner.x1 - 1.0
                    && min_y as f32 >= inner.y1 - 1.0
                    && max_x as f32 <= inner.x2 + 1.0
                    && max_y as f32 <= inner.y2 + 1.0,
                "text declared fitting but ink {:?} escaped inner area {:?} at size {size}",
                (min_x, min_y, max_x, max_y),
                inner
            );
        }
        assert!(checked > 0, "no font size was considered fitting");
    }
}
