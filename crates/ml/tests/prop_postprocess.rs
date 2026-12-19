//! Property tests (proptest) for `dilate_mask` and `group_and_order`.
//!
//! Rules under test (see `docs/architecture/CONTRACT.md`):
//! - `dilate_mask`: result size is invariant, radius 0 is identity,
//!   input white pixels stay white (monotone expansion), and the count of
//!   white pixels never decreases as the radius grows.
//! - `group_and_order`: already separated regions keep their count
//!   (no loss, no duplication), results are deterministic for the same
//!   input, and output boxes stay within the input bbox bounds.

use image::{GrayImage, Luma};
use proptest::prelude::*;
use translate_jap_core::{BBox, RegionClass};
use translate_jap_ml::{dilate_mask, group_and_order, DetectedRegion};

fn prop_config() -> ProptestConfig {
    ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::with_cases(64)
    }
}

fn any_gray_image() -> impl Strategy<Value = GrayImage> {
    (1u32..12, 1u32..12).prop_flat_map(|(w, h)| {
        let n = (w * h) as usize;
        prop::collection::vec((0u32..w, 0u32..h), 0..n).prop_map(move |pts| {
            let mut img = GrayImage::new(w, h);
            for (x, y) in pts {
                img.put_pixel(x, y, Luma([255u8]));
            }
            img
        })
    })
}

fn separated_regions() -> impl Strategy<Value = Vec<DetectedRegion>> {
    (1usize..6).prop_map(|n| {
        (0..n)
            .map(|i| DetectedRegion {
                bbox: BBox::new(
                    (i * 1000) as f32,
                    (i * 1000) as f32,
                    (i * 1000 + 40) as f32,
                    (i * 1000 + 40) as f32,
                ),
                confidence: 0.9,
                class: RegionClass::Speech,
            })
            .collect()
    })
}

fn count_white(img: &GrayImage) -> usize {
    let (w, h) = img.dimensions();
    let mut n = 0;
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[0] > 0 {
                n += 1;
            }
        }
    }
    n
}

proptest! {
    #![proptest_config(prop_config())]

    #[test]
    fn dilate_result_size_invariant(mask in any_gray_image(), radius in 0u32..4) {
        let out = dilate_mask(&mask, radius);
        prop_assert_eq!(out.dimensions(), (mask.width(), mask.height()));
    }

    #[test]
    fn dilate_radius_zero_is_identity(mask in any_gray_image()) {
        let d = dilate_mask(&mask, 0);
        prop_assert_eq!(d, mask);
    }

    #[test]
    fn dilate_preserves_input_white_pixels(mask in any_gray_image(), radius in 1u32..4) {
        let out = dilate_mask(&mask, radius);
        // Every input white pixel must remain white in the output.
        let preserved = (0..mask.width()).all(|x| (0..mask.height()).all(|y| {
            mask.get_pixel(x, y)[0] == 0 || out.get_pixel(x, y)[0] > 0
        }));
        prop_assert!(preserved);
    }

    #[test]
    fn dilate_only_marks_pixels_near_input_white(mask in any_gray_image(), radius in 1u32..4) {
        let out = dilate_mask(&mask, radius);
        // A white output pixel must have an input white pixel within
        // Chebyshev distance `radius`.
        let only_near_input_white = (0..mask.width()).all(|x| (0..mask.height()).all(|y| {
            if out.get_pixel(x, y)[0] > 0 {
                (0..mask.width()).any(|x2| {
                    (0..mask.height()).any(|y2| {
                        mask.get_pixel(x2, y2)[0] > 0
                            && (x2.abs_diff(x) <= radius)
                            && (y2.abs_diff(y) <= radius)
                    })
                })
            } else {
                true
            }
        }));
        prop_assert!(only_near_input_white);
    }

    #[test]
    fn dilate_white_pixel_count_non_decreasing_with_radius(mask in any_gray_image()) {
        let mut prev = count_white(&dilate_mask(&mask, 0));
        for r in 1..4u32 {
            let cur = count_white(&dilate_mask(&mask, r));
            prop_assert!(cur >= prev);
            prev = cur;
        }
    }

    #[test]
    fn group_and_order_preserves_input_region_count(regions in separated_regions()) {
        let out = group_and_order(regions.clone(), 1000, 1000);
        prop_assert_eq!(out.len(), regions.len());
    }

    #[test]
    fn group_and_order_is_deterministic(regions in separated_regions()) {
        let a = group_and_order(regions.clone(), 1000, 1000);
        let b = group_and_order(regions.clone(), 1000, 1000);
        prop_assert_eq!(a, b);
    }

    #[test]
    fn group_and_order_output_boxes_within_input_bounds(regions in separated_regions()) {
        let out = group_and_order(regions.clone(), 1000, 1000);
        let min_x1 = regions.iter().map(|r| r.bbox.x1).fold(f32::INFINITY, f32::min);
        let max_x2 = regions.iter().map(|r| r.bbox.x2).fold(f32::NEG_INFINITY, f32::max);
        let min_y1 = regions.iter().map(|r| r.bbox.y1).fold(f32::INFINITY, f32::min);
        let max_y2 = regions.iter().map(|r| r.bbox.y2).fold(f32::NEG_INFINITY, f32::max);
        for r in &out {
            prop_assert!(r.bbox.x1 >= min_x1);
            prop_assert!(r.bbox.x2 <= max_x2);
            prop_assert!(r.bbox.y1 >= min_y1);
            prop_assert!(r.bbox.y2 <= max_y2);
        }
    }

    #[test]
    fn group_and_order_preserves_class_and_confidence(regions in separated_regions()) {
        let out = group_and_order(regions.clone(), 1000, 1000);
        let mut in_keys: Vec<(String, f32)> =
            regions.iter().map(|r| (r.class.as_str().to_string(), r.confidence)).collect();
        let mut out_keys: Vec<(String, f32)> =
            out.iter().map(|r| (r.class.as_str().to_string(), r.confidence)).collect();
        in_keys.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        out_keys.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        prop_assert_eq!(in_keys, out_keys);
    }
}
