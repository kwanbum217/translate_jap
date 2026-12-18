# 최적화 E2E 원시 데이터 3차 (36페이지, 웨이브 4 품질 수정 후)

리뷰: `docs/reviews/optimization-e2e-review3.md` · Change tier: 탐색 · 실행일 2026-12-18 (KST)

## 1. 실행 식별자와 경로

- `git rev-parse HEAD`: `5bd73c5a9e7629ea61a2a67321ceb1309c7d4897` (명세 기대 `cca4a67`; `git diff cca4a67 HEAD` = spec 52 + receipt 문서 2개만 → 코드 트리 동일)
- 실행 시각: 2026-12-18 19:31:58 ~ 19:35:15 KST (`/usr/bin/time -l` real **196.75s**, user 282.73s, sys 102.72s), `date` 스냅샷 Fri Dec 18 19:31:00 KST 2026
- 데이터 디렉터리(콜드): `data/outputs/opt-bench4-20261218-193158/data` (새 DB·캐시, 모델만 `data/models` 재사용)
- 출력: `data/outputs/opt-bench4-20261218-193158/out`
- 로그: `data/outputs/opt-bench4-20261218-193158/run.log` (`--json` summary 마지막 줄, ANSI 컬러 포함)
- exit code: **2** (직접 캡처 없음 — 백그라운드 실행으로 유실. `main.rs`의 `summary.failed>0 → ExitCode::from(2)`와 summary `failed=5`로 도출)
- 테스트 로그: `/tmp/optbench3/workspace-test.log`
- 참고 디렉터리: 직전 런 `data/outputs/opt-bench3-20261218-184752/`에는 `out/`과 `run.log`만 남아 있고 `data/`(DB)는 정리돼 bbox 기반 정량 비교가 불가하다.

## 2. 요약 (`summary` JSON)

```json
{"total":36,"done":31,"failed":5,"cancelled":false,"timings":[...31 entries...]}
```

- 실패 페이지(1-based): **8, 11, 14, 16, 19** (모두 `llm error: translation validation failed after 3 attempt(s)`)
- 검증 재시도 로그 `retrying` **19회**, `after retries` 최종 실패 **5회** (페이지당 최대 3회 시도)
- 재시도·최종 실패 로그의 이슈 키워드 출현: `ChineseMix` **20**, `JapaneseRemains` **26**, `InvalidJson` **0**, `EmptyTranslation` **0**
- 캐시 히트: 번역 0 (`--force` + 새 데이터 디렉터리)
- 메모리(`/usr/bin/time -l`): maximum resident set size **3,052,847,104 B (2.84 GiB)**, peak memory footprint **6,025,221,784 B (5.61 GiB)**
- 참고 환경: Ollama `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 실행 전 적재 상태(`/api/ps`, context 8192, expires 2319). 포트 8799의 기존 `translate-jap serve`(PID 31590)는 내가 띄운 것이 아니며 사용·종료하지 않았다. 내 런의 프로세스는 모두 종료됐다.

## 3. 페이지별 타이밍 (성공 31페이지, ms)

| page | decode | detect | ocr | translate | inpaint | typeset | total |
|---|---|---|---|---|---|---|---|
| 1 | 45 | 848 | 0 | 0 | 13 | 88 | 995 |
| 2 | 23 | 547 | 0 | 0 | 13 | 322 | 908 |
| 3 | 77 | 699 | 930 | 17307 | 2232 | 129 | 19150 |
| 4 | 70 | 396 | 666 | 12479 | 1635 | 366 | 13986 |
| 5 | 87 | 1083 | 1374 | 13501 | 2379 | 160 | 16215 |
| 6 | 83 | 658 | 1195 | 9701 | 1704 | 319 | 11966 |
| 7 | 85 | 1031 | 1322 | 10965 | 2301 | 160 | 13572 |
| 9 | 85 | 1048 | 1258 | 10348 | 2242 | 143 | 12892 |
| 10 | 77 | 692 | 905 | 6222 | 1661 | 181 | 8087 |
| 12 | 95 | 1062 | 889 | 8524 | 2189 | 373 | 10952 |
| 13 | 120 | 613 | 495 | 6482 | 1383 | 137 | 7857 |
| 15 | 116 | 701 | 872 | 12332 | 1420 | 229 | 14258 |
| 17 | 107 | 650 | 447 | 8085 | 1445 | 195 | 9492 |
| 18 | 132 | 749 | 963 | 6399 | 1643 | 180 | 8432 |
| 20 | 88 | 657 | 801 | 13133 | 1400 | 338 | 15027 |
| 21 | 116 | 689 | 610 | 6343 | 1727 | 151 | 7919 |
| 22 | 76 | 793 | 936 | 6006 | 1674 | 188 | 8007 |
| 23 | 87 | 826 | 869 | 7090 | 1625 | 148 | 9033 |
| 24 | 78 | 578 | 1965 | 9769 | 1595 | 154 | 12553 |
| 25 | 90 | 872 | 1205 | 16492 | 1553 | 200 | 18871 |
| 26 | 80 | 630 | 1106 | 13941 | 1524 | 178 | 15943 |
| 27 | 84 | 676 | 1066 | 10976 | 1448 | 196 | 13006 |
| 28 | 77 | 629 | 1133 | 12022 | 1545 | 298 | 14168 |
| 29 | 89 | 624 | 906 | 11269 | 1531 | 146 | 13045 |
| 30 | 88 | 753 | 936 | 10304 | 1554 | 385 | 12475 |
| 31 | 81 | 808 | 371 | 6921 | 1453 | 128 | 8318 |
| 32 | 58 | 959 | 138 | 950 | 1505 | 127 | 2795 |
| 33 | 53 | 753 | 167 | 666 | 1671 | 103 | 2756 |
| 34 | 41 | 663 | 0 | 0 | 13 | 99 | 819 |
| 35 | 23 | 562 | 0 | 0 | 11 | 86 | 684 |
| 36 | 32 | 849 | 0 | 4 | 11 | 83 | 982 |

실패 페이지(8, 11, 14, 16, 19)는 summary `timings`에 포함되지 않는다(성공 페이지만 집계).

## 4. 집계와 비교

| 항목 | 이번 합계(ms) | P50 | P95 | 최대 | 직전 E2E 합계 | 배율(직전/이번) |
|---|---|---|---|---|---|---|
| decode | 2,443 | 83 | 116 | 132 | 2,405 | 0.98x |
| detect | 23,098 | 699 | 1048 | 1083 | 22,395 | 0.97x |
| ocr | 23,525 | 889 | 1322 | 1965 | 24,400 | 1.04x |
| translate | **248,231** | **8,524** | **13,941** | **17,307** | 379,085 | **1.53x** |
| inpaint | 44,100 | 1,553 | 2242 | 2379 | 41,339 | 0.94x |
| typeset | 5,990 | 160 | 366 | 385 | 6,823 | 1.14x |
| total(페이지 합) | 305,163 | 10,952 | 16,215 | 19,150 | 436,218 | 1.43x |

- **벽시계**: 196.75s vs 직전 290.55s → **1.48배 빠름** / 기준선 1,423.8s 대비 **7.2배 빠름**.
- 성공/실패: **31 / 5** (직전 31 / 5).
- 중첩 파이프라인(window 2) 때문에 페이지 합 305.2s > 벽시계 196.8s.
- 직전 E2E 값 출처: `docs/qa/optimization-e2e-data2.md`, `docs/reviews/optimization-e2e-review2.md`. 기준선: `docs/reviews/quality-bench.md`.

## 5. 산출물 완결성

| 항목 | 기대 | 실측 | 판정 |
|---|---|---|---|
| `out/pages/*.webp` | 36 (001~036) | **36** | ✅ |
| 실패 페이지 내용 | 원본 폴백 | 8·11·14·16·19 원본과 평균절대차 **0.0** (형태·픽셀 동일) | ✅ |
| `translated.cbz` | 36페이지+문서 | **39 엔트리** = 36 webp(001~036) + translation.md/html/json, 92,035,856 B | ✅ |
| `translation.json` | 36페이지/순서 | **36페이지, page_number 1..36 순서**, 총 영역 473 | ✅ |
| `translation.md` / `.html` | 36페이지 | `## Page` 36개 / `<section>` 36개 | ✅ |
| 빈 ko (ok 페이지 / 실패 페이지) | — | 10 / 94 | — |
| exit code | 실패>0이면 2 | **2** (도출) | ✅ |
| `page.rendered` 로그 | 36 | 31 (실패 5페이지 제외) | ✅ |

## 6. 실패·재시도 상세

`[page.failed]` 원문:

```
[page.failed] page 8 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 11 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 14 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 16 FAILED: llm error: translation validation failed after 3 attempt(s)
[page.failed] page 19 FAILED: llm error: translation validation failed after 3 attempt(s)
```

페이지별 최종 실패 이슈(로그의 마지막 `after retries` 줄):

| page | 최종 이슈 |
|---|---|
| 8 | `ChineseMix { id: 4, text: "样子 정도는... 정도면..." }` |
| 11 | `ChineseMix { id: 3, text: "자, 다음这里是...♪" }` |
| 14 | `JapaneseRemains { id: 9, text: "이렇게 거리에 서서 축제의来往를眺め면서" }` |
| 16 | `ChineseMix { id: 11, text: "相当 있는 데..." }` |
| 19 | `JapaneseRemains { id: 11, ... }, ChineseMix { id: 11, ... }, JapaneseRemains { id: 16, ... }` |

직전 실패 {4,6,14,19,24} 대비: **14·19 공통**, 4·6·24는 이번 성공, 8·11·16은 신규 실패.

이전 실패 페이지 이번 결과: p4 성공(15영역, 12.5s) · p6 성공(17영역, 9.7s) · p14 실패 · p19 실패 · p24 성공(16영역, 9.8s).

부분 재번역(문제 id만 재요청) 근거 로그:

```
p3:  attempt1 issues=[ChineseMix{id:2}] → attempt2 issues=[ChineseMix{id:2}] → page.translated (13 regions)
p5:  attempt1 issues=[ids 3,4,5,6,12]    → attempt2 issues=[id 12]             → page.translated (18 regions)
p14: attempt1 issues=[ids 0,2,9,20]      → attempt2 issues=[ids 9,20] → attempt3 [id 9] → FAILED
```

`InvalidJson`은 이번 로그에 0건. 남은 실패는 모두 한자/가나 혼입 계열이며, p8·p11·p16은 재시도에서도 동일 문자열이 반복됐다.

## 7. 품질 검증 원시 관측

### p1 (표지)
- `translation.json` p1 영역 **0개**, DB 영역 0.
- 원본 `01.webp` vs `out/pages/001.webp`: 변경 픽셀(>8) **0 / 5,664,960**. 표지 제목·하단 텍스트 보존(육안 `docs/qa/opt-e2e3-p01-compare.png`).

### p3
- document 영역 14개(DB 14), 번역된 영역 **13**(r13 기호 전용 제외). bbox 밖 글리프(>6px) **0**, 최대 초과 0.0px, 페이지 가장자리 최소 여백 132px.
- r7: jp `時には夜になってからも` (11자, 직전 199자) → ko `때로는 밤이 되어도`.
- r13: DB `jp=NULL, ko=NULL`, 문서 `{"idx":13,"class":"narration","jp":"","ko":""}`.

### p20
- document 영역 16, bbox 밖 글리프(>6px) **0**, 최대 초과 **5.2px**(허용 확장), 페이지 가장자리 최소 여백 **49px**.
- 육안(`opt-e2e3-p20-compare.png`, `opt-e2e3-p20-prev-vs-new.png`): 가장자리 텍스트 잘림 없음. 번역문은 런마다 달라 직전과 문자열이 다르다.

### p26
- document 영역 22, bbox 밖 글리프(>6px) **0**, 최대 초과 0.0px, 페이지 가장자리 최소 여백 152px.
- 육안(`opt-e2e3-p26-compare.png`, `opt-e2e3-p26-prev-vs-new.png`): 작은 단일 문자/효과음 영역은 여전히 판독이 어렵다(가독성 하한 13px가 bbox 크기에 막힘).

### p33 (작가의 말)
- 영역 1개: bbox (180,2732)-(252,2784), jp `33` → ko `33`.
- 원본 vs 번역본 변경 픽셀 **1,927** (bbox (184,2741)-(247,2778)). detect 원본 마스크(`cache/masks/364687cc….png`) 비영 **1,251,120px** 대비 **0.154%**.
- 육안(`docs/qa/opt-e2e3-p33-bottom.png`): 작가 서명 보존, '33'만 조판 대체.

### OCR 전체
- jp 문자 수: **6,570 → 5,491 (-1,079, -16.4%)**. 영역 총수 473(직전 473).
- 기호 전용(가나/한자/라틴/숫자 없음) jp 영역: **14 → 0**. 빈 jp 영역: 0 → 13.

## 8. 테스트·빌드

- `cargo test --workspace` → **317 passed / 0 failed / 2 ignored**
  - core 7 · llm lib 66(+1 ignored) · llm mock 23 · ml 102 · render 12+17 · server lib 73(+1 ignored) · server bin 5 · api_integration 12 · doc-tests 0
- 릴리스 빌드: `Finished release profile [optimized] target(s) in 10.35s`

## 9. 파일·증빙 경로

- 리뷰: `docs/reviews/optimization-e2e-review3.md`
- 실행 산출물(gitignored): `data/outputs/opt-bench4-20261218-193158/{run.log, out/, data/}`
- 시각 증빙(각 ≤1MB): `docs/qa/opt-e2e3-{p01-compare,p03-compare,p03-top-orig-new-prev,p20-compare,p20-prev-vs-new,p26-compare,p26-prev-vs-new,p33-bottom}.png`
- 테스트 로그: `/tmp/optbench3/workspace-test.log` (세션 후 삭제 가능; 카운트는 이 문서에 기록)
