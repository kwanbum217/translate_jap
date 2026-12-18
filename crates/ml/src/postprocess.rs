//! Pure post-processing helpers: mask ops, NMS, grouping and reading order.

use image::{GrayImage, Luma};
use translate_jap_core::{BBox, RegionClass};

/// Detected text region produced by the detector (pixel coords in original image).
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedRegion {
    pub bbox: BBox,
    pub confidence: f32,
    pub class: RegionClass,
}

/// Grouped/ordered text region ready for OCR/render pipeline.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRegion {
    pub bbox: BBox,
    pub class: RegionClass,
    pub confidence: f32,
}

/// Dilate a grayscale mask by `radius` pixels using a square (Chebyshev) kernel.
///
/// Any zero pixel within `radius` of a non-zero pixel becomes white (255).
pub fn dilate_mask(mask: &GrayImage, radius: u32) -> GrayImage {
    if radius == 0 {
        return mask.clone();
    }
    let (w, h) = mask.dimensions();
    let mut out = GrayImage::new(w, h);
    let r = radius as i32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut on = false;
            'scan: for dy in -r..=r {
                let yy = y + dy;
                if yy < 0 || yy >= h as i32 {
                    continue;
                }
                for dx in -r..=r {
                    let xx = x + dx;
                    if xx < 0 || xx >= w as i32 {
                        continue;
                    }
                    if mask.get_pixel(xx as u32, yy as u32)[0] > 0 {
                        on = true;
                        break 'scan;
                    }
                }
            }
            if on {
                out.put_pixel(x as u32, y as u32, Luma([255u8]));
            }
        }
    }
    out
}

/// Intersection-over-union for two bboxes.
pub fn iou(a: &BBox, b: &BBox) -> f32 {
    let inter = a.intersection_area(b);
    if inter <= 0.0 {
        return 0.0;
    }
    let union = a.area() + b.area() - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// Greedy per-class NMS. Input boxes should already be confidence-filtered.
pub fn nms(mut boxes: Vec<DetectedRegion>, nms_threshold: f32) -> Vec<DetectedRegion> {
    // Sort descending by confidence for deterministic greedy selection.
    boxes.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.bbox.y1.partial_cmp(&b.bbox.y1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.bbox.x1.partial_cmp(&b.bbox.x1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut keep: Vec<DetectedRegion> = Vec::new();
    for b in boxes {
        let suppressed = keep
            .iter()
            .any(|k| k.class == b.class && iou(&k.bbox, &b.bbox) >= nms_threshold);
        if !suppressed {
            keep.push(b);
        }
    }
    keep
}

fn min_side(b: &BBox) -> f32 {
    b.width().min(b.height())
}

fn x_overlap_ratio(a: &BBox, b: &BBox) -> f32 {
    let overlap = (a.x2.min(b.x2) - a.x1.max(b.x1)).max(0.0);
    let base = a.width().min(b.width()).max(1.0);
    overlap / base
}

fn y_overlap_ratio(a: &BBox, b: &BBox) -> f32 {
    let overlap = (a.y2.min(b.y2) - a.y1.max(b.y1)).max(0.0);
    let base = a.height().min(b.height()).max(1.0);
    overlap / base
}

fn vertical_gap(a: &BBox, b: &BBox) -> f32 {
    if a.y2 < b.y1 {
        b.y1 - a.y2
    } else if b.y2 < a.y1 {
        a.y1 - b.y2
    } else {
        0.0
    }
}

fn horizontal_gap(a: &BBox, b: &BBox) -> f32 {
    if a.x2 < b.x1 {
        b.x1 - a.x2
    } else if b.x2 < a.x1 {
        a.x1 - b.x2
    } else {
        0.0
    }
}

/// Whether two regions look like lines of the same bubble/text block.
fn should_merge(a: &DetectedRegion, b: &DetectedRegion) -> bool {
    if a.class != b.class {
        return false;
    }
    // Strong overlap means same region.
    if iou(&a.bbox, &b.bbox) > 0.05 {
        return true;
    }
    let x_ov = x_overlap_ratio(&a.bbox, &b.bbox);
    let y_ov = y_overlap_ratio(&a.bbox, &b.bbox);
    let vgap = vertical_gap(&a.bbox, &b.bbox);
    let hgap = horizontal_gap(&a.bbox, &b.bbox);
    let avg_h = ((a.bbox.height() + b.bbox.height()) * 0.5).max(1.0);
    let avg_w = ((a.bbox.width() + b.bbox.width()) * 0.5).max(1.0);

    // Vertically stacked lines of same bubble: strong x overlap, small vertical gap.
    if x_ov >= 0.3 && vgap <= (avg_h * 0.75).max(18.0) {
        return true;
    }
    // Side-by-side fragments (horizontal text fragments): strong y overlap, small horizontal gap.
    if y_ov >= 0.5 && hgap <= (avg_w * 0.35).max(12.0) {
        return true;
    }
    false
}

fn merge_two(a: &DetectedRegion, b: &DetectedRegion) -> DetectedRegion {
    DetectedRegion {
        bbox: a.bbox.union(&b.bbox),
        class: a.class,
        confidence: a.confidence.max(b.confidence),
    }
}

/// Merge nearby line boxes that belong to the same bubble/block.
fn merge_lines(mut regions: Vec<DetectedRegion>) -> Vec<DetectedRegion> {
    // Deterministic order before merging.
    regions.sort_by(|a, b| {
        a.bbox
            .y1
            .partial_cmp(&b.bbox.y1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.bbox.x1.partial_cmp(&a.bbox.x1).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut changed = true;
    while changed {
        changed = false;
        let mut out: Vec<DetectedRegion> = Vec::new();
        let mut used = vec![false; regions.len()];
        for i in 0..regions.len() {
            if used[i] {
                continue;
            }
            let mut cur = regions[i].clone();
            used[i] = true;
            let mut merged_any = true;
            while merged_any {
                merged_any = false;
                for j in 0..regions.len() {
                    if used[j] {
                        continue;
                    }
                    if should_merge(&cur, &regions[j]) {
                        cur = merge_two(&cur, &regions[j]);
                        used[j] = true;
                        merged_any = true;
                        changed = true;
                    }
                }
            }
            out.push(cur);
        }
        regions = out;
    }
    regions
}

#[derive(Debug, Clone)]
struct Row {
    y_min: f32,
    y_max: f32,
    items: Vec<TextRegion>,
}

impl Row {
    fn bbox(&self) -> BBox {
        let mut b = self.items[0].bbox;
        for it in &self.items[1..] {
            b = b.union(&it.bbox);
        }
        b
    }

    fn overlaps_y(&self, r: &TextRegion) -> bool {
        let row_h = (self.y_max - self.y_min).max(1.0);
        let r_h = r.bbox.height().max(1.0);
        let overlap = (self.y_max.min(r.bbox.y2) - self.y_min.max(r.bbox.y1)).max(0.0);
        let ratio_row = overlap / row_h;
        let ratio_r = overlap / r_h;
        // Same band if substantial overlap, or centers are close.
        if ratio_row >= 0.35 || ratio_r >= 0.35 {
            return true;
        }
        let row_cy = (self.y_min + self.y_max) * 0.5;
        let r_cy = (r.bbox.y1 + r.bbox.y2) * 0.5;
        (row_cy - r_cy).abs() <= row_h.max(r_h) * 0.4
    }

    fn add(&mut self, r: TextRegion) {
        self.y_min = self.y_min.min(r.bbox.y1);
        self.y_max = self.y_max.max(r.bbox.y2);
        self.items.push(r);
    }
}

/// Sort regions in manga reading order: top-to-bottom rows, right-to-left within a row.
fn sort_manga_order(mut regions: Vec<TextRegion>) -> Vec<TextRegion> {
    // Seed ordering for deterministic clustering.
    regions.sort_by(|a, b| {
        let ay = (a.bbox.y1 + a.bbox.y2) * 0.5;
        let by = (b.bbox.y1 + b.bbox.y2) * 0.5;
        ay.partial_cmp(&by)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.bbox.x1.partial_cmp(&a.bbox.x1).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut rows: Vec<Row> = Vec::new();
    for r in regions {
        if let Some(row) = rows.iter_mut().find(|row| row.overlaps_y(&r)) {
            row.add(r);
        } else {
            rows.push(Row {
                y_min: r.bbox.y1,
                y_max: r.bbox.y2,
                items: vec![r],
            });
        }
    }

    rows.sort_by(|a, b| {
        a.y_min
            .partial_cmp(&b.y_min)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.bbox().x2.partial_cmp(&b.bbox().x2).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut out = Vec::new();
    for mut row in rows {
        // Right-to-left within row.
        row.items.sort_by(|a, b| {
            let ax = (a.bbox.x1 + a.bbox.x2) * 0.5;
            let bx = (b.bbox.x1 + b.bbox.x2) * 0.5;
            bx.partial_cmp(&ax)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.bbox.y1.partial_cmp(&b.bbox.y1).unwrap_or(std::cmp::Ordering::Equal))
        });
        out.extend(row.items);
    }
    out
}

/// Merge same-bubble lines, drop tiny noise, and sort in Japanese manga reading order.
///
/// - Noise filter: boxes whose min side is < 12px are removed.
/// - Merge: nearby/stacked boxes of the same class are unioned.
/// - Order: top-to-bottom, right-to-left (manga reading order).
pub fn group_and_order(
    regions: Vec<DetectedRegion>,
    _width: u32,
    _height: u32,
) -> Vec<TextRegion> {
    let filtered: Vec<DetectedRegion> = regions
        .into_iter()
        .filter(|r| min_side(&r.bbox) >= 12.0 && !r.bbox.is_empty())
        .collect();
    let merged = merge_lines(filtered);
    let text_regions = merged
        .into_iter()
        .map(|r| TextRegion {
            bbox: r.bbox,
            class: r.class,
            confidence: r.confidence,
        })
        .collect();
    sort_manga_order(text_regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x1: f32, y1: f32, x2: f32, y2: f32, class: RegionClass) -> DetectedRegion {
        DetectedRegion {
            bbox: BBox::new(x1, y1, x2, y2),
            confidence: 0.9,
            class,
        }
    }

    fn det_conf(x1: f32, y1: f32, x2: f32, y2: f32, class: RegionClass, conf: f32) -> DetectedRegion {
        DetectedRegion {
            bbox: BBox::new(x1, y1, x2, y2),
            confidence: conf,
            class,
        }
    }

    #[test]
    fn dilate_mask_expands_pixels() {
        let mut m = GrayImage::new(5, 5);
        m.put_pixel(2, 2, Luma([255]));
        let d = dilate_mask(&m, 1);
        assert_eq!(d.get_pixel(2, 2)[0], 255);
        assert_eq!(d.get_pixel(1, 2)[0], 255);
        assert_eq!(d.get_pixel(3, 3)[0], 255);
        assert_eq!(d.get_pixel(0, 0)[0], 0);
    }

    #[test]
    fn dilate_mask_radius_zero_is_identity() {
        let mut m = GrayImage::new(3, 3);
        m.put_pixel(1, 1, Luma([255]));
        let d = dilate_mask(&m, 0);
        assert_eq!(d, m);
    }

    #[test]
    fn nms_suppresses_overlap_same_class() {
        let a = DetectedRegion { bbox: BBox::new(10., 10., 110., 60.), confidence: 0.9, class: RegionClass::Speech };
        let b = DetectedRegion { bbox: BBox::new(12., 12., 112., 62.), confidence: 0.8, class: RegionClass::Speech };
        let out = nms(vec![b.clone(), a.clone()], 0.5);
        assert_eq!(out.len(), 1);
        assert!((out[0].confidence - 0.9).abs() < 1e-6);
    }

    #[test]
    fn nms_keeps_different_classes() {
        let a = DetectedRegion { bbox: BBox::new(10., 10., 110., 60.), confidence: 0.9, class: RegionClass::Speech };
        let b = DetectedRegion { bbox: BBox::new(12., 12., 112., 62.), confidence: 0.8, class: RegionClass::Narration };
        let out = nms(vec![a, b], 0.5);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn group_and_order_merges_stacked_lines() {
        // Two lines of the same bubble, stacked vertically with similar x range.
        let top = det(100.0, 100.0, 200.0, 130.0, RegionClass::Speech);
        let bottom = det(100.0, 135.0, 200.0, 165.0, RegionClass::Speech);
        let out = group_and_order(vec![top, bottom], 1000, 1000);
        assert_eq!(out.len(), 1);
        assert!((out[0].bbox.y1 - 100.0).abs() < 1e-3);
        assert!((out[0].bbox.y2 - 165.0).abs() < 1e-3);
        assert!((out[0].bbox.x1 - 100.0).abs() < 1e-3);
        assert!((out[0].bbox.x2 - 200.0).abs() < 1e-3);
    }

    #[test]
    fn group_and_order_filters_noise() {
        let noise = det(10.0, 10.0, 18.0, 15.0, RegionClass::Speech); // 8x5
        let real = det(100.0, 100.0, 200.0, 150.0, RegionClass::Speech);
        let out = group_and_order(vec![noise, real], 1000, 1000);
        assert_eq!(out.len(), 1);
        assert!((out[0].bbox.x1 - 100.0).abs() < 1e-3);
    }

    #[test]
    fn group_and_order_sorts_top_to_bottom_right_to_left() {
        // Manga order: top row first, within row rightmost first.
        let top_right = det(700.0, 100.0, 900.0, 160.0, RegionClass::Speech);
        let top_left = det(100.0, 100.0, 300.0, 160.0, RegionClass::Speech);
        let bottom_right = det(700.0, 400.0, 900.0, 460.0, RegionClass::Speech);
        let out = group_and_order(vec![top_left.clone(), bottom_right.clone(), top_right.clone()], 1000, 1000);
        assert_eq!(out.len(), 3);
        // top row rightmost first
        assert!(out[0].bbox.x1 > 600.0);
        assert!(out[0].bbox.y1 < 200.0);
        // top row left
        assert!(out[1].bbox.x1 < 200.0);
        assert!(out[1].bbox.y1 < 200.0);
        // bottom row
        assert!(out[2].bbox.y1 > 300.0);
    }

    #[test]
    fn group_and_order_does_not_merge_different_classes() {
        let a = det(100.0, 100.0, 200.0, 130.0, RegionClass::Speech);
        let b = det(100.0, 135.0, 200.0, 165.0, RegionClass::Narration);
        let out = group_and_order(vec![a, b], 1000, 1000);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn group_and_order_empty_input() {
        let out = group_and_order(vec![], 1000, 1000);
        assert!(out.is_empty());
    }

    #[test]
    fn group_and_order_single_region_preserved() {
        let r = det(100.0, 200.0, 180.0, 260.0, RegionClass::Speech);
        let out = group_and_order(vec![r], 800, 1200);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].bbox, BBox::new(100.0, 200.0, 180.0, 260.0));
        assert_eq!(out[0].class, RegionClass::Speech);
    }

    #[test]
    fn group_and_order_noise_boundary_12px() {
        // min side exactly 12 should be kept; 11 should be dropped.
        let keep = det(10.0, 10.0, 30.0, 22.0, RegionClass::Speech); // 20x12
        let drop = det(10.0, 40.0, 30.0, 51.0, RegionClass::Speech); // 20x11
        let out = group_and_order(vec![keep, drop], 1000, 1000);
        assert_eq!(out.len(), 1);
        assert!((out[0].bbox.y1 - 10.0).abs() < 1e-3);
    }

    #[test]
    fn group_and_order_merges_overlapping_same_class() {
        let a = det(100.0, 100.0, 200.0, 160.0, RegionClass::Speech);
        let b = det(150.0, 120.0, 260.0, 180.0, RegionClass::Speech);
        let out = group_and_order(vec![a, b], 1000, 1000);
        assert_eq!(out.len(), 1);
        assert!(out[0].bbox.x1 <= 100.0 + 1e-3);
        assert!(out[0].bbox.x2 >= 260.0 - 1e-3);
    }

    #[test]
    fn nms_empty_and_single() {
        assert!(nms(vec![], 0.5).is_empty());
        let one = det(0.0, 0.0, 10.0, 10.0, RegionClass::Speech);
        let out = nms(vec![one.clone()], 0.5);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn nms_prefers_higher_confidence() {
        let low = det_conf(10.0, 10.0, 110.0, 60.0, RegionClass::Speech, 0.5);
        let high = det_conf(12.0, 12.0, 112.0, 62.0, RegionClass::Speech, 0.95);
        let out = nms(vec![low, high], 0.5);
        assert_eq!(out.len(), 1);
        assert!((out[0].confidence - 0.95).abs() < 1e-6);
    }

    #[test]
    fn iou_disjoint_is_zero() {
        let a = BBox::new(0.0, 0.0, 10.0, 10.0);
        let b = BBox::new(20.0, 20.0, 30.0, 30.0);
        assert_eq!(iou(&a, &b), 0.0);
    }

    #[test]
    fn iou_identical_is_one() {
        let a = BBox::new(0.0, 0.0, 10.0, 10.0);
        assert!((iou(&a, &a) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn dilate_mask_all_zero_stays_zero() {
        let m = GrayImage::new(10, 10);
        let d = dilate_mask(&m, 3);
        assert!(d.pixels().all(|p| p[0] == 0));
    }
}
