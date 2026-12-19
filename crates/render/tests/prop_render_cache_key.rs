//! Property tests for `render_cache_key` (via the core public API).

use proptest::prelude::*;
use translate_jap_core::render_cache_key;

fn prop_config() -> ProptestConfig {
    ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::with_cases(64)
    }
}

proptest! {
    #![proptest_config(prop_config())]

    #[test]
    fn render_cache_key_is_deterministic(a in "\\PC*") {
        let k1 = render_cache_key(&a, "regions-v1", "style-v1");
        let k2 = render_cache_key(&a, "regions-v1", "style-v1");
        // Correct: identical inputs produce the same key.
        prop_assert_eq!(k1, k2);
    }

    #[test]
    fn render_cache_key_differs_when_page_id_changes(a in "\\PC*") {
        let k1 = render_cache_key(&a, "regions-v1", "style-v1");
        let k2 = render_cache_key(&format!("{a}-other"), "regions-v1", "style-v1");
        // Correct: changing any input field must change the key.
        prop_assert_ne!(k1, k2);
    }

    #[test]
    fn render_cache_key_differs_when_regions_version_changes(a in "\\PC*") {
        let k1 = render_cache_key(&a, "regions-v1", "style-v1");
        let k2 = render_cache_key(&a, "regions-v2", "style-v1");
        // Correct: changing any input field must change the key.
        prop_assert_ne!(k1, k2);
    }

    #[test]
    fn render_cache_key_differs_when_style_version_changes(a in "\\PC*") {
        let k1 = render_cache_key(&a, "regions-v1", "style-v1");
        let k2 = render_cache_key(&a, "regions-v1", "style-v2");
        // Correct: changing any input field must change the key.
        prop_assert_ne!(k1, k2);
    }
}
