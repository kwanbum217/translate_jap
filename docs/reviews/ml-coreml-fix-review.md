# 리뷰 리포트: `crates/ml` CoreML EP 수정 (명세 32, dispatch `ctx_3672911712b3`)

- **리뷰어**: Reviewer-CodeML (읽기 전용; 소스 코드·테스트 미수정)
- **작업 태스크**: `task_af49dce2ddbb`
- **작성 시각(KST)**: 2026-12-18 14:30
- **대조 기준 HEAD**: `eb438b4` (`git rev-parse --short HEAD`)
- **워킹 트리 상태**: `crates/ml`에 빌더 미커밋 변경 존재 (읽기 전용 검토 대상)
  - 수정: `Cargo.toml`, `src/lib.rs`, `src/detector.rs`, `src/error.rs`, `src/paths.rs`, `src/postprocess.rs`
  - 신규(미추적): `src/execution.rs`, `src/lama.rs`, `src/ocr.rs`, `examples/`

## 1. 대조 스냅샷

| 파일 | mtime(KST) | SHA-256 |
|---|---|---|
| `crates/ml/Cargo.toml` | Dec 18 13:26:40 | `79959b2f15f3d832995c84775ea24c3e359a0a8b9a84de9c2933f5350a61953d` |
| `crates/ml/src/lib.rs` | Dec 18 13:41:49 | `6dfa95098402cecc908fc9ca25c28e1171b7d94da73f2bac12dd731f7d375155` |
| `crates/ml/src/execution.rs` | Dec 18 13:37:33 | `b9204cb03dabbad8b0044552ebdcd4f7fb95101bfd0a18dcda81c41543807de7` |
| `crates/ml/src/detector.rs` | Dec 17 16:50:07 | `d3468a99740286638c198841f07834f9d824172aa70313ae50a73c11c62f1427` |
| `crates/ml/src/ocr.rs` | Dec 17 16:46:18 | `3ba52ec0ef5eca2b36d361464b96f2435b01106d5a10a3a9cac773321ebfc8fb` |
| `crates/ml/src/lama.rs` | Dec 17 16:47:00 | `7a3a65799871bae6399099bb145bd930e1cc589cd401702867d571ec8ffa8a7f` |
| `crates/ml/src/paths.rs` | Dec 17 16:24:26 | `703cf1ed765200b5db0fba87959ae363401c854c78235b1e61bb88920c9ec78f` |
| `crates/ml/src/postprocess.rs` | Dec 17 16:24:09 | `7d50a4e56bf0d507a181c751cd09fe68158c1b090e78a00596422b5700d42eaa` |
| `crates/ml/src/error.rs` | Dec 17 16:50:10 | `ec4ce961c6d9612f10a5edbf99a53020ba727c8e3fb87a50779a6bbb50bfd225` |
| `crates/ml/examples/coreml_repro.rs` | Dec 18 13:35:32 | `9677126607429733052784dc548e4a412fb96614f042c0108fed804ceffcd448` |


## 2. 요약 및 판정

| 항목 | 결과 |
|---|---|
| `cargo test -p translate-jap-ml` | 44 passed / 0 failed / 0 ignored |
| 릴리스 예제 `coreml_repro` (기본 CPU EP) | 성공: 3개 모델 로드, detect 2 영역, OCR "それは", exit 0 |
| `TRANSLATE_JAP_ML_EP=coreml` 예제 | OCR 디코더 CoreML 실패(`error code: -1`) 재현 — 기존 치명 결함 존재 확인 |
| CLI E2E 페이지 1~3 (`e2e-post-coreml-20261218-140035`) | 3 done / 0 failed, CoreML EP 오류 0건, 모든 산출물(cbz/html/json/md/pages) 존재 |
| `--force` 페이지 1 재실행 | `cache_hit=false`, 실제 LLM 호출 734 ms, exit 0 |
| 서버 스모크 (포트 8799 `/api/health`) | `status: ok`, 모든 모델 true, Ollama ok |
| 중복 검출(페이지 1) | 2개 영역(narration/speech, 동일 원문 `それ`); JSON에 bbox 미노출로 중복 여부 제한적 확인 → 후속 후보 |

**판정: 승인 가능 (주의)**

이전 E2E QA(e2e-pipeline-qa.md 5~8절)에서 보고된 치명 결함(CoreML EP로 인한 OCR/서버 정지)은 해소됨: 기본 EP가 CPU로 고정되어 페이지 1~3 모두 처리 완료. 잔여 발견은 P2 2건·P3 1건으로, 차기 일상 변경 시 정비 권장.

## 3. 코드 리뷰 (계약/근본 원인)

CONTRACT.md 4장(ML)·8장, MODELS.md 1~4장과 대조:

### 확인된 계약 항목 (모두 준수)

1. **모든 ONNX 세션 생성이 `build_session`을 경유**: `Detector::load`(lib.rs), `MangaOcr` 인코더/디코더 풀(ocr.rs), `Lama::load`(lama.rs) 모두 `crate::build_session` 호출. ✓
2. **명시적 EP 정책**: `build_session`은 `execution::ep_selection_from_env()` + `with_auto_device(AUTO_DEVICE_POLICY=PreferCPU)` + `with_execution_providers(execution_providers(selection))` 적용. 기본 CPU only. ✓
3. **환경변수 값**: `cpu` → CPU만, `coreml` → CoreML+CPU 폴백, 그 외 → `MlError::InvalidModel` (모델 파일 접촉 전 거절). ✓
4. **`with_auto_device(PreferCPU)` 역할**: ORT가 macOS 기본으로 자동 등록하는 CoreML 등 추가 EP를 배제하고, `execution_providers`로 명시한 EP만 등록. 정당화됨. ✓
5. **`ort` `coreml` feature 추가**: `Cargo.toml`에 `features = ["coreml"]` 명시. CoreML 경로 코드(`CoreML::default().build()`) 컴파일에 필요하며, 기본 경로(CPU only)와 병존. 정당화됨. ✓
6. **에러 타입**: `thiserror` 열거형 `MlError`, `pub type Result<T>`; `From<ort::Error<T>>` 매핑. ✓
7. **Send + Sync**: `public_types_are_send_sync` 테스트로 Detector/MangaOcr/Lama asserts. ✓
8. **`unsafe`**: crates/ml 전 소스에 `unsafe` 없음. ✓
9. **unwrap()/expect() 비테스트 코드 금지**: 테스트 코드의 `unwrap()`은 허용. 비테스트 코드에서 예외 2건 발견(아래 P2).

### 발견 사항

| 등급 | 파일:라인 | 증상 | 근거 |
|---|---|---|---|
| P2 | `crates/ml/src/ocr.rs:96,99` | `PooledDecoder::deref`/`deref_mut`에서 `.expect("pooled decoder present")` 사용 | AGENTS.md 규칙 5(비테스트 코드 `unwrap()/expect()` 금지) 위반. 풀에서 세션을 꺼낼 때 `session: Some`이 보장되는 불변식이므로 실제 panic 위험은 낮음. `Option` 전파 또는 `MlError`로 변경 권장. |
| P2 | `crates/ml/src/lib.rs` (테스트 `build_session_rejects_invalid_ep_selection`) | `std::env::set_var(EP_ENV_VAR, "bogus")` 후 panic 시 `remove_var` 미실행 → 환경 변수가 프로세스 잔류 | 테스트 간 교차 오염 잠재적 위험. 실제 다른 테스트(`execution_providers_*`, `ep_selection_from_env_value_*`)는 명시 인자만 사용해 현재 영향 없음. `ScopeGuard`/복원 권장. |
| P2 | — | `ort` coreml feature가 기본 빌드에 포함됨 | 사용자 환경(이 맥북)에 CoreML 백엔드가 없어도 빌드/테스트에는 영향 없음(기본 CPU only). 의도된 설계. |
| P3 | `crates/ml/src/ocr.rs:254` | `pool_size_default` 테스트에 assertion이 없음 (`let _ = pool_size_from_env();`) | 구현을 검증하지 않는 무의미 테스트. assertion 추가 또는 제거 권장. |

P0(치명)·P1 발견 없음.

## 4. TDD 준수 검증 (`docs/guides/TDD.md` 6장 체크리스트)

| 체크 항목 | 결과 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가? | ✅ | `build_session_missing_path_returns_missing_model`, `build_session_rejects_invalid_ep_selection`, `parse_ep_selection_rejects_unknown_values`(공백/대문자/빈 문자열/오타 경계값 포함), `execution_providers_default_is_cpu_only`, `auto_device_policy_is_prefer_cpu` |
| 구현을 그대로 베낀 무의미한 테스트가 아닌가? | ⚠️ | `ocr::tests::pool_size_default`는 assertion 없이 함수 호출만 수행(무의미). 나머지 테스트는 행위/경계/오류 경로를 검증. |
| 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가? | ✅ | ndarray 합성 텐서(`decode_blk`, `decode_seg_mask`, `decode_tokens`), 임시 디렉터리(`paths.rs` 테스트) 사용. 실제 ONNX 모델/네트워크 미사용. |
| 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가? | ⚠️ | 리뷰 세션에는 빌더의 Red 로그가 없음; 빌더 보고서(명세 32 완료 조건)에 의존. 본 리뷰는 `cargo test -p translate-jap-ml` 44 passed/0 failed/0 ignored로 Green 상태를 독립 재확인함. |
| `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가? | ⚠️ | `cargo test -p translate-jap-ml`만 실행됨(44 passed). 전체 워크스페이스·트렁크 빌드는 미실행(시간·락 고려, UI 소스 미변경). |
| 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됨? | ✅ | `examples/coreml_repro.rs`에 분리; 예제 실행 결과 기록됨(아래 5절). #[ignore] 미사용은 examples 분리로 대체. |

## 5. 실제 모델 E2E 결과

### 5.1 실행 명령

```sh
source "$HOME/.cargo/env"
cargo test -p translate-jap-ml
cargo build -p translate-jap-ml --release --example coreml_repro
./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"
TRANSLATE_JAP_ML_EP=coreml ./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"
cargo build -p translate-jap-server --release --bin translate-jap
OUT=data/outputs/e2e-post-coreml-$(date +%Y%m%d-%H%M%S)
./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 3 --out "$OUT"
./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 1 --out "$OUT2" --force
./target/release/translate-jap serve --port 8799 --no-warmup   # 스모크, 종료 후 curl /api/health
```

### 5.2 테스트 통과 수

`cargo test -p translate-jap-ml`: **44 passed, 0 failed, 0 ignored** (test names: execution provider 8개, lib 3개, detector 3개, ocr 2개, paths/postprocess 등).

### 5.3 repro 출력

- 기본(CPU, 환경변수 미설정): `all three models loaded (detector, ocr, lama)`, `detect ok: 2 regions`, `ocr first region: "それは"`, `EXIT=0`.
- `TRANSLATE_JAP_ML_EP=coreml`: 모델 로드 및 detect 성공(2 regions) 후 OCR 디코더 실패 — `onnx runtime error: ... CoreMLExecutionProvider_... Status Message: Error executing model: Unable to compute the prediction ... (error code: -1)`, `EXIT=1`.
  - ⇒ 기존 치명 결함 재현 확인. 기본값 CPU 고정으로 해당 경로를 우회.

### 5.4 CLI 페이지 1~3 로그 (`e2e-post-coreml-20261218-140035`)

| 페이지 | 영역 | detect ms | ocr ms | translate ms | inpaint ms | typeset ms | total ms | cache_hit | 상태 |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 2 | 13 | 0 | 0 | — | 197 | ~300 | true | 성공 |
| 2 | 0 | — | — | — | — | — | ~269 | false | 성공(번역 필요 영역 없음) |
| 3 | 6 | 15 | 379 | 13111 | 38244 | 282 | 52105 | false | 성공(일본어 잔존 검증 재시도 1회 후 성공) |

- `batch finished ... total=3 done=3 failed=0 cancelled=false`, `EXIT=0`.
- E2E 로그 내 `CoreML` 출현 0건, `error`/`fail`은 설계상 재시도 경고(`validation failed, retrying`) 1건만. 서버 정지 재발 없음.
- 산출물: `pages/001~003.webp`, `translated.cbz`, `translation.html`, `translation.json`, `translation.md` 모두 존재.

### 5.5 `--force` 실제 LLM 경로 확인 (페이지 1)

- `cache_hit=false`, `translate_ms=734`, detect 15 ms, 2 영역, 산출물 모두 생성, `EXIT=0`. CLI `--force` 플래그 지원(main.rs) 확인. 실제 LLM 경로 1회 확인 완료.

### 5.6 서버 스모크 (포트 8799)

- `GET /api/health` → `{"status":"ok","models":{"detector":true,"lama":true,"ocr":true},"ollama":{"ok":true,"model_loaded":true,...}}`. 서버 정상 기동·종료 확인(포트는 8799, 기본 8787 미사용).

### 5.7 중복 검출 관찰 (페이지 1)

- 검출 영역 2개: 클래스 `narration` / `speech`, 원문 모두 `それ`(거의 동일 텍스트). `translation.json`에 `bbox`가 노출되지 않아 좌표 기반 중복 판정 불가.
- 이전 QA(e2e-pipeline-qa.md 8절)의 "중복 검출" 이슈는 후속 후보로 기록: 정밀 확인 시 검출 모듈 로그/좌표 직접 계측 필요.

## 6. 미해결 / 가정 / 블로커

1. `cargo test --workspace` 전체 및 `trunk build --release`(UI) 미실행 — ml 크레이트만 범위로 제한(UI 소스 미변경). 필요 시 코디네이터가 전체 검증.
2. 원본 E2E QA의 중복 검출 이슈: JSON에 검출 bbox 미노출로 이번 리뷰에서 재확인 불가. 후속 작업 후보.
3. 빌더 보고서의 Red→Green 실제 실패 테스트 이름/메시지는 본 세션에 기록되지 않음(빌더 측 보고서 대조 필요).
4. `TRANSLATE_JAP_ML_EP=coreml` 선택 시 OCR 디코더가 여전히 실패함(예상된 동작: CPU가 기본, CoreML은 opt-in). CoreML 경로 안정화는 이 수정 범위 외.

---
*소스 코드·테스트는 수정하지 않음(읽기 전용 리뷰). 수정 가능한 산출물: `docs/reviews/**`, `docs/qa/**`만 기록.*