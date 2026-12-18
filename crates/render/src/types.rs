use std::path::PathBuf;

use translate_jap_core::{BBox, RegionClass};

/// A single text region to render onto a page background.
#[derive(Debug, Clone)]
pub struct RenderRegion {
    /// Bounding box in original page pixel coordinates.
    pub bbox: BBox,
    /// Korean translated text to typeset.
    pub ko: String,
    /// Semantic region class (used for future styling hooks).
    pub class: RegionClass,
    /// Explicit font size in pixels. When set, rendering starts at this size
    /// and only shrinks if the text does not fit.
    pub font_size: Option<f32>,
    /// Whether to render the text bold. `None` means auto: short digit/symbol
    /// only labels (e.g. `33`) are bold, all other text is normal weight.
    /// Bold uses a heavier variable-font weight plus a 1px overdraw.
    pub bold: Option<bool>,
}

/// Options controlling text layout and rendering.
#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// Path to the font file to load.
    pub font_path: PathBuf,
    /// Font family name used for shaping.
    pub font_family: String,
    /// Default font size in pixels when a region has no explicit size.
    pub default_font_size: f32,
    /// Minimum font size when auto-fitting. This is a hard floor: text is
    /// drawn at this size even if it then overflows.
    pub min_font_size: f32,
    /// Preferred readability floor. The renderer keeps text at or above this
    /// size when it can, growing a small region into free space around it to
    /// make room, and only shrinks below it (down to `min_font_size`) when the
    /// region cannot be grown enough.
    pub readable_min_font_size: f32,
    /// Readability floor for small regions (tiny speech bubbles). Small regions
    /// are grown further to reach this size; they only shrink below it when the
    /// growth cap is reached.
    pub small_readable_min_font_size: f32,
    /// Fraction of page height used as a readability floor for small bubbles.
    pub small_readable_page_height_ratio: f32,
    /// Bounds applied to the page-relative small-bubble floor.
    pub small_readable_min_bound: f32,
    pub small_readable_max_bound: f32,
    /// Maximum growth in pixels per side for a small region that needs room
    /// for its text. Neighbours and the page edge still limit growth.
    pub small_expand_max_px: f32,
    /// Maximum font size when auto-fitting.
    pub max_font_size: f32,
    /// Line height multiplier relative to font size.
    pub line_height_scale: f32,
    /// Inner padding in pixels applied to each side of the region box.
    pub padding: f32,
    /// Text color (RGB).
    pub color: [u8; 3],
    /// Optional background override (unused by default; background image is kept).
    pub background_override: Option<[u8; 3]>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            font_path: PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf"),
            font_family: "Noto Sans KR".to_string(),
            default_font_size: 40.0,
            min_font_size: 10.0,
            readable_min_font_size: 13.0,
            small_readable_min_font_size: 18.0,
            small_readable_page_height_ratio: 0.008,
            small_readable_min_bound: 20.0,
            small_readable_max_bound: 32.0,
            small_expand_max_px: 32.0,
            max_font_size: 72.0,
            line_height_scale: 1.15,
            padding: 4.0,
            color: [20, 20, 20],
            background_override: None,
        }
    }
}
