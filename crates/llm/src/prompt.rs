use aho_corasick::AhoCorasickBuilder;

use crate::{ChatMessage, GlossaryItem, PageInput, RegionInput, PROMPT_VERSION};

/// Fixed system prompt (byte-identical across calls).
///
/// Rules: professional Japanese manga translator, natural Korean (preserve tone/honorifics),
/// SFX as Korean onomatopoeia, glossary priority for proper nouns, JSON schema only output,
/// keep ids/count/order semantics, translation text only, no hanja/chinese/japanese kana mixed in,
/// no empty strings.
pub fn system_prompt() -> &'static str {
    // NOTE: This string is intentionally fixed. Do not add timestamps or dynamic content.
    "당신은 일본 만화를 한국어로 번역하는 전문 번역가입니다.\n\
\n\
규칙:\n\
- 각 항목의 jp를 자연스러운 한국어로 번역한다. 말투와 존댓말/반말을 원문에 맞게 유지한다.\n\
- 의성어·효과음(SFX)은 한국어 의성어로 자연스럽게 옮긴다.\n\
- 고유명사는 용어집이 있으면 용어집의 표기를 우선한다.\n\
- 출력은 반드시 JSON 객체 하나만 반환한다. 설명, 코드펜스, 서론, 주석을 절대 쓰지 않는다.\n\
- 입력의 id를 그대로 유지하고, 항목 개수를 늘리거나 빼거나 중복하지 않는다.\n\
- ko에는 번역문만 넣는다. 원문 일본어(히라가나/가타카나)를 남기지 않는다.\n\
- 한자/중국어 표기를 섞지 않는다. 빈 문자열을 반환하지 않는다.\n\
\n\
출력 형식(JSON): {\"translations\":[{\"id\":0,\"ko\":\"...\"}]}\n\
\n\
예시:\n\
입력: [{\"id\":0,\"class\":\"speech\",\"jp\":\"逃げろ！\"},{\"id\":1,\"class\":\"sfx\",\"jp\":\"ドキドキ\"}]\n\
출력: {\"translations\":[{\"id\":0,\"ko\":\"도망쳐!\"},{\"id\":1,\"ko\":\"두근두근\"}]}"
}

/// Build chat messages for a page translation request.
///
/// Message order: [system (fixed), user (variable)].
pub fn build_messages(input: &PageInput) -> Vec<ChatMessage> {
    let mut user = String::new();

    let matched = match_glossary(&input.glossary, &input_texts(input));
    if !matched.is_empty() {
        user.push_str("[용어집]\n");
        for item in &matched {
            user.push_str("- ");
            user.push_str(&item.src);
            user.push_str(" = ");
            user.push_str(&item.dst);
            user.push('\n');
        }
        user.push('\n');
    }

    if !input.previous.is_empty() {
        user.push_str("[이전 페이지 맥락]\n");
        // include only the last few lines for context (up to 4)
        let start = input.previous.len().saturating_sub(4);
        for line in &input.previous[start..] {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                user.push_str("- ");
                user.push_str(trimmed);
                user.push('\n');
            }
        }
        // If all were empty, remove the section header
        if user.ends_with("[이전 페이지 맥락]\n") {
            let new_len = user.len() - "[이전 페이지 맥락]\n".len();
            user.truncate(new_len);
        } else {
            user.push('\n');
        }
    }

    user.push_str("[현재 페이지]\n");
    let regions_json = serde_json::to_string(&regions_for_prompt(&input.regions))
        .unwrap_or_else(|_| "[]".to_string());
    user.push_str(&regions_json);
    user.push_str("\n\n위 항목을 id 그대로 한국어로 번역해 JSON으로만 응답하라.");

    vec![
        ChatMessage::system(system_prompt()),
        ChatMessage::user(user),
    ]
}

/// Build chat messages for a partial retranslation request.
///
/// Only the regions in `ids` are listed, so the prompt does not repeat the
/// source text of ids that already validated. `problem_lines` carries one
/// pre-formatted, concise fix hint per validation issue (for example
/// `id 8: "的请求......" 에 한자가 섞여 있다(문제 문자: 的, 请). ...`). The system
/// message is the same fixed prompt as a full-page request.
pub(crate) fn build_partial_messages(
    input: &PageInput,
    ids: &[i64],
    problem_lines: &[String],
) -> Vec<ChatMessage> {
    let mut user = String::from(
        "[부분 재번역]\n이미 검증된 항목은 다시 출력하지 말고, 아래 대상 id만 한국어로 다시 번역하라.\n\n[대상]\n",
    );
    let targets: Vec<PromptRegion<'_>> = input
        .regions
        .iter()
        .filter(|r| ids.contains(&r.id))
        .map(|r| PromptRegion {
            id: r.id,
            class: r.class.as_str(),
            jp: r.jp.as_str(),
        })
        .collect();
    user.push_str(&serde_json::to_string(&targets).unwrap_or_else(|_| "[]".to_string()));

    if !problem_lines.is_empty() {
        user.push_str("\n\n[이전 번역과 문제]\n");
        for line in problem_lines {
            user.push_str("- ");
            user.push_str(line);
            user.push('\n');
        }
    }

    user.push_str(
        "\n[규칙]\n- 위 대상 id만 포함한 {\"translations\":[{\"id\":0,\"ko\":\"...\"}]} JSON 객체 하나만 출력하라.\n- 가나/한자/중국어를 남기지 말고, 빈 번역을 쓰지 말고, 설명/코드펜스를 쓰지 마라.\n",
    );

    vec![
        ChatMessage::system(system_prompt()),
        ChatMessage::user(user),
    ]
}

#[derive(serde::Serialize)]
struct PromptRegion<'a> {
    id: i64,
    class: &'a str,
    jp: &'a str,
}

fn regions_for_prompt(regions: &[RegionInput]) -> Vec<PromptRegion<'_>> {
    regions
        .iter()
        .map(|r| PromptRegion {
            id: r.id,
            class: r.class.as_str(),
            jp: r.jp.as_str(),
        })
        .collect()
}

fn input_texts(input: &PageInput) -> Vec<String> {
    input.regions.iter().map(|r| r.jp.clone()).collect()
}

/// JSON schema for Ollama `format` field.
pub fn translation_json_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "translations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "ko": { "type": "string" }
                    },
                    "required": ["id", "ko"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["translations"],
        "additionalProperties": false
    })
}

/// Return glossary entries whose `src` appears in any of the texts.
/// Results are unique and sorted by `src` ascending.
pub fn match_glossary(glossary: &[GlossaryItem], texts: &[String]) -> Vec<GlossaryItem> {
    if glossary.is_empty() || texts.is_empty() {
        return Vec::new();
    }

    // Build automaton over glossary src strings.
    let patterns: Vec<&str> = glossary.iter().map(|g| g.src.as_str()).collect();
    let ac = match AhoCorasickBuilder::new().build(&patterns) {
        Ok(ac) => ac,
        Err(_) => {
            // Fallback: simple substring scan
            return match_glossary_fallback(glossary, texts);
        }
    };

    let mut matched: std::collections::BTreeMap<String, GlossaryItem> =
        std::collections::BTreeMap::new();
    for text in texts {
        for mat in ac.find_iter(text) {
            let idx = mat.pattern().as_usize();
            if let Some(item) = glossary.get(idx) {
                matched
                    .entry(item.src.clone())
                    .or_insert_with(|| item.clone());
            }
        }
    }
    matched.into_values().collect()
}

fn match_glossary_fallback(glossary: &[GlossaryItem], texts: &[String]) -> Vec<GlossaryItem> {
    let mut matched: std::collections::BTreeMap<String, GlossaryItem> =
        std::collections::BTreeMap::new();
    for item in glossary {
        if item.src.is_empty() {
            continue;
        }
        if texts.iter().any(|t| t.contains(&item.src)) {
            matched
                .entry(item.src.clone())
                .or_insert_with(|| item.clone());
        }
    }
    matched.into_values().collect()
}

/// Deterministic translation cache key.
///
/// Includes model, PROMPT_VERSION, system prompt hash, matched glossary,
/// previous context, and regions (id/jp/class). Independent of HashMap iteration order.
pub fn cache_key(model: &str, input: &PageInput) -> String {
    let matched = match_glossary(&input.glossary, &input_texts(input));

    // glossary hash: sorted by src (match_glossary already sorts), deterministic encoding
    let glossary_material = matched
        .iter()
        .map(|g| format!("{}\t{}", g.src, g.dst))
        .collect::<Vec<_>>()
        .join("\n");
    let glossary_hash = translate_jap_core::sha256_hex_str(&glossary_material);

    // context hash: previous lines joined deterministically
    let context_material = input.previous.join("\n");
    let context_hash = translate_jap_core::sha256_hex_str(&context_material);

    // jp_joined: stable per-region encoding including id and class
    let jp_joined = input
        .regions
        .iter()
        .map(|r| format!("{}\t{}\t{}", r.id, r.class, r.jp))
        .collect::<Vec<_>>()
        .join("\n");

    // include system prompt hash for full determinism
    let prompt_hash = translate_jap_core::sha256_hex_str(system_prompt());
    let prompt_version = format!("{}:{}", PROMPT_VERSION, prompt_hash);

    translate_jap_core::translation_cache_key(
        model,
        &prompt_version,
        &glossary_hash,
        &context_hash,
        &jp_joined,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input() -> PageInput {
        PageInput {
            regions: vec![
                RegionInput {
                    id: 0,
                    jp: "逃げろ！".into(),
                    class: "speech".into(),
                },
                RegionInput {
                    id: 1,
                    jp: "ドキドキ".into(),
                    class: "sfx".into(),
                },
            ],
            glossary: vec![GlossaryItem {
                src: "山姫".into(),
                dst: "산히메".into(),
            }],
            previous: vec!["이전 대사".into()],
        }
    }

    #[test]
    fn system_prompt_is_stable() {
        let a = system_prompt();
        let b = system_prompt();
        assert_eq!(a, b);
        assert!(a.contains("JSON"));
        assert!(a.contains("도망쳐!"));
    }

    #[test]
    fn build_messages_is_deterministic() {
        let input = sample_input();
        let a = build_messages(&input);
        let b = build_messages(&input);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].role, "system");
        assert_eq!(a[1].role, "user");
        assert_eq!(a[0].content, b[0].content);
        assert_eq!(a[1].content, b[1].content);
        assert!(a[1].content.contains("[현재 페이지]"));
        assert!(a[1]
            .content
            .contains("위 항목을 id 그대로 한국어로 번역해 JSON으로만 응답하라."));
    }

    #[test]
    fn schema_has_required_shape() {
        let s = translation_json_schema();
        assert_eq!(s["type"], "object");
        assert_eq!(s["properties"]["translations"]["type"], "array");
        assert_eq!(
            s["properties"]["translations"]["items"]["required"][0],
            "id"
        );
    }
}
