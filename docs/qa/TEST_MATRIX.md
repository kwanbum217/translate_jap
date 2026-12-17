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

## 2. llm (`translate-jap-llm`) — Builder-LLM

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| (빌더 보고 시 갱신) | | ⬜ |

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

## 6. ui (`crates/ui`) — Builder-UI

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| (빌더 보고 시 갱신) | | ⬜ |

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
