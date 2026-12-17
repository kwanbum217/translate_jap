# 테스트 매트릭스 (요구사항 → 테스트 추적)

TDD 원칙(`docs/guides/TDD.md`)에 따라 **CONTRACT/PLAN 요구사항별 테스트**를 추적한다.
빌더/리뷰어는 각 크레이트 완료 시 해당 절을 실제 테스트 이름/명령으로 갱신한다. 코디네이터가 최종 검증한다.

범례: ✅ 테스트 존재+통과 · 🟡 부분/보완 필요 · ⬜ 미작성 · 🔵 실제 모델/네트워크 필요(`#[ignore]`/examples/E2E)

## 1. core (`translate-jap-core`) — 코디네이터

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| SHA-256 알려진 벡터 | `hash::tests::sha256_known_vector` | ✅ |
| 캐시 키 결정성/민감도 | `hash::tests::cache_keys_are_stable_and_distinct` | ✅ |
| Ollama URL 정규화 | `config::tests::normalize_url_adds_scheme` | ✅ |
| 파생 경로(db/models/ocr/lama) | `config::tests::derivative_paths` | ✅ |
| BBox 연산/pad/clamp/union/intersects | `config::tests::bbox_helpers` | ✅ |
| enum 왕복, JobEvent JSON 태그 | `config::tests::status_roundtrip` | ✅ |

## 2. llm (`translate-jap-llm`) — Builder-LLM ✅

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| JSON 스키마 구조(translations 배열, id/ko, required/additionalProperties=false) | `contract_tests::translation_schema_shape`, `prompt::tests::schema_has_required_shape` | ✅ |
| `system_prompt` 바이트 결정성 + 규칙 포함 | `contract_tests::system_prompt_is_byte_identical_and_has_rules`, `prompt::tests::system_prompt_is_stable` | ✅ |
| `build_messages` 결정성/구조/빈 섹션 생략 | `contract_tests::build_messages_deterministic_and_shape`, `contract_tests::build_messages_omits_empty_sections`, `prompt::tests::build_messages_is_deterministic` | ✅ |
| `ChatMessage` 생성자/기본 옵션값 | `contract_tests::chat_message_constructors`, `contract_tests::defaults` | ✅ |
| `match_glossary` 매칭된 항목만·중복 제거·src 정렬·빈 케이스 | `contract_tests::match_glossary_returns_only_matched_unique_sorted`, `contract_tests::match_glossary_empty_cases` | ✅ |
| `cache_key` 결정성/민감도(모델·용어집·이전맥락·regions) | `contract_tests::cache_key_stable_and_sensitive` | ✅ |
| `validate_response` 정상(트림/정렬) | `contract_tests::validate_ok_and_trims_and_sorts` | ✅ |
| 코드펜스 JSON 허용 | `contract_tests::validate_accepts_fenced_json`, `validate::tests::extract_fenced_json`, `validate::tests::extract_plain_json` | ✅ |
| 잘못된 JSON/앞 설명 텍스트 거부 | `contract_tests::validate_rejects_invalid_json`, `contract_tests::validate_rejects_non_json_preface`, `validate::tests::reject_prefixed_text` | ✅ |
| id 누락/추가/중복 거부 | `contract_tests::validate_rejects_missing_id`, `validate_rejects_extra_id`, `validate_rejects_duplicate_id` | ✅ |
| 빈 번역 거부 | `contract_tests::validate_rejects_empty` | ✅ |
| 일본어 가나 잔존 거부 | `contract_tests::validate_rejects_japanese_kana_remains`, `validate::tests::detect_kana` | ✅ |
| 한자/중국어 혼입 비율 거부 | `contract_tests::validate_rejects_chinese_mix`, `validate::tests::detect_chinese_mix` | ✅ |
| 길이 제한(하한 80자 / jp-aware `max(80, jp*6)`) | `contract_tests::validate_rejects_too_long_floor`, `validate_jp_aware_length_uses_formula` | ✅ |
| 거부/설명 문장 거부 | `contract_tests::validate_rejects_refusal_or_explanation` | ✅ |
| URL 정규화 / processor 파싱 | `client::tests::normalize_url`, `client::tests::derive_processor_pct` | ✅ |
| 실제 Ollama 라이브 번역(3개 대사, `think:false`, 재시도 없음/attempts=1) | `contract_tests::live_translate_short_lines` (`--ignored`) — 실행 결과: `안녕!` / `도망쳐!` / `두근두근`, 81.5s | 🔵 통과 |

## 3. ml (`translate-jap-ml`) — Builder-ML

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| (빌더 보고 시 갱신) | | ⬜ |

## 4. render (`translate-jap-render`) — Builder-Render ✅

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| 기본 옵션 계약값(font 40, min 10, max 72, line 1.15, padding 4, color [20,20,20]) | `render_tests::render_options_default_matches_contract` | ✅ |
| 실제 한글 글리프 렌더 + bbox 밖 픽셀 불변 | `render_tests::render_real_korean_text_produces_dark_pixels_inside_bbox` | ✅ |
| 긴 문장 자동 폰트 크기 축소/줄바꿈으로 bbox 맞춤 | `render_tests::auto_fit_shrinks_long_text_to_fit_bbox` | ✅ |
| 명시 font_size 도 넘치면 축소 | `render_tests::explicit_font_size_shrinks_when_too_large` | ✅ |
| 빈 regions / 빈 ko 스킵 | `render_tests::empty_regions_and_empty_ko_are_skipped` | ✅ |
| 폰트 파일 없음 → `RenderError::Font` | `render_tests::missing_font_returns_font_error` | ✅ |
| thumbnail 비율 유지 + 확대 안 함 | `render_tests::thumbnail_preserves_ratio_and_only_downscales` | ✅ |
| WebP(lossless, RIFF/WEBP)·PNG 매직 바이트 | `render_tests::encode_webp_and_png_magic` | ✅ |
| CBZ 생성/재열기 항목명·바이트 일치 | `render_tests::export_cbz_roundtrip` | ✅ |
| CBZ 부모 디렉터리 자동 생성 | `render_tests::export_cbz_creates_parent_dirs` | ✅ |
| 마크다운/HTML 이스케이프 + 1-based 페이지 번호 + 이미지 경로 | `render_tests::document_markdown_and_html_escape_and_page_numbers` | ✅ |
| HTML 이스케이프 단위 / 마크다운 페이지 표기 단위 | `document::tests::html_escapes_content`, `document::tests::markdown_escapes_and_has_page` | ✅ |
| 실제 렌더 샘플(육안 확인: 3개 영역 정상, 작은 bbox 자동 축소) | `examples/render_sample.rs` → `docs/qa/render-sample.png` | ✅ |

## 5. server (`translate-jap-server`) — Builder-Server

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| (빌더 보고 시 갱신) | | ⬜ |

## 6. ui (`crates/ui`) — Builder-UI ✅ (정적/단위) / 서버 연동 E2E는 리뷰어

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| API 타입 역직렬화(PageDetail/BookDetail flatten, BBox 중첩, JobEvent 9종 type 태그) | `types::tests::page_detail_flatten_deserialize`, `book_detail_flatten_deserialize`, `job_event_parses_all_type_tags`, `job_event_serialize_uses_type_tag` | ✅ |
| 진행률 계산 경계(0/100%, done+failed, terminal 판정) | `types::tests::book_progress_percent_edges`, `job_progress_and_terminal_edges` | ✅ |
| 페이지 번역 상태/번역 존재 판정 | `types::tests::page_has_translated_variants` | ✅ |
| PATCH region 요청(None 생략)/translate 요청(0-based, 빈 요청 {}) | `types::tests::patch_region_request_skips_none_font_size`, `translate_request_zero_based_and_empty` | ✅ |
| RegionStyle extra(flatten) 보존 | `types::tests::region_style_keeps_extra_keys` | ✅ |
| BBox 픽셀→% 오버레이 스타일/역전/0 페이지 크기 안전 | `app::tests::region_box_style_maps_pixels_to_percent`, `region_box_style_clamps_inverted_box_to_zero_size`, `region_box_style_zero_page_size_does_not_panic` | ✅ |
| 1-based→0-based 페이지 입력 파싱/거부 | `app::tests::parse_page_input_converts_one_based_to_zero_based`, `parse_page_input_empty_means_none`, `parse_page_input_rejects_zero_negative_and_text`, `parse_page_range_full_partial_and_inverted` | ✅ |
| 해시 라우트 파싱(`#/`, `#/books/{id}?job=`, `#/glossary`) | `app::tests::parse_hash_library_variants`, `parse_hash_book_with_and_without_job`, `parse_hash_glossary`, `parse_hash_rejects_empty_and_nested_book_ids` | ✅ |
| 진행 로그 200줄 cap/순서/상태 라벨/용어집 필터 | `app::tests::push_log_is_capped_and_keeps_recent_lines`, `status_labels_cover_known_and_unknown`, `glossary_matches_*` | ✅ |
| 서버 `{error}` 메시지 표면화/빈 본문/절단 | `api::tests::error_message_extracts_server_error_field`, `error_message_empty_body_uses_status_only`, `error_message_plain_body_is_truncated_to_300_chars` | ✅ |
| 트렁크 릴리스 빌드 + wasm check | `cd crates/ui && trunk build --release` → `target/site/{index.html,style-*.css,*.js,*_bg.wasm}` | ✅ |
| Apple 디자인 토큰/금지 규칙 정적 점검(그라디언트·weight500 없음, box-shadow는 이미지에만) | 코디네이터 grep 점검 + 리뷰어 체크리스트 | 🟡 리뷰어 확인 |
| 서버 연동 브라우저 E2E | Reviewer-E2E | ⬜ |

## 7. 실제 모델 E2E / QA (리뷰어·코디네이터)

| 시나리오 | 실행 | 상태 |
|---|---|---|
| ML probe (01.webp: detect/OCR/LaMa) | `cargo run -p translate-jap-ml --release --example probe` | ⬜ |
| Render sample | `cargo run -p translate-jap-render --example render_sample` | ✅ `docs/qa/render-sample.png` |
| Ollama 라이브 번역 테스트 | `cargo test -p translate-jap-llm -- --ignored --nocapture` | ⬜ |
| CLI health/models | `translate-jap health`, `translate-jap models` | ⬜ |
| 샘플 1~3페이지 번역 산출물 | `translate-jap translate ~/Downloads/山姫の実 好美 第3話 --to 3 --out ...` | ⬜ |
| 전체 36페이지 배치 + P50/P95 | 배치 스크립트, `docs/qa/` | ⬜ |
| UI E2E + Apple 디자인 체크리스트 | serve + 브라우저 리뷰, `docs/reviews/` | ⬜ |
