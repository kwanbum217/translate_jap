//! Translation memory: pick earlier source/translation pairs worth showing the
//! model so repeated or similar lines keep one wording across a book.

use crate::prompt::MEMORY_MAX_ITEMS;
use crate::MemoryItem;

/// Cosine similarity at or above which a line counts as similar.
pub const SIMILARITY_THRESHOLD: f32 = 0.82;
/// Most fuzzy matches taken for one source line.
pub const FUZZY_PER_QUERY: usize = 2;
/// Shorter lines are only matched exactly: their embeddings are too noisy.
pub const MIN_FUZZY_CHARS: usize = 3;

/// An earlier source line with its accepted translation (and embedding, if any).
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryCandidate {
    pub src: String,
    pub dst: String,
    pub vector: Option<Vec<f32>>,
}

/// A source line about to be translated (and its embedding, if any).
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryQuery {
    pub text: String,
    pub vector: Option<Vec<f32>>,
}

/// Cosine similarity; `0.0` for zero vectors or vectors of different length.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na * nb)
    }
}

fn usable(c: &MemoryCandidate) -> bool {
    !c.src.trim().is_empty()
        && !c.dst.trim().is_empty()
        && !c.dst.chars().any(|ch| {
            ('\u{3041}'..='\u{3096}').contains(&ch) || ('\u{30A1}'..='\u{30FA}').contains(&ch)
        })
}

/// Reference pairs for a page: identical earlier lines first (the most recent
/// translation of each), then up to [`FUZZY_PER_QUERY`] embedding neighbours per
/// line at or above [`SIMILARITY_THRESHOLD`]. At most [`MEMORY_MAX_ITEMS`] pairs.
pub fn select_memory(queries: &[MemoryQuery], candidates: &[MemoryCandidate]) -> Vec<MemoryItem> {
    let usable: Vec<&MemoryCandidate> = candidates.iter().filter(|c| usable(c)).collect();
    let mut out: Vec<MemoryItem> = Vec::new();
    let push = |out: &mut Vec<MemoryItem>, c: &MemoryCandidate| {
        let src = c.src.trim();
        if out.len() < MEMORY_MAX_ITEMS && !out.iter().any(|m| m.src == src) {
            out.push(MemoryItem {
                src: src.to_string(),
                dst: c.dst.trim().to_string(),
            });
        }
    };

    for query in queries {
        let text = query.text.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(c) = usable.iter().rev().find(|c| c.src.trim() == text) {
            push(&mut out, c);
        }
    }

    for query in queries {
        let text = query.text.trim();
        let Some(qv) = query.vector.as_deref() else {
            continue;
        };
        if text.chars().count() < MIN_FUZZY_CHARS {
            continue;
        }
        let mut scored: Vec<(f32, &MemoryCandidate)> = usable
            .iter()
            .filter(|c| c.src.trim() != text)
            .filter_map(|c| {
                let score = cosine(qv, c.vector.as_deref()?);
                (score >= SIMILARITY_THRESHOLD).then_some((score, *c))
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, c) in scored.into_iter().take(FUZZY_PER_QUERY) {
            push(&mut out, c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(src: &str, dst: &str, v: Option<Vec<f32>>) -> MemoryCandidate {
        MemoryCandidate {
            src: src.into(),
            dst: dst.into(),
            vector: v,
        }
    }

    fn q(text: &str, v: Option<Vec<f32>>) -> MemoryQuery {
        MemoryQuery {
            text: text.into(),
            vector: v,
        }
    }

    fn srcs(items: &[MemoryItem]) -> Vec<&str> {
        items.iter().map(|m| m.src.as_str()).collect()
    }

    #[test]
    fn cosine_of_identical_orthogonal_and_zero_vectors() {
        assert!((cosine(&[1.0, 2.0, 3.0], &[1.0, 2.0, 3.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 1.0]), 0.0);
        assert_eq!(
            cosine(&[1.0], &[1.0, 2.0]),
            0.0,
            "length mismatch is no match"
        );
    }

    #[test]
    fn exact_source_match_is_selected_without_vectors() {
        let out = select_memory(
            &[q("逃げろ！", None)],
            &[
                cand("逃げろ！", "도망쳐!", None),
                cand("別の台詞", "다른 대사", None),
            ],
        );
        assert_eq!(
            out,
            vec![MemoryItem {
                src: "逃げろ！".into(),
                dst: "도망쳐!".into()
            }]
        );
    }

    #[test]
    fn exact_match_ignores_surrounding_whitespace_and_latest_wins() {
        let out = select_memory(
            &[q(" えっ? ", None)],
            &[cand("えっ?", "엣?", None), cand("えっ?", "어?", None)],
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].dst, "어?", "the most recent pair wins");
    }

    #[test]
    fn fuzzy_match_needs_vectors_above_the_threshold() {
        let near = Some(vec![1.0, 0.1]);
        let far = Some(vec![0.0, 1.0]);
        let out = select_memory(
            &[q("今夜は帰さない", Some(vec![1.0, 0.0]))],
            &[
                cand("今夜は帰したくない", "오늘 밤은 보내고 싶지 않아", near),
                cand("全然違う話", "전혀 다른 이야기", far),
                cand("ベクトルなし", "벡터 없음", None),
            ],
        );
        assert_eq!(srcs(&out), vec!["今夜は帰したくない"]);
    }

    #[test]
    fn fuzzy_picks_at_most_two_best_per_query_and_skips_short_queries() {
        let q_vec = Some(vec![1.0, 0.0]);
        let cands = vec![
            cand("類似A", "유사A", Some(vec![1.0, 0.05])),
            cand("類似B", "유사B", Some(vec![1.0, 0.20])),
            cand("類似C", "유사C", Some(vec![1.0, 0.30])),
        ];
        let out = select_memory(&[q("長めの台詞です", q_vec.clone())], &cands);
        assert_eq!(
            srcs(&out),
            vec!["類似A", "類似B"],
            "best two, nearest first"
        );
        let short = select_memory(&[q("あ", q_vec)], &cands);
        assert!(
            short.is_empty(),
            "queries under MIN_FUZZY_CHARS never fuzzy-match"
        );
    }

    #[test]
    fn exact_matches_come_before_fuzzy_ones() {
        let out = select_memory(
            &[q("同じ台詞です", Some(vec![1.0, 0.0]))],
            &[
                cand("似た台詞です", "비슷한 대사", Some(vec![1.0, 0.01])),
                cand("同じ台詞です", "같은 대사", Some(vec![0.0, 1.0])),
            ],
        );
        assert_eq!(srcs(&out), vec!["同じ台詞です", "似た台詞です"]);
    }

    #[test]
    fn candidates_with_unusable_translations_are_skipped() {
        let out = select_memory(
            &[q("台詞です", None)],
            &[
                cand("台詞です", "", None),
                cand("台詞です", "だめ カナ", None),
            ],
        );
        assert!(
            out.is_empty(),
            "empty or kana-bearing translations are not references"
        );
    }

    #[test]
    fn selection_is_capped_at_the_prompt_limit() {
        let queries: Vec<MemoryQuery> = (0..20).map(|i| q(&format!("台詞{i}番"), None)).collect();
        let cands: Vec<MemoryCandidate> = (0..20)
            .map(|i| cand(&format!("台詞{i}番"), &format!("대사{i}"), None))
            .collect();
        let out = select_memory(&queries, &cands);
        assert_eq!(out.len(), crate::prompt::MEMORY_MAX_ITEMS);
    }

    #[test]
    fn no_candidates_or_no_queries_selects_nothing() {
        assert!(select_memory(&[], &[cand("a", "b", None)]).is_empty());
        assert!(select_memory(&[q("台詞です", None)], &[]).is_empty());
    }
}
