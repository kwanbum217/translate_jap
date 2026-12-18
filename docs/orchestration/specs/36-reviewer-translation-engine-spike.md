# Worker: Reviewer-EngineSpike — 무료 번역엔진 vs LLM vs 하이브리드 비교 스파이크 (탐색, 읽기 전용 소스)

## Change tier
- **탐색**: 제품 코드·테스트는 수정하지 않고, 실제 모델 비교 실험과 리포트(`docs/reviews/translation-engine-spike.md`, `docs/qa/**`, `data/**`)만 남긴다. 머지 대상은 리포트/증빙이며, 채택 결정은 사용자 승인 후 별도 핵심 등급 작업으로 진행한다.

## Mission
`spec 35`에서 측정한 LLM 단독 기준선(10페이지)과 **동일한 OCR 입력·동일 페이지**로 다음을 비교 측정한다: (B) TranslateGemma 4B/12B 단독, (C) Qwen3 8B 단독, (D) 번역엔진 + Qwen4 LLM 검증자 하이브리드. 번역 품질(적합성/유창성 1~5, 자동 위반), 페이지당 지연, 피크 메모리, 라이선스 적합성을 수치로 제시하고 **채택 가능/불가 판정**을 내린다. **소스 코드·테스트는 수정하지 않는다.**

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 6장(LLM 검증 규칙), 7장(서버/파이프라인), 8장
- `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md` (spec 35 결과; 아직 없으면 `data/outputs/quality-bench-*`의 `translation.json` 사용)
- `docs/reviews/e2e-pipeline-qa.md`, `docs/qa/ml-coreml-fix-e2e.md`
- `docs/orchestration/specs/35-reviewer-quality-bench.md`

## Environment
- macOS, RAM 24GB, 디스크 여유 ~26GB. Qwen4-35B(27GB, IQ3_XXS)는 이미 Ollama에 존재.
- Ollama: `http://127.0.0.1:11434`. 샘플: `~/Downloads/山姫の実 好美 第3話/01.webp..10.webp` (1967×2880).
- **소스 수정 금지**. 허용 쓰기: `docs/reviews/**`, `docs/qa/**`, `data/**`. 새 디렉터리만 사용하고 기존 산출물 삭제 금지. git 상태 변경 금지(읽기 전용 status/diff/log만).
- Ollama 모델 다운로드는 허용하되 디스크 여유를 확인하며 순차 진행(아래 가이드). 실험 후 필요 시 `ollama rm <임시모델>`로 정리 가능(다른 모델은 삭제 금지: `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`, `bge-m3`, `gemma4:e2b`).
- 장시간 프로세스는 종료. 서버 사용 시 포트 8799, 종료 필수.

## 후보·라이선스 (사전 조사 결과)
| 후보 | Ollama 태그 예 | 라이선스 | 비고 |
|---|---|---|---|
| TranslateGemma 4B | `translategemma:4b-it-q4_K_M` (≈3~4GB) | Gemma license ✅ | 55개 언어(한·일 포함). 이미지+텍스트 입력 가능 |
| TranslateGemma 12B | `translategemma:12b-it-q4_K_M` (≈7~8GB) | Gemma license ✅ | 품질↑, 속도↓. 디스크 여유 확인 후 4B를 지우거나 순차 측정 |
| Qwen3 8B Instruct | `qwen3:8b` (≈5GB, q4) | Apache-2.0 ✅ | JSON/지시 준수 안정, 일본어→한국어 강점 |
| Hunyuan-MT-7B | GGUF만 존재 | ❌ 라이선스가 **한국/영국/EU 미적용** | **측정 대상에서 제외**, 리포트에 사유만 기록 |
| NLLB-200 600M | 별도 ONNX | CC-BY-NC-4.0 ⚠️ 비상업 | 선택: 시간이 남으면 참고 측정(비상업 한계 명시) |
| OPUS-MT | — | CC-BY-4.0 | 공식 ja→ko 없음 → 제외 |

## 측정 방법 (반드시 실제 실행)
### 0. 입력 데이터 확보
- spec 35 결과 디렉터리에서 10페이지의 OCR 원문(`jp`), 영역 클래스, 페이지 순서를 추출해 실험 입력 JSON으로 고정한다(`data/outputs/engine-spike-<ts>/input_pages.json`). OCR 결과는 재사용하고 엔진만 바꿔 비교한다.
- 기준선(A)은 spec 35의 LLM 단독 번역 결과를 그대로 사용한다(없으면 1~10페이지 `--force` 1회 실행 후 기록).

### 1. 단독 엔진 측정 (B, C)
- 각 엔진으로 **영역별 번역** 수행: `system`에 "일본어 만화 대사를 한국어로 번역, 설명 없이 번역문만" + 페이지 문맥(앞뒤 영역 텍스트)을 user 메시지에 포함. `temperature=0.2`, `stream=false`.
- 요청 1회당 지연(ms)과 페이지 합계, 실패/재시도/빈 응답 수, `ollama ps`로 적재 크기/프로세서(CPU/GPU) 기록.
- 품질: spec 35와 동일한 표본(최소 20영역)에서 적합성·유창성 1~5점을 매기고, 자동 검증 위반(가나 잔존, 한자/중국어 혼입, 빈 번역, 길이 초과, 거부/설명 문장, 용어집 위반) 건수를 센다. **평가자 편향을 줄이기 위해 평가 기준(5/3/1 예시)을 먼저 명시**하고, 평가는 기준선(A) 번역임을 숨긴 채(A/B/D 라벨 제거) 순서를 섞어 채점한다.

### 2. 하이브리드 시뮬레이션 (D)
- 1순위 엔진(TranslateGemma 4B 또는 12B 중 품질 좋은 쪽; 시간 되면 둘 다) 결과에 **결정론적 플래그 규칙** 적용: 가나 잔존, 한자/중국어 혼입, 빈 번역, 원문 대비 길이비율(<0.3 또는 >2.5), 거부/설명 문장, 용어집 위반.
- 플래그된 영역만 Qwen4-35B 검증자에게 전달: 입력 = 페이지의 모든 대사(JP+현재 KO 후보) + 검증 지시, 출력 = `{"idx":..,"verdict":"accept|fix|retranslate","ko":"..."}` JSON. 검증자 호출 지연과 호출 수/영역 수를 기록.
- 검증 후 최종 품질을 1과 같은 루브릭으로 채점(`accept` 통과 영역 + `fix/retranslate` 결과 포함). 플래그→수정 비율, 검증자가 실제로 바꾼 건수, 개선/악화 건수를 표로 남긴다.
- 폴백: `retranslate` 또는 검증 실패 영역은 기존 LLM 페이지 번역과 동일한 경로로 재번역하는 비용/건수를 추정 기록.

### 3. 메모리/동시 적재
- 24GB RAM 환경에서 엔진과 27GB Qwen4를 동시에 적재하지 않는 순서(엔진 페이즈 → `keep_alive:0` 언로드 → 검증자 페이즈)를 가정하고, 각 페이즈 종료 후 `ollama ps`로 언로드 확인. 가능하면 실제 하이브리드 1페이지에서 피크 RSS/`ollama ps` 크기를 기록.

### 4. 판정 기준 (Go/No-Go)
- **Go(하이브리드 채택 후보)**: 평균 품질(적합성+유창성 평균)이 LLM 단독 대비 **-0.3 이내**, 자동 위반 건수 **증가 0**, 10페이지 총 지연이 LLM 단독 대비 **2배 이상 빠름**(또는 LLM 호출 수 50% 이상 감소).
- **No-Go**: 위 기준 미달 또는 라이선스/메모리 문제 → LLM 단독 유지 권고.
- 소수 표본(10페이지/20영역)의 한계와 주관 평가 한계를 명시한다.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트를 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리되어 있고 실행 결과가 기록됐는가?
이 작업은 소스 변경이 없는 비교 측정이므로, 기존 테스트 통과 여부와 실제 모델 E2E 증거를 확인·기록하는 데 목적이 있다. 소스 코드·테스트는 수정하지 않는다.

## Output
- `docs/reviews/translation-engine-spike.md` (한국어):
  - 대조 스냅샷(HEAD 해시, 대상 파일 mtime, 작성 시각 KST), 실행 명령 전문, 환경(모델/태그/양자화/캐시 상태/디스크)
  - 엔진별 표: 품질(적합성/유창성 평균·영역별 점수), 자동 위반, 페이지/영역 지연(P50/P95/평균), 호출 수, 피크 메모리
  - 하이브리드(D) 표: 플래그 수/수정 수/최종 품질/LLM 호출 수/지연/폴백 추정
  - 원문↔A/B/C/D 번역 대조표(최소 20영역) — 평가 기준(루브릭) 명시
  - 라이선스 검토 표(도입 가능/불가 사유)
  - Go/No-Go 판정과 근거, 한계, 후속 제안(채택 시 필요한 계약/설정/캐시 키 변경 범위)
- 원시 데이터: `docs/qa/translation-engine-spike-data.md`, `data/outputs/engine-spike-<ts>/**`
- 완료 보고(`orca orchestration send --type status`)에 실행 명령, 핵심 수치(품질 평균, 위반 수, 지연, 메모리, LLM 호출 감소율), 판정, 산출물 경로, 스냅샷을 포함해 턴을 종료한다.
