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

## 3. ml (`translate-jap-ml`) — Builder-ML ✅ (CoreML EP 수정 + 리뷰 P2/P3 정리 완료, 사용자 승인 커밋 `86d0c7e`)

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| ModelPaths 레이아웃/누락 보고(디렉터리 존재 시 OCR 파일 누락 포함) | `paths::tests::from_models_dir_layout`, `missing_reports_all_when_empty`, `missing_reports_ocr_files_when_dir_exists`, `missing_empty_when_all_present` | ✅ |
| Detector 출력 디코딩/클래스·임계값/마스크 임계값 | `detector::tests::blk_parsing_maps_classes_and_filters_conf`, `blk_parsing_maps_narration`, `seg_threshold_applies` | ✅ |
| group_and_order 병합/정렬/노이즈 경계/클래스 분리 | `postprocess::tests::group_and_order_empty_input`, `single_region_preserved`, `noise_boundary_12px`, `merges_overlapping_same_class`, `merges_stacked_lines`, `filters_noise`, `sorts_top_to_bottom_right_to_left`, `does_not_merge_different_classes` | ✅ |
| IoU/NMS/dilate_mask 경계 | `postprocess::tests::iou_disjoint_is_zero`, `iou_identical_is_one`, `nms_empty_and_single`, `nms_prefers_higher_confidence`, `nms_suppresses_overlap_same_class`, `nms_keeps_different_classes`, `dilate_mask_expands_pixels`, `dilate_mask_radius_zero_is_identity`, `dilate_mask_all_zero_stays_zero` | ✅ |
| MangaOcr 토큰 디코딩/풀 기본값 | `ocr::tests::decode_tokens_filters_specials`, `pool_size_default` | ✅ |
| Lama 타일/가중치/경계 | `lama::tests::tile_starts_cover_range`, `tile_starts_small_image`, `reflect_index_stays_in_bounds`, `weights_center_is_one` | ✅ |
| 공개 타입 `Send + Sync` | `tests::public_types_are_send_sync` | ✅ |
| EP 정책: 기본 CPU, `TRANSLATE_JAP_ML_EP=cpu|coreml` 파싱/공백/잘못된 값 거부, 프로바이더 목록, `PreferCPU` 정책 | `execution::tests::parse_ep_selection_cpu`, `parse_ep_selection_coreml`, `parse_ep_selection_trims_surrounding_whitespace`, `parse_ep_selection_rejects_unknown_values`, `ep_selection_from_env_value_none_defaults_to_cpu`, `ep_selection_from_env_value_cpu`, `ep_selection_from_env_value_coreml`, `ep_selection_from_env_value_rejects_unknown`, `execution_providers_default_is_cpu_only`, `execution_providers_coreml_includes_coreml_and_cpu`, `auto_device_policy_is_prefer_cpu` | ✅ |
| 세션 빌더 오류 경로(누락 모델/잘못된 EP 선택) | `tests::build_session_missing_path_returns_missing_model`, `tests::build_session_rejects_invalid_ep_selection` | ✅ |
| 실제 모델 CoreML EP 재현/복구(세 모델 적재 후 detect+recognize) | `examples/coreml_repro.rs` → `detect ok: 2 regions`, `ocr first region: "それは"` (Red: CoreML EP `error code: -1`) | 🔵 통과 |
| CLI 실제 번역 1페이지(CoreML 오류 0) | `translate-jap translate ... --from 1 --to 1` → `1 done, 0 failed`, EXIT=0, CoreML 로그 0건 | 🔵 통과 |
| CLI 1~3페이지 깨끗한 E2E + 코드/TDD 리뷰 | Reviewer-CodeML `33-reviewer-ml-coreml-fix` (`ctx_29f662abdc80`) → `docs/reviews/ml-coreml-fix-review.md`, `docs/qa/ml-coreml-fix-e2e.md` (P0/P1 0, P2 2·P3 1) | ✅ |
| P2-1 `PooledDecoder` fallible 접근자(비테스트 `expect()` 제거, 세션 없음 → `MlError::Inference`) | `ocr::tests::pooled_decoder_session_mut_returns_error_when_session_missing` | ✅ |
| P2-2 테스트 env RAII 복원(기존값/미설정 복원, panic 시에도 오염 방지) | `tests::env_var_set_guard_restores_previous_value_on_drop`, `tests::env_var_set_guard_restores_unset_variable_on_drop`, `tests::build_session_rejects_invalid_ep_selection` | ✅ |
| P3-1 풀 크기 파싱 순수 함수(미설정/유효값/공백/0·음수·비숫자 → 기본 4) + 무의미 테스트 제거 | `ocr::tests::pool_size_from_value_unset_defaults_to_default`, `pool_size_from_value_accepts_positive_integer`, `pool_size_from_value_trims_surrounding_whitespace`, `pool_size_from_value_rejects_invalid_values_with_default` | ✅ |
| 실제 모델 CoreML repro 동작 불변(수정 후) | `./target/release/examples/coreml_repro` → `detect ok: 2 regions`, `ocr first region: "それは"` (빌더 보고) | 🔵 통과 |
| 품질 벤치마크(10페이지 OCR CER·번역 루브릭·자동 위반) | Reviewer-Quality `35` → `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`: CER 0.000(19 정상표본), 적합성 3.9/5·유창성 3.85/5, 자동 위반 0, p8 LLM 검증 실패 | ✅ |
| 속도 벤치마크(36페이지 `--force`, P50/P95·피크 메모리) | Reviewer-Quality `35`: 26성공/10실패(LLM 검증 실패), P50 56.3s·P95 115.3s, 피크 RSS 1.94GiB, 인페인팅 ~70% | ✅ |
| 무료 번역엔진 vs LLM vs 하이브리드 비교 스파이크 | Reviewer-EngineSpike `36-reviewer-translation-engine-spike` 실행 중 | ⬜ |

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
| ML probe (01.webp: detect/OCR/LaMa) / CoreML repro | `cargo run -p translate-jap-ml --release --example probe`, `./target/release/examples/coreml_repro` | ✅ `detect 2 regions`, OCR `"それは"` (2026-12-18) |
| Render sample | `cargo run -p translate-jap-render --example render_sample` | ✅ `docs/qa/render-sample.png` |
| Ollama 라이브 번역 테스트 | `cargo test -p translate-jap-llm -- --ignored --nocapture` | ⬜ |
| CLI health/models | `translate-jap health`, `translate-jap models` | ✅ (e2e-pipeline-qa: models/health OK) |
| 샘플 1~3페이지 번역 산출물 | `translate-jap translate ~/Downloads/山姫の実 好美 第3話 --from 1 --to 3 --out data/outputs/e2e-post-coreml-20261218-140035` (+`--force` 1p) | ✅ 3 done/0 failed, CoreML 오류 0건, 산출물 완비, 실제 LLM 734ms/13111ms (`docs/qa/ml-coreml-fix-e2e.md`) |
| 서버 API 스모크 | `serve --port 8799 --no-warmup` + `/api/health` | ✅ `status: ok`, models 3종 true, Ollama ok (`docs/qa/ml-coreml-fix-e2e.md`) |
| 전체 36페이지 배치 + P50/P95 | `docs/reviews/optimization-e2e-review5.md` (콜드/웜1/웜2, fresh data dir) | ✅ 콜드 205.42s (6.93×, 35/1p 간헐) / **웜1 24.02s (59.3×)** / **웜2 9.60s (148×, 캐시 히트 31/31)**; inpaint ~24× 감소; 한자 잔존 0; 36/36 출력 |
| 같은 book 재실행 fast path | `translate_book_warm_run_fast_paths_every_rendered_page` (server lib) | ✅ 0.06s/36p, force/편집/파일누락/Failed 무효화 테스트 8종 |
| 번역 캐시 키 안정성(웜 50×) | `cache_key_ignores_previous_but_prompt_still_carries_it` 등 llm lib/mock | ✅ previous 제외·PROMPT_VERSION v2; 웜 캐시 히트 31/31 |
| 한자 검증 엄격성 | `detect_chinese_mix_any_hanja_is_mix`, `detect_chinese_mix_review4_residual_cases` 등 | ✅ 한자 1자 이상 거부; review4 잔존 6영역 소멸 |
| 깨진 문자 검증(`GarbledText`) | `rejects_byte_fallback_tokens_as_garbled_text`, `rejects_isolated_hangul_jamo_other_than_laughter_and_crying`, `allows_laughter_crying_jamo_and_plain_hangul`, `garbled_text_is_a_per_id_issue_with_display`, `garbled_text_hint_names_the_problem_and_fix` | ✅ llm 98 + mock 39; 36p 실측 바이트 토큰 0·고립 자모 0 |
| Ollama 전송 재시도 | `translate_page_retries_token_repeat_limit_with_higher_temperature`, `translate_page_gives_up_after_two_repeat_limit_retries`, `translate_page_does_not_retry_other_http_500`, `translate_page_retries_dropped_connection_with_same_temperature`, `translate_page_gives_up_after_two_connection_retries`, `translate_page_does_not_retry_connection_refused_forever` | ✅ 6종; 실모델 21p repeat-limit 중단 3회 중 2회 재시도 복구 |
| 번역 메모리(llm) | `memory_section_*`(4), `cache_key_ignores_memory`, `memory::tests`(9: cosine/정확 일치/퍼지/상한/불량 후보), `embed_*`(4, 목 서버 `/api/embed`) | ✅ llm lib 112 + mock 43 |
| 번역 메모리(server) | `memory_enabled_parses_the_env_value`, `memory_pairs_*`, `embedding_vectors_round_trip_*`, `build_memory_returns_exact_pairs_even_when_embeddings_fail`, `build_memory_is_empty_*` | ✅ server lib 98; 36p Qwen3.8 반복 대사 일관성 0.897→1.000 |
| 기본 모델 상수 | `default_ollama_model_is_qwen38_abliterated`(core), `contract_tests::defaults`(llm) | ✅ Qwen3.8 abliterated:27b-q3_K |
| OCR 정규화·기호 제외·tall split·마스크 스코프·렌더 fit | `normalize_ocr_text_*`, `symbol_only_ocr_text_is_not_translatable`, `split_tall_regions*`, `scope_mask_to_regions*`, layout 7종 | ✅ ml 102 / render 29 / server 98+ tests |
| UI E2E + Apple 디자인 체크리스트 | serve + 브라우저 리뷰, `docs/reviews/` | ⬜ |
