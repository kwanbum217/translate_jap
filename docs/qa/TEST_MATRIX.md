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

## 4. render (`translate-jap-render`) — Builder-Render

| 요구사항 | 테스트 | 상태 |
|---|---|---|
| (빌더 보고 시 갱신) | | ⬜ |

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
| Render sample | `cargo run -p translate-jap-render --example render_sample` | ⬜ |
| Ollama 라이브 번역 테스트 | `cargo test -p translate-jap-llm -- --ignored --nocapture` | ⬜ |
| CLI health/models | `translate-jap health`, `translate-jap models` | ⬜ |
| 샘플 1~3페이지 번역 산출물 | `translate-jap translate ~/Downloads/山姫の実 好美 第3話 --to 3 --out ...` | ⬜ |
| 전체 36페이지 배치 + P50/P95 | 배치 스크립트, `docs/qa/` | ⬜ |
| UI E2E + Apple 디자인 체크리스트 | serve + 브라우저 리뷰, `docs/reviews/` | ⬜ |
