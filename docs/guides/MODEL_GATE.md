# MODEL_GATE — 번역 모델 후보 한 줄 게이트

모델 후보(Ollama 모델)를 고정 기준(36p 샘플, 콜드 실행)으로 한 줄 판정한다.
실행은 코디네이터가 수행하며, 빌더 워커는 Ollama를 직접 호출하지 않는다.

## 파일

- `scripts/model_gate.sh` — 게이트 실행 스크립트
- `scripts/model_gate_report.py` — run.log / translation.json 판독기
- `scripts/tests/test_model_gate_report.py` — 판독기 단위 테스트 (unittest, 합성 픽스처만 사용)

## 사용법

```bash
# 기본: ~/Downloads/山姫の実 好美 第3話 의 1~36p 전체를 콜드 실행
./scripts/model_gate.sh huihui_ai/Qwen3.8-abliterated:27b-q3_K

# 페이지 범위 제한
./scripts/model_gate.sh <모델> --from 1 --to 12

# 산출물 디렉터리 지정
./scripts/model_gate.sh <모델> --out data/outputs/model-gate-candidate-a
```

필수 인자: `<ollama-model>` 하나. `target/release/translate-jap` (없으면 `target/debug`) 바이너리가 미리 빌드되어 있어야 한다.

## 동작

1. 신규 임시 데이터 디렉터리(`TRANSLATE_JAP_DATA_DIR`)를 만든다 → 캐시/DB 없는 **콜드** 상태.
2. `TRANSLATE_JAP_MODELS_DIR=data/models` 로 로컬 ONNX 모델 경로를 고정한다.
3. `uptime` 시작 기록 → `/usr/bin/time -l translate-jap translate <샘플> --from N --to M --out <out> --force --json` → `uptime` 종료 기록. stdout/stderr 는 `<out>/run.log` 에 통합.
4. 번역 문서는 `<out>/translation.json` 에 기록된다(서버 기본 artifact).
5. `scripts/model_gate_report.py <out>/run.log <out>/translation.json --model <모델>` 을 호출해 판정 JSON 을 stdout 에 출력하고 종료 코드를 반환한다.

## 판정 기준

판독기 출력(한 줄 JSON):

```json
{"model": "...", "done": 29, "failed": 7, "untranslated_ratio": 0.0021, "pass": false}
```

- `done` / `failed`: 로그의 `batch finished ... done=... failed=...` 에서 파싱.
- **미번역 지역**: 번역문(`ko`)이 원문(`jp`)과 동일하거나, `ko` 의 가나(히라가나/카타카나) 비율이 0.5 이상인 지역. 미번역 비율 = 미번역 지역 수 / 전체 지역 수.
- **통과**: `failed == 0` **그리고** 미번역 비율 `< 0.02`.
- 종료 코드: `0` 통과 / `1` 불합격 / `2` 입력 오류(파일 없음·비어 있음·손상, `batch finished` 행 없음).
- 이슈 유형(`JapaneseRemains`, `ChineseMix`, `LatinRemains`, `NumberMismatch` 등)은 표준 에러에 `TYPE=n` 형태로 집계 출력된다.

### 실제 샘플 판정 예시

`data/outputs/opt-bench10-20261219-000904/run.log`(읽기 전용) 에 대해:

```json
{"model": "candidate-bench", "done": 29, "failed": 7, "untranslated_ratio": 0.0021, "pass": false}
```

`failed=7` 이므로 불합격(`pass: false`, 종료 코드 1). 미번역 비율은 0.21%로 임계 미만이지만, 검증 실패 페이지 7개가 판정을 갈랐다.

## 제한 사항 (소표본 스크리닝)

이 게이트는 **후보 모델을 걸러내는 1차 스크리닝**이며, 품질을 보증하지 않는다.

1. **소표본**: 36p 단일 장으로, 페이지 난이도(대사량, 글꼴, 인쇄 상태) 편향에 따라 오판(거짓 양성/음성)이 가능한다. 통과 모델이라도 다른 장에서 실패할 수 있다.
2. **미번역 비율 임계(0.02)와 가나 비율 임계(0.5)는 운영 합의치**이며, 데이터셋 특성에 따라 민감도가 바뀐다. 짧은 대사(한 글자)는 가나 비율 판정이 흔들릴 수 있다.
3. `failed==0` 조건이 강해, 한두 페이지의 일시적 검증 실패만으로 불합격된다(재시도/구제 로직이 이미 반영된 후의 결과).
4. 콜드 실행은 모델 로드 및 최초 추론 지연을 포함하므로 벽시계 시간이 후보 간 비교 기준이 될 수 있으나, 절대 성능 지표는 아니다.
5. `translation.json` 이 `TranslationDocument` 형태(`pages[].regions[].jp/ko`)가 아니면 종료 코드 2를 반환한다.

## 테스트

```bash
python3 -m unittest scripts.tests.test_model_gate_report -v
```

합성 로그/JSON 픽스처만 사용하며(`scripts/tests/`), 실제 `data/`, 모델 파일, 네트워크에 의존하지 않는다.
