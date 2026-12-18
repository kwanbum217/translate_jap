# 최적화 E2E 원시 데이터 2차 (36페이지, 웨이브 3 품질 수정 후)

리뷰: `docs/reviews/optimization-e2e-review2.md` · Change tier: 탐색 · 실행일 2026-12-18 (KST)

## 1. 실행 식별자와 경로

- `git rev-parse HEAD`: `269a726a9434ea50bd40dc615bf229812ca459e8` (명세 기대 `b9b42eb` + 문서 커밋 1개, `git diff b9b42eb HEAD` = `docs/orchestration/specs/48-reviewer-e2e-opt2.md` 추가만 → 코드 트리는 b9b42eb와 동일)
- 실행 시각: 2026-12-18 18:47:52 ~ 18:52:41 KST (`/usr/bin/time -l` real **290.55s**, user 302.85s, sys 104.69s)
- 데이터 디렉터리(콜드): `data/outputs/opt-bench3-20261218-184752/data` (새 DB·캐시, 모델만 `data/models` 재사용)
- 출력: `data/outputs/opt-bench3-20261218-184752/out`
- 로그: `data/outputs/opt-bench3-20261218-184752/run.log` (`--json` summary 마지막 줄, ANSI 컬러 포함)
- exit code: **2** (`data/outputs/opt-bench3-20261218-184752/exit`)
- 테스트 로그: `/tmp/optbench2/workspace-test.log` (세션 후 삭제 가능; 카운트는 이 문서에 기록)
- 요약 JSON 사본: `/tmp/optbench2/summary.json`

## 2. 요약 (`summary` JSON)

```json
{"total":36,"done":31,"failed":5,"cancelled":false,"timings":[...31 entries...]}
```

- `batch finished total=36 done=31 failed=5 cancelled=false`
- 실패 페이지(1-based): **4, 6, 14, 19, 24** (모두 `llm error: translation validation failed after 3 attempt(s)`)
- 검증 재시도 로그: `retrying` **24회**, `after retries` 최종 실패 **5회** (재시도 총 3회 시도 구조)
- 재시도·최종 실패 로그의 이슈 키워드 출현 횟수: `ChineseMix` 33, `JapaneseRemains` 33, `EmptyTranslation` 1, **`InvalidJson` 0**
- 캐시 히트: 번역 0 (`--force` + 새 데이터 디렉터리)
- 메모리(`/usr/bin/time -l`): maximum resident set size **1,934,868,480 B (1.80 GiB)**, peak memory footprint **3,839,119,344 B (3.58 GiB)**
- 참고 환경: Ollama 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`는 실행 전 이미 적재(`/api/ps`, expires 2319). 포트 8799에 기존 `translate-jap serve` 프로세스(PID 31590)가 떠 있었고(내가 띄운 것 아님, 종료하지 않음).

## 3. 페이지별 타이밍 (성공 31페이지, ms)

| page | decode | detect | ocr | translate | inpaint | typeset | total |
|---|---|---|---|---|---|---|---|
| 1 | 47 | 994 | 0 | 0 | 15 | 93 | 1151 |
| 2 | 24 | 660 | 0 | 0 | 13 | 362 | 1061 |
| 3 | 80 | 772 | 2153 | 16402 | 1723 | 344 | 19759 |
| 5 | 85 | 1063 | 1265 | 20075 | 2272 | 314 | 22811 |
| 7 | 92 | 1076 | 1306 | 14216 | 2266 | 152 | 16850 |
| 8 | 72 | 642 | 947 | 10214 | 1736 | 366 | 12252 |
| 9 | 84 | 1026 | 1285 | 15792 | 2100 | 154 | 18349 |
| 10 | 75 | 588 | 944 | 11341 | 1658 | 379 | 13338 |
| 11 | 90 | 658 | 652 | 11091 | 1718 | 179 | 12679 |
| 12 | 101 | 1074 | 946 | 16277 | 2231 | 212 | 18618 |
| 13 | 107 | 649 | 474 | 7875 | 1372 | 148 | 9262 |
| 15 | 105 | 685 | 919 | 20256 | 1390 | 247 | 22221 |
| 16 | 134 | 667 | 1005 | 18907 | 1427 | 293 | 21017 |
| 17 | 109 | 724 | 521 | 18664 | 1388 | 152 | 20178 |
| 18 | 94 | 633 | 969 | 14041 | 1437 | 232 | 15979 |
| 20 | 87 | 691 | 843 | 27515 | 1350 | 966 | 30112 |
| 21 | 102 | 577 | 437 | 11916 | 1358 | 146 | 13188 |
| 22 | 89 | 697 | 783 | 8501 | 1863 | 222 | 10302 |
| 23 | 78 | 739 | 1024 | 15306 | 1375 | 129 | 17288 |
| 25 | 76 | 660 | 1143 | 37999 | 1350 | 317 | 40212 |
| 26 | 88 | 643 | 1120 | 25308 | 1402 | 179 | 27348 |
| 27 | 87 | 655 | 1025 | 10165 | 1455 | 156 | 12104 |
| 28 | 78 | 610 | 1171 | 10922 | 1392 | 168 | 12958 |
| 29 | 90 | 670 | 834 | 13798 | 1361 | 143 | 15545 |
| 30 | 87 | 630 | 2016 | 12591 | 1414 | 176 | 15510 |
| 31 | 75 | 583 | 316 | 7855 | 1397 | 115 | 8952 |
| 32 | 35 | 689 | 155 | 1449 | 1487 | 129 | 2502 |
| 33 | 48 | 666 | 147 | 609 | 1353 | 94 | 2316 |
| 34 | 35 | 536 | 0 | 0 | 12 | 97 | 682 |
| 35 | 21 | 549 | 0 | 0 | 12 | 77 | 660 |
| 36 | 30 | 889 | 0 | 0 | 12 | 82 | 1014 |

실패 페이지(4,6,14,19,24)는 summary `timings`에 포함되지 않는다(성공 페이지만 집계).

## 4. 집계와 직전 E2E·기준선 비교

| 항목 | 이번 합계(ms) | P50 | P95 | 최대 | 직전 E2E 합계 | 배율(직전/이번) | 기준선 합계 | 배율(기준선/이번) |
|---|---|---|---|---|---|---|---|---|
| decode | 2,405 | 85 | 107 | 134 | 2,296 | 0.95x | 2,000 | 0.83x |
| detect | 22,395 | 666 | 1063 | 1076 | 19,100 | 0.85x | 13,000 | 0.58x |
| ocr | 24,400 | 919 | 1306 | 2153 | 20,576 | 0.84x | 13,200 | 0.54x |
| translate | **379,085** | 11,916 | 25,308 | 37,999 | 233,900 | **0.62x** | 176,200 | 0.46x |
| inpaint | **41,339** | 1,397 | 2,231 | 2,272 | 39,646 | **0.96x** | 1,215,100 | **29.4x** |
| typeset | 6,823 | 168 | 366 | 966 | 4,604 | 0.67x | 4,300 | 0.63x |
| total(페이지 합) | 436,218 | 13,338 | 27,348 | 40,212 | 285,132 | 0.65x | 1,423,800 | 3.3x |

- **벽시계**: 290.55s vs 직전 250.50s → **1.16배 느림**(0.86x) / 기준선 1,423.8s 대비 **4.9배 빠름**.
- 성공/실패: **31 / 5** vs 직전 29 / 7 vs 기준선 26 / 10.
- P50/P95/최대(전체): 이번 13,338 / 27,348 / 40,212 vs 직전 7,335 / 43,108 / 46,754. P95·최대는 개선, P50은 악화(성공 페이지가 늘고 재시도 페이지가 늘어 중간값 상승).
- 중첩 파이프라인(window 2) 때문에 페이지 합 436.2s > 벽시계 290.6s.
- 직전 E2E 값 출처: `docs/qa/optimization-e2e-data.md`, `docs/reviews/optimization-e2e-review.md`. 기준선: `docs/reviews/quality-bench.md`.

## 5. 산출물 완결성

| 항목 | 기대 | 실측 | 판정 |
|---|---|---|---|
| `out/pages/*.webp` | 36 (001~036) | **36** (88MB) | ✅ |
| 실패 페이지 내용 | 원본 폴백 | 4·6·14·19·24 원본과 평균절대차 **0.0**(픽셀 동일) | ✅ |
| `translated.cbz` | 36페이지+문서 | **39 엔트리** = 36 webp(001~036) + translation.md/html/json, 92,195,196 B | ✅ |
| `translation.json` | 36페이지/순서 | **36페이지, page_number 1..36 순서**, 총 영역 473 | ✅ |
| `translation.md` / `.html` | 36페이지 | `## Page` 36개 / `<section>` 36개 | ✅ |
| 실패 페이지 문서 표현 | 영역 jp 유지, ko 빈 값 | 5페이지 모두 ko 빈 문자열(합계 빈 ko 87) | ✅ |
| exit code | 실패>0이면 2 | **2** | ✅ |
| `page.rendered` 로그 | 36 | 31 (실패 5페이지 제외) | ✅ |

## 6. LLM 실패·재시도 상세

`[page.failed]` 원문:

```
[page.failed] page 4 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 6 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 14 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 19 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 24 FAILED: llm error: translation validation failed after 3 attempt(s)
```

페이지별 최종 실패 이슈(로그의 마지막 `after retries` 줄):

| page | 최종 이슈 |
|---|---|
| 4 | `ChineseMix { id: 11, text: "역시的请求도..." }` |
| 6 | `ChineseMix { id: 15, text: "...또 시끄러운 일委托받네..." }` |
| 14 | `JapaneseRemains { id: 20, ... }, ChineseMix { id: 20, text: "살짝살짝看着我いく..." }` |
| 19 | `JapaneseRemains { id: 16, text: "이런...なんて...♡아...♪오오...♡♡" }` |
| 24 | `ChineseMix { id: 3, ... }, JapaneseRemains { id: 5, ... }, ChineseMix { id: 5, ... }, JapaneseRemains { id: 10, ... }` |

직전 E2E 실패 {15,18,19,20,23,25,26} 대비: **19만 공통**, 15·18·20·23·25·26은 이번 성공, 4·6·14·24는 신규 실패(6·14는 직전 성공 → 회귀).
`InvalidJson`은 이번 로그에 0건(직전 2페이지) — `num_predict` 4096 상향 효과로 보인다. 남은 실패는 모두 한자/가나 혼입 계열이다.

## 7. 품질 검증 원시 관측

### p1 (표지)
- `translation.json` p1 영역 **0개**(직전 1개 오검출 '그것은').
- 원본 `01.webp` vs `out/pages/001.webp`: 변경 픽셀(>8) **0 / 5,664,960**, 평균절대차 0.0 → 마스크 스코프 결과가 비어 원본 유지. 표지 제목 '山姫の実'·하단 '好美 第3話' 보존(육안 `docs/qa/opt-e2e2-p01-full.png`).

### p3
- 영역 **14개**(직전 6개), bbox 최대 316px 높이(거대 tall strip 없음). 세로 158px 열 6개(0~5)가 말풍선별로 나뉘고, 181px 열 4개(7~10)·226px(11)·86px(12) 등.
- 직전 병합 잡음 영역 `'俺は彼女になってもこのないので...'`(ko '나는 그녀가 될 수 없으니...')는 사라졌다.
- 잔여: r7 JP 199자(대부분 `ー` 반복, OCR 잡음) / ko `때로는 밤이 되어도...`; r13 `'・・・・・・・・'` 유지.

### p33 (작가의 말)
- 영역 1개: bbox (180,2732)-(252,2784), jp `33` → ko `33`.
- 원본 vs 번역본 변경 픽셀 1,885 (bbox (184,2741)-(247,2778)) → **스코프 마스크 1,885px**, detect 원본 마스크 **1,251,120px** 대비 **0.15%**.
- 육안(`docs/qa/opt-e2e2-p33-bottom.png`): 작가 서명 보존, '33'만 한국어 조판으로 대체.

### 육안 (p3/p20/p26)
- p3(`opt-e2e2-p03-full.png`, `-p03-top.png`): 말풍선별 한국어 표시, 빈 흰 박스 없음. 다만 일부 한국어가 말풍선 경계를 넘어 그려짐(r1 '...그만큼 발이 빠르던 엄마가', r7 '때로는 밤이 되어도...').
- p20(`opt-e2e2-p20-full.png`, 직전 InvalidJson → 성공): 영역 16, 대부분 한국어 조판. 좌하단 세로 말풍선 텍스트가 페이지 가장자리에서 부분 잘림.
- p26(`opt-e2e2-p26-full.png`, 직전 InvalidJson → 성공): 영역 22. 일부 작은 효과음/감탄 영역은 글자가 작아 육안 판독이 어렵다(빈 ko는 아님).

## 8. 파일·증빙 경로

- 리뷰: `docs/reviews/optimization-e2e-review2.md`
- 실행 산출물(gitignored): `data/outputs/opt-bench3-20261218-184752/{run.log, exit, out/, data/}`
- 시각 증빙(1000px 이하 축소 PNG, 각 ≤0.8MB): `docs/qa/opt-e2e2-{p01-full,p03-full,p03-top,p33-bottom,p20-full,p26-full}.png`
- 워크스페이스 테스트: `cargo test --workspace` → core 7, llm lib 66+1ignored, llm mock 15, ml 99, render 2+14, server 67+1ignored, server bin 5, api 12 = **287 passed / 0 failed / 2 ignored**
- 릴리스 빌드: `Finished release profile [optimized] target(s) in 11.33s`
