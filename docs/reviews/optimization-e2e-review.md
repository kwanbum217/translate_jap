# 최적화 웨이브 적용 후 36페이지 실측 E2E 리뷰 (속도·품질·출력 완결성)

**Change tier: 탐색** — 제품 코드·테스트 수정 없음. 실제 모델/CLI 실행 결과와 품질·성능 측정 리포트만 작성. 사람 승인 전 커밋 금지.

## 0. 결론 요약

| 항목 | 기준선 (`speed-bench-20261218-155740`) | 이번 런 (`opt-bench-20261218-180923`) | 판정 |
|---|---|---|---|
| 총 벽시계 | 23.7분 (1,423.8s) | **250.5s (4분 10.5초)** | **5.7배 빠름** ✅ |
| 성공/실패 | 26 / 10 | **29 / 7** | 실패 3건 감소 ✅ |
| inpaint 합계 | 1,215.1s | **39.6s** | **30.7배 감소** ✅ |
| translate 합계 | 176.2s | 233.9s | 0.75배(33% 증가) ⚠️ |
| 출력 페이지 수 | 26 (실패 페이지 누락) | **36/36** | 완결성 회복 ✅ |
| 이전 실패 10페이지 | 10 실패 | 5 해결 / 5 잔존 (+신규 2) | 부분 개선 ⚠️ |
| p1 중복 검출 | 2건('그것은' 2회) | **1건** | 해결 ✅ |
| p3 세로 열 병합 | 병합 잡음 | **여전히 병합 잡음** | 미해결 ❌ |
| 워크스페이스 테스트 | 182 passed | **249 passed / 0 failed / 2 ignored** | ✅ |
| 시각 품질 | 미확인 | **다수 결함 확인**(마스크-영역 불일치, 빈 말풍선) | ❌ P0 후보 |

**핵심:** 인페인팅 병목은 제거됐고(coarse 512 단일 추론, 페이지당 ~1.4s) 벽시계는 5.7배 단축됐다. 그러나 ①번역(LLM)이 새 병목(합계의 82%)이고 ②검증 실패 7페이지는 여전히 원본 폴백이며 ③**검출 마스크가 최종 영역 목록보다 훨씬 넓어, 지워진 일본어가 한국어로 대체되지 않는 페이지 손실**이 p1·p3·p33에서 육안 확인됐다.

## 1. 대조 스냅샷

- 작성 시각: 2026-12-18 18:16 KST (`date`: Fri Dec 18 18:08:41 KST 2026, 런 종료 18:13:34)
- `git rev-parse HEAD`: **`ec7c7fe6f239202b867a0a80e5eec2a60a5a3baf`**
- **검증 대상은 커밋 HEAD가 아니라 현재 워킹 트리**다. 아래 소스가 미커밋 상태(`git status --short`):
  `crates/llm/src/{client,lib,validate}.rs`, `crates/llm/tests/llm_http_mock.rs`,
  `crates/ml/src/{execution,lama,lib,postprocess}.rs`, `crates/server/src/{main,pipeline}.rs`,
  `docs/orchestration/README.md` (+ 미추적 `crates/ml/examples/lama_bench.rs`, 영수증 `.err/.json`).
- `git diff --stat` (추적 파일):
  `crates/llm/src/client.rs 114+`, `lib.rs 9`, `validate.rs 250+`, `llm_http_mock.rs 2`,
  `crates/ml/src/execution.rs 48`, `lama.rs 1073+`, `lib.rs 31`, `postprocess.rs 144`,
  `crates/server/src/main.rs 421+`, `pipeline.rs 546+`, `docs/orchestration/README.md 3`
  → **11 files changed, 2312 insertions(+), 329 deletions(-)**.
- 대상 입력: `~/Downloads/山姫の実 好美 第3話/01..36.webp` (36페이지, 페이지별 1967~1980×2880).
- 기준선: `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`, `data/outputs/speed-bench-20261218-155740/`.

## 2. 실행 명령 전문과 환경

### 2.1 환경
- 하드웨어: Apple M4 Pro, 메모리 24 GiB (`hw.memsize=25769803776`), macOS 27.3 (Darwin 27.3.0).
- Ollama 0.40.24, 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (`OLLAMA_HOST=0.0.0.0` → `AppConfig::normalize_ollama_url` 보정).
- ONNX EP: CPU(기본). `TRANSLATE_JAP_ML_EP`/`TRANSLATE_JAP_LAMA_EP` 미설정. LaMa 모드 기본 `coarse`.
- 실행 전 `/api/ps`는 비어 있었다(모델 미적재). 첫 페이지 total 11.1s로 모델 로드/첫 호출 오버헤드가 일부 포함될 수 있다. 단, 포트 8799에 기존 `translate-jap serve` 프로세스가 떠 있어(이번 런 시작 전부터 존재, 내가 띄운 것 아님) Ollama 워밍 상태가 일부 영향을 줄 수 있다.

### 2.2 콜드 캐시 E2E
새 데이터 디렉터리로 이전 clean/translate/render/DB 캐시 재사용을 차단했다(모델만 기존 경로 재사용).

```bash
TS=20261218-180923
D=data/outputs/opt-bench-$TS
TRANSLATE_JAP_DATA_DIR="$D/data" \
TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" \
RUST_LOG=info \
/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$D/out" --force --json > "$D/run.log" 2>&1
# exit code 2 (실패 7페이지) → /tmp/optbench/e2e.exit
```

### 2.3 테스트·빌드
```bash
cargo test --workspace
cargo build -p translate-jap-server --release --bin translate-jap
```
- `cargo test --workspace`: **249 passed / 0 failed / 2 ignored** (14개 테스트 바이너리 합계, exit 0).
  무시 2건: `contract_tests::live_translate_short_lines` (실제 Ollama), `pipeline::tests::process_page_overlapped_success_renders_done_with_clean_and_translation` (로컬 폰트 asset 필요).
- 릴리스 빌드: `Finished release profile in 9.40s`, 경고/에러 0.

## 3. 36페이지 E2E 결과

### 3.1 요약 (원시 `summary` JSON 마지막 줄)
`{"total":36,"done":29,"failed":7,"cancelled":false,...}` · exit code **2** · 번역 캐시 히트 0(miss 29, 전 페이지 `cache_hit_translate=false`) · 취소 없음.
- 런 시작 로그 18:09:24 KST, 종료 18:13:34. `/usr/bin/time -l`: **`250.50 real 300.93 user 110.64 sys`**.
- 메모리: `maximum resident set size 2,806,054,912` (~2.61 GiB), `peak memory footprint 5,284,205,680` (~4.92 GiB). 기준선(2.08GB/3.53GB)보다 증가 — 중첩 파이프라인(2페이지 in-flight)과 전면 512 텐서 영향으로 추정.

### 3.2 단계별 집계 (성공 29페이지, ms)

| 항목 | 합계 | P50 | P95 | 최대 | 기준선 합계 | 배율(기준선/이번) |
|---|---|---|---|---|---|---|
| decode | 2,296 | 86 | 123 | 132 | 2,000 | 0.9배 |
| detect | 19,100 | 651 | 806 | 927 | 13,000 | 0.7배 |
| ocr | 20,576 | 697 | 1,806 | 2,276 | 13,200 | 0.6배 |
| translate | 233,900 | 5,409 | 41,551 | 44,924 | 176,200 | 0.8배 |
| **inpaint** | **39,646** | **1,399** | **1,956** | **2,076** | **1,215,100** | **30.7배** |
| typeset | 4,604 | 134 | 349 | 385 | 4,300 | 0.9배 |
| total(페이지 합) | 285,132 | 7,335 | 43,108 | 46,754 | 1,423,800 | 5.0배 |

- 기준선은 성공 26페이지, 이번은 29페이지 합계라 합계 배율은 근사치다. P50/P95/최대는 이번 런의 29페이지 분포다.
- **중첩 실행 때문에 합계 ≠ 벽시계**다: translate와 inpaint가 동시에 돌고(파이프라인 window 2), 페이지 합 285.1s > 벽시계 250.5s. 로그에서도 `page 2 rendered`가 `page 1 rendered`보다 먼저 찍힌다.
- inpaint는 36페이지 모두 실제 추론됐다(36개 clean PNG 생성, 페이지당 1.3~2.1s). 이는 coarse 단일 512 추론 1회와 일치한다(MODELS.md 4장: ~1.1s).
- decode/detect/ocr는 기준선보다 합계가 약간 늘었지만 페이지 수(26→29)·검출 후처리(dedupe/merge 강화) 차이로 설명 가능하며, 병목은 아니다.

### 3.3 실패·폴백·출력 완결성

- `[page.failed]` 7건 (1-based): **15, 18, 19, 20, 23, 25, 26** — 모두 `llm error: translation validation failed after 2 attempt(s)`.
- 검증 재시도 총 11회, 그중 4페이지는 재시도 성공, 7페이지 최종 실패. 실패 사유(로그 `after retry` 집계, 중첩 페이지로 페이지별 귀속은 불확실): **ChineseMix 4, InvalidJson 2, JapaneseRemains 1**.
- 출력 완결성:

| 산출물 | 기대 | 실측 | 판정 |
|---|---|---|---|
| `out/pages/*.webp` | 36 (001~036) | **36** | ✅ |
| 실패 페이지 내용 | 원본 폴백 | 15·18·25·26 원본과 평균절대차 **0.0** (픽셀 동일) | ✅ |
| `translated.cbz` | 36 페이지 | **39 엔트리 = 36 webp(001~036) + translation.md/html/json** | ✅ |
| `translation.json` | 36페이지/순서 | **36페이지, page_number 1..36 순서** (실패 페이지는 영역 jp만 있고 ko 빈 문자열) | ✅ |
| `translation.md` / `.html` | 36페이지 | `## Page` 36개 / `<section>` 36개 | ✅ |
| exit code | 실패>0이면 2 | **2** | ✅ |

이번 변경의 "실패 페이지 원본 폴백"은 의도대로 동작한다(기준선에서는 pages/008.webp 누락).

## 4. 품질 검증

### 4.1 이전에 실패했던 10페이지
기준선 실패: 6, 9, 14, 17, 18, 19, 20, 23, 26, 30.

| 페이지 | 이번 상태 |
|---|---|
| 6, 9, 14, 17, 30 | **번역 성공**(영역별 ko 존재) |
| 18, 19, 20, 23, 26 | 여전히 실패(ko 전부 빈 값, 원본 폴백) |
| 신규 실패 | 15, 25 |

잔존 검증 유형은 ChineseMix(주), InvalidJson, JapaneseRemains 순. 기준선 10건 → 7건으로 줄었지만 5건은 그대로이고 2건은 새로 실패해 완전 해결은 아니다.

### 4.2 p1 (표지)
- **중복 검출 해결**: 기준선 영역 2개('それは' ×2, 둘 다 '그것은') → 이번 1개. 중복 제거 로직 효과 확인.
- 그러나 그 1개는 장식용 주황/노랑 막대 위를 가리키는 오검출이고, 세로 '그것은'이 막대 위에 검게 렌더된다(`docs/qa/opt-e2e-p001-ko.png`, 원본 대비 crop 확인).
- 더 심각한 점: 마스크는 표지 제목 '山姫の実'과 하단 '好美 第3話'까지 지웠지만 영역 목록에는 1개만 있어 한국어 대체가 없다. 결과적으로 제목이 흐릿하게 인페인팅된 빈 공간으로 남는다(내용 손실).

### 4.3 p3 (3페이지)
- 영역 6개. r0 원문이 기준선 'それは、' → 이번 '「あの、あの人は、'로 달라졌고 ko는 '그, 그 사람은,'.
- **세로 열 병합은 미해결**: r2 `'俺は彼女になってもこのないので、無茶だったけど......はあれだけど............はあれはこれはあれだけど'`, r3 `'母はいつも隣に最近越して来た子どもたちの元へ通い続けている気がする...'` 는 기준선과 같은 병합 잡음이다. 43r3의 tall 세로 열 분리 수정에도 불구하고 이 페이지는 여러 말뭉치가 한 영역에 섞여 OCR 원문이 오염돼 있다.
- 육안(`docs/qa/opt-e2e-p003-ko.png`): 다수 말풍선이 지워진 채 빈 흰 박스로 남고, 일부 한국어는 말풍선 밖 그림 위로 삐져나온다. 읽을 수 있는 번역도 있으나 페이지 완성도는 낮다.

### 4.4 p33 (33페이지, 작가의 말)
- 영역 1개: '33' → '33'(숫자 그대로). 그러나 마스크는 페이지 전체 작가의 말을 덮어 인페인팅했다.
- 육안(`docs/qa/opt-e2e-p033-ko.png`): 본문 전체가 지워지고 서명 일부만 남았으며 한국어 대체 텍스트가 전혀 없다. **심각한 내용 손실**.
- 정량 근거: detect 캐시 36페이지 비교에서 영역 bbox 면적 대비 마스크 면적이 크게 벌어지는 페이지가 존재. 최악 예: 마스크 1,251,120px 인데 영역 bbox 합 3,821px(영역 1개), 마스크 869,879px인데 영역 0개인 페이지. 중앙값은 마스크 478,062px / bbox 467,639px지만 꼬리가 위와 같다.

### 4.5 coarse 인페인팅 품질
- 페이지당 1.3~2.1s(중앙 1.4s)로 실제 추론됐고, 큰 마스크 영역(p1 제목, p33 본문)에서는 흰/회색 블러와 윤곽 잔상이 눈에 띈다. 작은 말풍선은 상대적으로 양호하다. coarse는 "마스크 내부 텍스처가 부드러워지는" 알려진 트레이드오프(MODELS.md 4장)와 일치하며, 큰 마스크에서는 내용 손실이 더 두드러진다.

## 5. TDD 준수 검증 (`docs/guides/TDD.md` 6장 체크리스트)

| 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러 경로/경계값 대응 테스트 | ✅ | `crates/llm`: `correction_message_*` 6개, `extract_json_*` 경계 10여 개, `detect_kana_excludes_symbols`, `detect_chinese_mix_regression_from_logs`. `crates/ml`: `plan_*` 경계(빈 마스크·코너·큰 클러스터), `inpaint_rejects_*`, `coarse_inpaint_*`, `windowed_inpaint_*`, `group_and_order_*`(세로 열 분리·cross-class dedupe·tie-break). `crates/server`: `overlap_stages_runs_both_futures_concurrently`(배리어로 순차 실행 시 데드락), 실패 페이지 폴백. |
| 구현을 베낀 무의미한 테스트 아님 | ✅ | 배리어/타임아웃, 8-연결 마스크 커버리지 단언, 결정적 tie-break, 에러 전파 등 행위·불변식 단언. `#[ignore]`의 로컬 폰트 테스트는 분리되어 있음. |
| 모델·네트워크·실제 `data/` 비의존 | ✅ | 유닛 테스트는 `std::env::temp_dir()` 기반 `unique_dir`, 가짜 infer 클로저(`red_tile`), `tests/common::spawn_mock`(HTTP mock). 실제 Ollama 테스트는 `#[ignore]`, 모델 벤치는 `examples/lama_bench.rs`로 분리. |
| 빌더 보고에 Red→Green 증거 | ⚠️ 부분 | `docs/orchestration/README.md`에 41(Red 9 로직 + mock 1, 최종 58 passed/1 ignored), 42(실측 windowed vs coarse), 43r3(Red 3건 → Green, 88 passed), 39r3(서버 52+5+12 passed)가 기록됨. 단 이번 리뷰는 워커 영수증 원문이 아닌 README 요약으로 확인했고, 38/39/41/42/43의 테스트 매트릭스 전문은 대조하지 못했다. |
| `cargo test --workspace` 통과 | ✅ | **249 passed / 0 failed / 2 ignored** (직접 실행, /tmp/optbench/workspace-test.log). UI는 이번 변경 범위가 아니어서 `trunk build`는 미실행. |
| 실제 모델/네트워크 E2E 분리·결과 기록 | ✅ | `#[ignore] live_translate_short_lines`(Ollama), `examples/lama_bench.rs`, 그리고 이번 36p 실측 E2E(이 문서)로 기록. |

## 6. 잔여 병목과 후속 제안

1. **LLM 번역이 새 병목**: translate 합계 233.9s가 페이지 합의 82%, 중앙 5.4s, 최대 44.9s. 인페인팅이 1.4s로 줄어 이제 LLM 지연이 벽시계를 지배한다. 프롬프트/출력 토큰 축소, 재시도 비용(실패 페이지는 2회 호출) 감소가 다음 목표.
2. **검증 실패 잔존(7p)**: ChineseMix 4, InvalidJson 2, JapaneseRemains 1. 교정 메시지·JSON 복구가 일부 효과(11회 재시도 중 4회 회복)를 냈지만, 한자 혼입과 JSON 미검출은 여전히 페이지를 잃게 한다.
3. **[P0 후보] 마스크-영역 불일치**: 인페인팅 마스크는 검출 원본 마스크 전체를 쓰는데, 최종 렌더는 group/dedupe 후 영역만 그린다. 그 결과 지워진 글자가 대체되지 않는 페이지 손실(p1·p33, p3 말풍선)이 발생한다. 마스크를 최종 영역 기준으로 재구성하거나, 마스크 성분별 영역 보장(검출 영역 누락 금지)이 필요하다.
4. **detector 병합 잡음(p3)**: tall 세로 열 병합 수정에도 긴 세로 말뭉치가 한 영역에 섞인다. OCR 원문이 오염되므로 세로 열 분리 임계/방향 판정 재검토 필요.
5. **coarse 품질 트레이드오프**: 큰 마스크에서 블러가 뚜렷하다. 큰 마스크 페이지만 `windowed`로 폴백하는 하이브리드(마스크 면적 임계)나 마스크 클러스터별 coarse+windowed 혼합을 제안.
6. **디스크/메모리**: clean 배경 PNG가 36페이지 288MB(`data/` 305MB 전체). 캐시를 WebP로 저장하거나 실패/재사용 정책을 두면 절약된다. 피크 footprint 4.92GiB(기준선 3.29GiB)는 중첩 파이프라인 영향으로 보이며 메모리 여유 확인이 필요하다.
7. **미검증 항목**: 서버 SSE 스모크(포트 8799 기존 프로세스가 있으나 내가 띄운 서버 아님), UI `trunk build`, 페이지별 실패 원인 자동 귀속(중첩 로그 한계), 단일 실행·단일 평가자.

## 7. 산출물·증빙

- 이 리포트: `docs/reviews/optimization-e2e-review.md`
- 원시 데이터: `docs/qa/optimization-e2e-data.md`
- 실행 산출물(gitignored): `data/outputs/opt-bench-20261218-180923/{run.log, out/, data/}`
- 시각 증빙: `docs/qa/opt-e2e-{p01-jp,p001-ko,p03-jp,p003-ko,p33-jp,p033-ko}.png` (1000px 리사이즈, 각 ≤0.8MB)
- 테스트 로그: `/tmp/optbench/workspace-test.log` (세션 후 삭제될 수 있음; 카운트는 이 문서에 기록)
- git 상태 변경·커밋은 하지 않았다(코디네이터 담당). 소스/테스트 수정 없음.
