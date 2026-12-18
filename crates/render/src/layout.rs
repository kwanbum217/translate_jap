//! Pure geometry helpers used to place translated text inside a region.
//!
//! The helpers in this module deliberately know nothing about fonts: they
//! decide *where* text may be drawn (clamped to the page, optionally grown into
//! free space around a small region, inset by padding) and *how large* it may
//! be. This keeps the placement policy unit-testable without a font file.

use translate_jap_core::BBox;

/// How far a region may grow on one axis when its text needs more room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ExpandCaps {
    /// Growth relative to the region's own width/height.
    pub ratio: f32,
    /// Minimum growth per side in pixels.
    pub min_px: f32,
    /// Maximum growth per side in pixels.
    pub max_px: f32,
}

impl Default for ExpandCaps {
    fn default() -> Self {
        Self {
            ratio: 0.5,
            min_px: 10.0,
            max_px: 40.0,
        }
    }
}

/// Empty gap kept between a grown region and its neighbours.
pub(crate) const NEIGHBOR_MARGIN: f32 = 3.0;

/// Clamp `bbox` to the page; `None` when nothing is left.
pub(crate) fn clamp_to_page(bbox: &BBox, page_w: f32, page_h: f32) -> Option<BBox> {
    let clamped = bbox.clamp(page_w.max(0.0), page_h.max(0.0));
    if clamped.is_empty() {
        None
    } else {
        Some(clamped)
    }
}

/// Grow `bbox` into free space around it, bounded by the page and by
/// neighbouring regions (each side may use at most half of the gap so two
/// regions never grow into each other).
pub(crate) fn expand_bbox(
    bbox: &BBox,
    others: &[BBox],
    page_w: f32,
    page_h: f32,
    caps: ExpandCaps,
) -> BBox {
    // An overlapping neighbour already occupies our space: growing would only
    // make the collision worse.
    if others.iter().any(|other| bbox.intersects(other)) {
        return *bbox;
    }

    let want_x = (bbox.width() * caps.ratio).clamp(caps.min_px, caps.max_px);
    let want_y = (bbox.height() * caps.ratio).clamp(caps.min_px, caps.max_px);

    // Maximum growth per side before leaving the page.
    let mut left = bbox.x1.max(0.0);
    let mut right = (page_w - bbox.x2).max(0.0);
    let mut top = bbox.y1.max(0.0);
    let mut bottom = (page_h - bbox.y2).max(0.0);

    for other in others {
        // Only boxes that share a band with us on the perpendicular axis can
        // limit this side. Half of the gap is available to each neighbour so
        // two regions never grow into each other.
        let vertical_overlap =
            other.y1 < bbox.y2 + NEIGHBOR_MARGIN && other.y2 > bbox.y1 - NEIGHBOR_MARGIN;
        if vertical_overlap {
            if other.x2 <= bbox.x1 {
                let gap = (bbox.x1 - other.x2 - NEIGHBOR_MARGIN).max(0.0) / 2.0;
                left = left.min(gap);
            }
            if other.x1 >= bbox.x2 {
                let gap = (other.x1 - bbox.x2 - NEIGHBOR_MARGIN).max(0.0) / 2.0;
                right = right.min(gap);
            }
        }
        let horizontal_overlap =
            other.x1 < bbox.x2 + NEIGHBOR_MARGIN && other.x2 > bbox.x1 - NEIGHBOR_MARGIN;
        if horizontal_overlap {
            if other.y2 <= bbox.y1 {
                let gap = (bbox.y1 - other.y2 - NEIGHBOR_MARGIN).max(0.0) / 2.0;
                top = top.min(gap);
            }
            if other.y1 >= bbox.y2 {
                let gap = (other.y1 - bbox.y2 - NEIGHBOR_MARGIN).max(0.0) / 2.0;
                bottom = bottom.min(gap);
            }
        }
    }

    BBox::new(
        bbox.x1 - want_x.min(left),
        bbox.y1 - want_y.min(top),
        bbox.x2 + want_x.min(right),
        bbox.y2 + want_y.min(bottom),
    )
}

/// Inset `area` by `padding`, keeping the result inside the page and at least
/// one pixel wide/tall.
///
/// The padding is capped at 20% of the area's own size so a tiny region keeps
/// usable text space instead of collapsing to nothing.
pub(crate) fn inner_area(area: &BBox, padding: f32, page_w: f32, page_h: f32) -> BBox {
    let padding = padding.max(0.0);
    let pad_x = padding
        .min(area.width() * 0.2)
        .min((area.width() - 1.0).max(0.0) / 2.0);
    let pad_y = padding
        .min(area.height() * 0.2)
        .min((area.height() - 1.0).max(0.0) / 2.0);
    BBox::new(
        area.x1 + pad_x,
        area.y1 + pad_y,
        area.x2 - pad_x,
        area.y2 - pad_y,
    )
    .clamp(page_w.max(0.0), page_h.max(0.0))
}

/// Largest value in `[lo, hi]` accepted by `fits`.
///
/// Returns `lo` when no value is accepted: the caller treats `lo` as a
/// guaranteed minimum even when it overflows.
pub(crate) fn largest_fitting(lo: f32, hi: f32, mut fits: impl FnMut(f32) -> bool) -> f32 {
    let lo = lo.max(0.0);
    if hi < lo {
        return lo;
    }
    let mut best = lo;
    let mut low = lo;
    let mut high = hi;
    while low <= high {
        let mid = ((low + high) / 2.0).floor().clamp(lo, hi);
        if fits(mid) {
            best = mid;
            low = mid + 1.0;
        } else if mid <= lo {
            break;
        } else {
            high = mid - 1.0;
        }
        if low > hi {
            break;
        }
    }
    best
}

/// Pick a font size that prefers a readable floor but still honours a hard
/// minimum.
///
/// 1. If the readability floor fits, use the largest size in
///    `[readable, start]` that fits.
/// 2. Otherwise shrink into `[hard_min, readable)` to avoid overflowing.
/// 3. If nothing fits, return `hard_min` (the guaranteed floor).
pub(crate) fn choose_font_size(
    start: f32,
    hard_min: f32,
    readable_min: f32,
    mut fits: impl FnMut(f32) -> bool,
) -> f32 {
    let hard_min = hard_min.max(1.0);
    let start = start.max(hard_min);
    let readable = readable_min.max(hard_min).min(start);
    if fits(readable) {
        largest_fitting(readable, start, fits)
    } else {
        largest_fitting(hard_min, (readable - 1.0).max(hard_min), fits)
    }
}

/// Boxes whose area is at most this many px² follow the small-region policy
/// (tiny speech bubbles, roughly 2,700~8,000 px² on a 1967×2880 page).
pub(crate) const SMALL_REGION_AREA: f32 = 8000.0;

/// Longest run of non-space characters that still counts as a short
/// number/symbol label (e.g. `33`, `!?`).
pub(crate) const SHORT_LABEL_MAX_CHARS: usize = 4;

/// Whether `bbox` is a small region (tiny bubble) by its area.
pub(crate) fn is_small_region(bbox: &BBox) -> bool {
    let area = bbox.width() * bbox.height();
    bbox.width() > 0.0 && bbox.height() > 0.0 && area <= SMALL_REGION_AREA
}

/// Readability floor for one region: small regions use `small`, every other
/// region uses `regular`. The small floor never drops below the regular one.
pub(crate) fn readable_floor(bbox: &BBox, regular: f32, small: f32) -> f32 {
    if is_small_region(bbox) {
        small.max(regular)
    } else {
        regular
    }
}

/// Growth limits for one region. Small regions may grow further (up to
/// `small_max_px` per side) so their text can reach the readability floor.
pub(crate) fn expand_caps_for(bbox: &BBox, small_max_px: f32) -> ExpandCaps {
    if is_small_region(bbox) {
        ExpandCaps {
            ratio: 0.75,
            min_px: 12.0,
            max_px: small_max_px.max(0.0),
        }
    } else {
        ExpandCaps::default()
    }
}

/// True for short labels made only of digits and symbols (no letters), such as
/// `33`, `12` or `!?`. Empty or whitespace-only text is never a label.
pub(crate) fn is_short_numeric_or_symbol(text: &str) -> bool {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    !chars.is_empty()
        && chars.len() <= SHORT_LABEL_MAX_CHARS
        && chars.iter().all(|c| c.is_numeric() || !c.is_alphanumeric())
}

/// Effective bold flag: an explicit style wins; otherwise short number/symbol
/// labels are bold (source typesetting often uses heavy digits) and everything
/// else is normal weight.
pub(crate) fn resolve_bold(explicit: Option<bool>, text: &str) -> bool {
    explicit.unwrap_or_else(|| is_short_numeric_or_symbol(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(x1: f32, y1: f32, x2: f32, y2: f32) -> BBox {
        BBox::new(x1, y1, x2, y2)
    }

    #[test]
    fn clamp_to_page_keeps_partial_boxes_and_drops_offscreen() {
        assert_eq!(
            clamp_to_page(&bbox(-5.0, -5.0, 10.0, 10.0), 100.0, 100.0),
            Some(bbox(0.0, 0.0, 10.0, 10.0))
        );
        assert_eq!(
            clamp_to_page(&bbox(90.0, 90.0, 150.0, 150.0), 100.0, 100.0),
            Some(bbox(90.0, 90.0, 100.0, 100.0))
        );
        assert_eq!(
            clamp_to_page(&bbox(-20.0, -20.0, -5.0, -5.0), 100.0, 100.0),
            None
        );
        assert_eq!(
            clamp_to_page(&bbox(10.0, 10.0, 10.0, 20.0), 100.0, 100.0),
            None
        );
    }

    #[test]
    fn expand_bbox_grows_by_ratio_clamped_to_caps() {
        let caps = ExpandCaps::default();
        // Small box: the ratio result is below the minimum growth.
        let out = expand_bbox(&bbox(100.0, 100.0, 120.0, 110.0), &[], 400.0, 400.0, caps);
        assert_eq!(out, bbox(90.0, 90.0, 130.0, 120.0));
        // Big box: the ratio result is clamped to the maximum growth.
        let out = expand_bbox(&bbox(100.0, 100.0, 400.0, 400.0), &[], 1000.0, 1000.0, caps);
        assert_eq!(out.width(), 300.0 + 2.0 * caps.max_px);
        assert_eq!(out.height(), 300.0 + 2.0 * caps.max_px);
    }

    #[test]
    fn expand_bbox_stops_at_page_edges() {
        let caps = ExpandCaps::default();
        let out = expand_bbox(&bbox(0.0, 0.0, 20.0, 10.0), &[], 100.0, 100.0, caps);
        assert_eq!(out.x1, 0.0);
        assert_eq!(out.y1, 0.0);
        assert_eq!(out.x2, 30.0);
        assert_eq!(out.y2, 20.0);
    }

    #[test]
    fn expand_bbox_shares_gap_with_neighbour() {
        let caps = ExpandCaps::default();
        let a = bbox(100.0, 100.0, 120.0, 110.0);
        let b = bbox(140.0, 100.0, 160.0, 110.0); // 20px gap
        let out = expand_bbox(&a, &[b], 400.0, 400.0, caps);
        let expected = (20.0 - NEIGHBOR_MARGIN) / 2.0;
        assert!(
            (out.x2 - (120.0 + expected)).abs() < 1e-4,
            "expected right side {expected}, got {}",
            out.x2 - 120.0
        );
        assert!(out.x2 < 140.0, "must not touch the neighbour");
    }

    #[test]
    fn expand_bbox_does_not_grow_into_overlapping_neighbour() {
        let caps = ExpandCaps::default();
        let a = bbox(100.0, 100.0, 120.0, 110.0);
        let overlapping = bbox(110.0, 95.0, 130.0, 115.0);
        let out = expand_bbox(&a, &[overlapping], 400.0, 400.0, caps);
        assert_eq!(out.x2, 120.0);
    }

    #[test]
    fn inner_area_respects_padding_and_stays_in_page() {
        assert_eq!(
            inner_area(&bbox(10.0, 10.0, 110.0, 110.0), 6.0, 200.0, 200.0),
            bbox(16.0, 16.0, 104.0, 104.0)
        );

        // Tiny box: padding is capped, never inverted or outside the page.
        let tiny = inner_area(&bbox(0.0, 0.0, 4.0, 2.0), 6.0, 10.0, 10.0);
        assert!(tiny.width() >= 1.0 && tiny.height() >= 1.0, "tiny={tiny:?}");
        assert!(tiny.x1 >= 0.0 && tiny.y1 >= 0.0 && tiny.x2 <= 10.0 && tiny.y2 <= 10.0);

        // Area touching the far page edge stays inside it.
        let edge = inner_area(&bbox(90.0, 90.0, 100.0, 100.0), 6.0, 100.0, 100.0);
        assert_eq!(edge, bbox(92.0, 92.0, 98.0, 98.0));
    }

    #[test]
    fn largest_fitting_picks_largest_accepted() {
        assert_eq!(largest_fitting(10.0, 40.0, |s| s <= 20.0), 20.0);
        assert_eq!(largest_fitting(10.0, 40.0, |_| true), 40.0);
        // Nothing fits: the hard floor is returned anyway.
        assert_eq!(largest_fitting(10.0, 40.0, |_| false), 10.0);
        assert_eq!(largest_fitting(10.0, 10.0, |_| true), 10.0);
    }

    #[test]
    fn choose_font_size_prefers_readable_floor_then_shrinks() {
        // Plenty of room: grow up to the start size.
        assert_eq!(choose_font_size(40.0, 10.0, 13.0, |s| s <= 30.0), 30.0);
        // Readability floor fits: never go below it.
        assert_eq!(choose_font_size(40.0, 10.0, 13.0, |s| s <= 15.0), 15.0);
        // Readability floor does not fit: shrink below it but not below the hard minimum.
        assert_eq!(choose_font_size(40.0, 10.0, 13.0, |s| s <= 11.0), 11.0);
        // Nothing above the hard minimum fits: the floor is returned anyway.
        assert_eq!(choose_font_size(40.0, 10.0, 13.0, |s| s <= 8.0), 10.0);
        // Start below the readability floor: readable is capped by start.
        assert_eq!(choose_font_size(11.0, 10.0, 13.0, |_| true), 11.0);
    }

    #[test]
    fn small_region_is_classified_by_box_area() {
        // Tiny speech bubbles (about 2,700~4,000 px²) and a bit larger ones are small.
        assert!(is_small_region(&bbox(0.0, 0.0, 60.0, 50.0)));
        assert!(is_small_region(&bbox(0.0, 0.0, 80.0, 60.0)));
        assert!(is_small_region(&bbox(0.0, 0.0, 90.0, 70.0)));
        assert!(is_small_region(&bbox(0.0, 0.0, 96.0, 80.0)));
        // Regular regions and degenerate boxes are not small.
        assert!(!is_small_region(&bbox(0.0, 0.0, 100.0, 100.0)));
        assert!(!is_small_region(&bbox(0.0, 0.0, 200.0, 150.0)));
        assert!(!is_small_region(&bbox(10.0, 10.0, 10.0, 60.0)));
    }

    #[test]
    fn readable_floor_is_raised_only_for_small_regions() {
        let tiny = bbox(0.0, 0.0, 60.0, 50.0);
        let large = bbox(0.0, 0.0, 300.0, 200.0);
        assert_eq!(readable_floor(&tiny, 13.0, 18.0), 18.0);
        assert_eq!(readable_floor(&large, 13.0, 18.0), 13.0);
        // The small floor never drops below the regular floor.
        assert_eq!(readable_floor(&tiny, 20.0, 18.0), 20.0);
    }

    #[test]
    fn small_region_expand_caps_are_wider_than_regular_growth() {
        let tiny = bbox(0.0, 0.0, 60.0, 50.0);
        let large = bbox(0.0, 0.0, 300.0, 200.0);
        let small = expand_caps_for(&tiny, 32.0);
        assert_eq!(small.max_px, 32.0);
        assert!(small.ratio > ExpandCaps::default().ratio);
        assert_eq!(expand_caps_for(&large, 32.0), ExpandCaps::default());
    }

    #[test]
    fn small_region_growth_is_capped_per_side() {
        let caps = expand_caps_for(&bbox(900.0, 1000.0, 960.0, 1050.0), 32.0);
        let out = expand_bbox(
            &bbox(900.0, 1000.0, 960.0, 1050.0),
            &[],
            1967.0,
            2880.0,
            caps,
        );
        assert_eq!(out.x1, 900.0 - 32.0);
        assert_eq!(out.x2, 960.0 + 32.0);
        assert_eq!(out.y1, 1000.0 - 32.0);
        assert_eq!(out.y2, 1050.0 + 32.0);
    }

    #[test]
    fn small_region_growth_keeps_neighbour_margin_and_page_edge() {
        let caps = expand_caps_for(&bbox(0.0, 0.0, 60.0, 50.0), 32.0);
        // Neighbour 10px to the right: only (10 - 3) / 2 = 3.5px may be used.
        let neighbour = bbox(70.0, 0.0, 120.0, 50.0);
        let out = expand_bbox(
            &bbox(0.0, 0.0, 60.0, 50.0),
            &[neighbour],
            1967.0,
            2880.0,
            caps,
        );
        assert!(out.x2 <= 60.0 + 3.5 + 1e-4, "grew into neighbour: {out:?}");
        assert!(out.x2 < neighbour.x1);
        // Page corner: nothing may grow past x1 = 0 or y1 = 0.
        assert_eq!(out.x1, 0.0);
        assert_eq!(out.y1, 0.0);
    }

    #[test]
    fn numeric_and_symbol_only_short_text_is_bold_by_default() {
        assert!(is_short_numeric_or_symbol("33"));
        assert!(is_short_numeric_or_symbol("12"));
        assert!(is_short_numeric_or_symbol("!?"));
        assert!(is_short_numeric_or_symbol("1.5"));
        assert!(is_short_numeric_or_symbol(" 33 "));
    }

    #[test]
    fn hangul_empty_and_long_text_is_not_bold_by_default() {
        assert!(!is_short_numeric_or_symbol("앗"));
        assert!(!is_short_numeric_or_symbol("안녕"));
        assert!(!is_short_numeric_or_symbol("33번"));
        assert!(!is_short_numeric_or_symbol(""));
        assert!(!is_short_numeric_or_symbol("   "));
        assert!(!is_short_numeric_or_symbol("12345678"));
    }

    #[test]
    fn explicit_bold_flag_overrides_the_heuristic() {
        assert!(resolve_bold(None, "33"));
        assert!(!resolve_bold(None, "앗"));
        assert!(!resolve_bold(Some(false), "33"));
        assert!(resolve_bold(Some(true), "안녕"));
    }
}
