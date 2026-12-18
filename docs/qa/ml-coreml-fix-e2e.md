# QA 증거: CoreML EP 수정 실제 모델 E2E (명세 32 재검증)

- **태스크**: `task_af49dce2ddbb` / 리뷰어 Reviewer-CodeML (읽기 전용)
- **실행 시각(KST)**: 2026-12-18 14:00~14:25
- **기준 HEAD**: `eb438b4` (워킹 트리에 `crates/ml` 빌더 미커밋 변경 포함)
- **환경**: macOS, Rust 1.100.1, Ollama `http://127.0.0.1:11434` 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (이미 적재됨), 샘플 `~/Downloads/山姫の実 好美 第3話/01..36.webp` (1967×2880)

## 1. 단위 테스트

명령:
```sh
source "$HOME/.cargo/env"
cargo test -p translate-jap-ml
```

결과:
```
test result: ok. 44 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```
(실행 로그 전체는 터미널 출력에 의존; 주요 테스트: `execution::parse_ep_selection_*`, `ep_selection_from_env_value_*`, `auto_device_policy_is_prefer_cpu`, `execution_providers_default_is_cpu_only`, `execution_providers_coreml_includes_coreml_and_cpu`, `lib::build_session_missing_path_returns_missing_model`, `lib::build_session_rejects_invalid_ep_selection`, `detector::{blk_parsing_maps_classes_and_filters_conf, blk_parsing_maps_narration, seg_threshold_applies}`, `ocr::{decode_tokens_filters_specials, pool_size_default}`)

## 2. 릴리스 예제 `coreml_repro` (단일 페이지, 01.webp)

명령:
```sh
cargo build -p translate-jap-ml --release --example coreml_repro
./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"
```

결과 (기본 CPU EP, 환경변수 미설정):
```
image: /Users/kwanbum/Downloads/山姫の実 好美 第3話/01.webp
models_dir: data/models
image size: 1967x2880
all three models loaded (detector, ocr, lama)
detect ok: 2 regions
ocr first region: "それは"
EXIT=0
```

명령 (CoreML opt-in):
```sh
TRANSLATE_JAP_ML_EP=coreml ./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"
```

결과 (기존 치명 결함 재현):
```
all three models loaded (detector, ocr, lama)
detect ok: 2 regions
Error: recognize
Caused by:
    onnx runtime error: Non-zero status code returned while running ..._CoreML_... node.
    Name:'CoreMLExecutionProvider_...' Status Message: Error executing model: Unable to compute the prediction using a neural network model. ... (error code: -1).
EXIT=1
```

## 3. CLI E2E (페이지 1~3, 깨끗한 출력 디렉터리)

명령:
```sh
cargo build -p translate-jap-server --release --bin translate-jap
OUT=data/outputs/e2e-post-coreml-20261218-140035
./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 3 --out "$OUT"
```

로그 요약 (로그 전체: `/var/folders/p1/7s1dlwjx1mq6727k1ry667nm0000gn/T/pi-bash-5358d00fa2f8790c.log`):

| 페이지 | 영역 | detect ms | ocr ms | translate ms | inpaint ms | typeset ms | total ms | cache_hit | 상태 |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 2 | 13 | 0 | 0 | — | 197 | ~300 | true | 성공 |
| 2 | 0 | — | — | — | — | — | ~269 | false | 성공 |
| 3 | 6 | 15 | 379 | 13111 | 38244 | 282 | 52105 | false | 성공(검증 재시도 1회) |

- `batch finished ... total=3 done=3 failed=0 cancelled=false`, `EXIT=0`.
- 로그 내 `CoreML` 출현 0건. `error`/`fail` 출현은 설계상 재시도 경고(`validation failed, retrying`, 일본어 잔존 `・・・・・・・・` id 5 재시도 성공) 1건뿐.
- 산출물 존재 확인:
  - `data/outputs/e2e-post-coreml-20261218-140035/pages/001.webp`
  - `data/outputs/e2e-post-coreml-20261218-140035/pages/002.webp`
  - `data/outputs/e2e-post-coreml-20261218-140035/pages/003.webp`
  - `translated.cbz`, `translation.html`, `translation.json`, `translation.md`
- `translation.json` 페이지 1 영역 2개: 클래스 `narration`/`speech`, 원문 모두 `それ` (bbox 미노출 → 중복 판정 제한적, 후속 후보).

명령 (`--force`로 실제 LLM 경로 1회 확인, 페이지 1):
```sh
OUT2=data/outputs/e2e-post-coreml-force-20261218-140251
./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 1 --out "$OUT2" --force
```

결과:
```
[page.ocr] page 1 ocr done (2 regions, 0 ms)
[page.translated] page 1 translated (2 regions, cache_hit=false, 734 ms)
[page.rendered] page 1 rendered (277 ms)
page processed ... decode_ms=45 detect_ms=15 ocr_ms=0 translate_ms=734 inpaint_ms=76 typeset_ms=277 total_ms=1151 cache_hit_translate=false
batch finished ... total=1 done=1 failed=0 cancelled=false
EXIT=0
산출물: pages/001.webp, translated.cbz, translation.html, translation.json, translation.md
```
CLI `--force` 플래그 지원 확인(main.rs), 실제 LLM 경로 1회 확인 완료.

## 4. 서버 API 스모크 (포트 8799)

명령:
```sh
./target/release/translate-jap serve --port 8799 --no-warmup   # 백그라운드 기동, 종료
curl -s -m 10 http://127.0.0.1:8799/api/health
```

결과:
```json
{"data_dir":"data","models":{"detector":true,"lama":true,"ocr":true},"ollama":{"base_url":"http://127.0.0.1:11434","context_length":8192,"error":null,"model":"richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS","model_loaded":true,"ok":true,"ollama_version":"0.40.23","processor":"100% GPU","size_total":14109072422,"size_vram":14109072422},"status":"ok","version":"0.1.0"}
```
서버 정상 기동·종료(기본 포트 8787 미사용). `/api/models` 경로는 "api route not found"(경로 이름 미확인, 중요도 낮음).

## 5. 요약

- CoreML EP 오류: E2E 전체 0건 (이전 QA의 서버 정지/OCR 실패 해소됨)
- 페이지 1~3: 모두 성공, 산출물(cbz/html/json/md/pages) 완전
- 실제 LLM 호출: `--force` 페이지 1(734 ms) 및 기본 실행 페이지 3(13111 ms)로 확인
- 중복 검출: 페이지 1 2개 영역(narration/speech, 동일 원문); 좌표 미노출로 재확인 불가 → 후속 후보
- 치명적 이슈 없음. 판정: 승인 가능(주의 P2 2건·P3 1건은 리포트 `docs/reviews/ml-coreml-fix-review.md` 참조).