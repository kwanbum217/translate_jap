# Builder-ML: 리뷰 P2/P3 정리 — 완료 보고

## 1. 구현 요약 (P2/P3 항목별)

P2-1 (`crates/ml/src/ocr.rs`): `PooledDecoder`의 `Deref`/`DerefMut` 구현에서
`self.session.as_ref().expect("pooled decoder present")` / `as_mut().expect("pooled decoder present")`
를 제거했다. `impl std::ops::Deref` / `impl std::ops::DerefMut` 블록을 삭제하고,
`impl PooledDecoder<'_>`에 `fn session_mut(&mut self) -> Result<&mut Session>` 를 추가했다.
세션이 없으면 `MlError::Inference("pooled decoder session missing")` 를 반환한다.
`recognize`의 greedy decode 루프에서는 `decoder.session_mut()?` 로 세션을 얻어
`session.run(inputs![...])` 로 입력/출력을 처리하도록 바꿨다. 토큰 루프, EOS 처리,
`decode_tokens` 등 추론 동작은 변경하지 않았다.

P2-2 (`crates/ml/src/lib.rs`): `build_session_rejects_invalid_ep_selection`
테스트가 `TRANSLATE_JAP_ML_EP`(execution::EP_ENV_VAR)를 bogus 로 설정한 뒤
panic 하더라도 원래 값(미설정 포함)으로 복원되도록, 테스트 전용 RAII guard
`EnvVarSetGuard`(set 시 이전 값 저장, Drop 시 이전 값 또는 unset 복원)를
도입했다. 가드 동작을 검증하는 단위 테스트 2건을 추가했다.

P3-1 (`crates/ml/src/ocr.rs`): assertion 없는 무의미 테스트
`pool_size_default`(`let _ = pool_size_from_env();`)를 제거했다.
환경변수 파싱을 순수 함수 `fn pool_size_from_value(value: Option<&str>) -> usize`
로 분리했다(현재 의미 유지: 미설정/공백/파싱 실패/0 → 기본값 4, 양의 정수 → 그 값).
`pool_size_from_env()` 는 이 헬퍼를 호출하도록 유지했다.

## 2. 테스트 매트릭스 (요구사항 ↔ 테스트 이름)

| 요구사항 | 테스트 이름 |
|---|---|
| P3-1 파이프 크기 파싱 순수 함수 (미설정/공백/파싱 실패/0 → 기본 4, 양의 정수 → 값) | `ocr::tests::pool_size_from_value_unset_defaults_to_default`, `ocr::tests::pool_size_from_value_accepts_positive_integer`, `ocr::tests::pool_size_from_value_trims_surrounding_whitespace`, `ocr::tests::pool_size_from_value_rejects_invalid_values_with_default` |
| P2-1 `PooledDecoder::session_mut` fallible 접근자 (세션 없으면 `MlError::Inference`) | `ocr::tests::pooled_decoder_session_mut_returns_error_when_session_missing` |
| P2-2 테스트 env 복원 (기존값 복원 / 미설정 복원) | `tests::env_var_set_guard_restores_previous_value_on_drop`, `tests::env_var_set_guard_restores_unset_variable_on_drop`, `tests::build_session_rejects_invalid_ep_selection`(EnvVarSetGuard 사용) |
| 비테스트 `unwrap()`/`expect()` 잔존 없음 | (정적 grep으로 확인, 3절 참조) |

제거된 무의미 테스트: `ocr::tests::pool_size_default`.

## 3. Red→Green 증거 (실제 실행 명령/결과)

Red 1 — 파이프 크기 파싱 순수 함수 (구현 전, 새 테스트 4건 추가 후):
실행 명령: `source "$HOME/.cargo/env" && cargo test -p translate-jap-ml`
실패 출력(컴파일 실패, 4 previous errors):
`error[E0425]: cannot find function `pool_size_from_value` in this scope`
(호출부: `pool_size_from_value_unset_defaults_to_default`, `pool_size_from_value_accepts_positive_integer`, `pool_size_from_value_trims_surrounding_whitespace`, `pool_size_from_value_rejects_invalid_values_with_default`)

Red 2 — `PooledDecoder::session_mut` 접근자 (구현 전, 테스트 추가 후):
실행 명령: `source "$HOME/.cargo/env" && cargo test -p translate-jap-ml`
실패 출력(컴파일 실패, 1 error):
`error[E0599]: no method named `session_mut` found for struct `ocr::PooledDecoder<'_>` in the current scope`
(위치: `crates/ml/src/ocr.rs:290`, 테스트 `ocr::tests::pooled_decoder_session_mut_returns_error_when_session_missing`)

Red 3 — 테스트 env guard (구현 전, `build_session_rejects_invalid_ep_selection` 을 guard 사용으로 교체 + guard 테스트 2건 추가 후):
실행 명령: `source "$HOME/.cargo/env" && cargo test -p translate-jap-ml`
실패 출력(컴파일 실패, 3 errors):
`error[E0433]: cannot find type `EnvVarSetGuard` in this scope`
(위치: `crates/ml/src/lib.rs:80`, `:96`, `:107`)

Green:
실행 명령: `source "$HOME/.cargo/env" && cargo test -p translate-jap-ml`
결과(3회 반복 확인): `test result: ok. 50 passed; 0 failed; 0 ignored; 0 measured`
(기준 Red 이전 44 passed; 신규 7건 추가, 무의미 테스트 1건 제거 → 50)

전체 워크스페이스:
실행 명령: `source "$HOME/.cargo/env" && cargo test --workspace`
결과: `7 + 39(+1 ignored) + 11 + 50 + 2 + 14 + 45 + 2 + 12 = 182 passed; 1 ignored; 0 failed`
(llm crate 의 live Ollama 테스트 `translate_jap_llm::tests::live_translate_short_lines` 가 기존부터 #[ignore])

정적 검증(비테스트 코드 기준):
- `grep -rn "unwrap()\|expect(" crates/ml/src` 결과, 모든 매칭(execution.rs 7건, lib.rs 2건, paths.rs 10건, detector.rs 1건, lama.rs 1건 = 21건)은 `#[cfg(test)] mod tests` 내부. 신규/수정 파일(`ocr.rs`, `lib.rs`)에는 잔존 0건.
- `grep -rn "unsafe" crates/ml/src` → 없음.

모델 의존 분리 E2E(examples/):
실행 명령: `source "$HOME/.cargo/env" && cargo build -p translate-jap-ml --release --example coreml_repro`
실행: `./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"`
결과: `all three models loaded (detector, ocr, lama)`, `detect ok: 2 regions`, `ocr first region: "それは"` (추론 동작 불변 확인)

## 4. 변경 파일 목록

- `crates/ml/src/ocr.rs`
- `crates/ml/src/lib.rs`

(그 외 파일 미변경: `crates/ml/Cargo.toml`, `crates/ml/src/detector.rs`, `crates/ml/src/error.rs`, `crates/ml/src/paths.rs`, `crates/ml/src/postprocess.rs`, `crates/ml/src/execution.rs`, `crates/ml/src/lama.rs` 는 작업 전 워킹 트리에 이미 존재한 빌더 미커밋 변경이며 본 작업에서 수정하지 않음.)

## 5. 미해결/가정/블로커

- 커밋은 코디네이저 담당(빌더는 git 명령 금지). 핵심 tier 이므로 Human-Approved 트레일러 필요.
- `ocr::tests::pooled_decoder_session_mut_returns_error_when_session_missing` 는 `PooledDecoder`를 session 없이 직접 구성해 접근자 계약(세션 없음 → `MlError::Inference`)만 검증한다. 세션 보유 경로의 런타임 검증은 모델 파일이 필요해 단위 테스트로 대체했다(모델 E2E 로 동작 불변 확인).
- env guard 테스트는 가상 환경변수(`TRANSLATE_JAP_TEST_ENV_GUARD_UNSET`, `TRANSLATE_JAP_TEST_ENV_GUARD_PREV`)를 사용해 다른 테스트와 오염시키지 않는다.
- 전체 워크스페이스 중 1건(위 llm live 테스트)은 기존 `#[ignore]` 상태를 유지했다.
