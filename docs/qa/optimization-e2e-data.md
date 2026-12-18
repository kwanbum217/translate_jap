# 최적화 E2E 원시 데이터 (36페이지, 2026-12-18)

리뷰: `docs/reviews/optimization-e2e-review.md` · Change tier: 탐색

## 1. 실행 식별자와 경로

- HEAD: `ec7c7fe6f239202b867a0a80e5eec2a60a5a3baf` (검증 대상은 미커밋 워킹 트리)
- 실행 시각: 2026-12-18 18:09:24 ~ 18:13:34 KST (`/usr/bin/time -l` real **250.50s**, user 300.93s, sys 110.64s)
- 데이터 디렉터리: `data/outputs/opt-bench-20261218-180923/data` (콜드: 새 DB·캐시, 모델만 `data/models` 재사용)
- 출력: `data/outputs/opt-bench-20261218-180923/out`
- 로그: `data/outputs/opt-bench-20261218-180923/run.log` (ANSI 컬러 포함, `--json` summary 마지막 줄)
- 테스트 로그: `/tmp/optbench/workspace-test.log`
- exit code: 2 (`/tmp/optbench/e2e.exit`)

## 2. 요약 (`summary` JSON)

```json
{"total":36,"done":29,"failed":7,"cancelled":false,"timings":[...29 entries...]}
```

- 실패 페이지(1-based): 15, 18, 19, 20, 23, 25, 26
- 재시도 11회(4페이지 회복), 최종 실패 7
- 실패 사유 집계(`after retry` 로그): ChineseMix 4, InvalidJson 2, JapaneseRemains 1
- 캐시 히트: 번역 0 (`cache_hit_translate=false` ×29), `--force` + 새 데이터 디렉터리
- 메모리(`/usr/bin/time -l`): maximum resident set size 2,806,054,912 B; peak memory footprint 5,284,205,680 B

## 3. 페이지별 타이밍 (성공 29페이지, ms)

| page | decode | detect | ocr | translate | inpaint | typeset | total |
|---|---|---|---|---|---|---|---|
| 1 | 43 | 806 | 35 | 9848 | 1186 | 349 | 11083 |
| 2 | 22 | 525 | 0 | 0 | 21 | 78 | 647 |
| 3 | 80 | 927 | 1169 | 2348 | 1644 | 167 | 4693 |
| 4 | 70 | 622 | 2276 | 4244 | 2076 | 121 | 7335 |
| 5 | 87 | 660 | 709 | 4767 | 1399 | 129 | 6354 |
| 6 | 86 | 653 | 379 | 4545 | 1345 | 119 | 5785 |
| 7 | 89 | 633 | 482 | 3432 | 1428 | 125 | 4764 |
| 8 | 75 | 728 | 941 | 5855 | 1460 | 134 | 7736 |
| 9 | 86 | 608 | 838 | 8260 | 1337 | 219 | 10014 |
| 10 | 80 | 589 | 519 | 6440 | 1368 | 112 | 7743 |
| 11 | 82 | 644 | 609 | 4960 | 1380 | 133 | 6431 |
| 12 | 94 | 673 | 795 | 5409 | 1370 | 145 | 7118 |
| 13 | 99 | 628 | 717 | 4898 | 1387 | 125 | 6469 |
| 14 | 86 | 732 | 1016 | 11355 | 1392 | 237 | 13429 |
| 16 | 97 | 631 | 955 | 12464 | 1402 | 184 | 14334 |
| 17 | 132 | 673 | 446 | 8197 | 1333 | 157 | 9608 |
| 21 | 123 | 620 | 425 | 41551 | 1394 | 385 | 43108 |
| 22 | 89 | 781 | 1545 | 6993 | 1716 | 140 | 9552 |
| 24 | 84 | 651 | 1806 | 9732 | 1471 | 231 | 12507 |
| 27 | 105 | 751 | 708 | 44924 | 1406 | 260 | 46754 |
| 28 | 114 | 605 | 1098 | 12224 | 1407 | 150 | 14194 |
| 29 | 88 | 623 | 697 | 8832 | 1379 | 148 | 10390 |
| 30 | 91 | 663 | 1797 | 6086 | 1629 | 181 | 8823 |
| 31 | 81 | 678 | 352 | 4859 | 1399 | 123 | 6096 |
| 32 | 34 | 643 | 145 | 1070 | 1489 | 108 | 2421 |
| 33 | 52 | 697 | 141 | 608 | 1457 | 100 | 2448 |
| 34 | 44 | 677 | 0 | 0 | 1956 | 77 | 2756 |
| 35 | 28 | 515 | 0 | 0 | 20 | 79 | 643 |
| 36 | 28 | 449 | 0 | 0 | 1352 | 79 | 1910 |

## 4. 집계와 기준선 비교

| 항목 | 합계(ms) | P50 | P95 | 최대 | 기준선 합계 | 배율 |
|---|---|---|---|---|---|---|
| decode | 2296 | 86 | 123 | 132 | 2000 | 0.9x |
| detect | 19100 | 651 | 806 | 927 | 13000 | 0.7x |
| ocr | 20576 | 697 | 1806 | 2276 | 13200 | 0.6x |
| translate | 233900 | 5409 | 41551 | 44924 | 176200 | 0.8x |
| inpaint | 39646 | 1399 | 1956 | 2076 | 1215100 | 30.7x |
| typeset | 4604 | 134 | 349 | 385 | 4300 | 0.9x |
| total | 285132 | 7335 | 43108 | 46754 | 1423800 | 5.0x |

- 기준선: `docs/reviews/quality-bench.md` (성공 26페이지 합계, 전체 벽시계 23.7분).
- 벽시계 250.5s vs 기준선 1423.8s → **5.7x**. 합계 285.1s > 벽시계는 translate/inpaint 중첩(window 2) 때문.
- P95 계산: 정렬 29개 값의 95% 인덱스(반올림).

## 5. 산출물 완결성

| 항목 | 값 |
|---|---|
| `out/pages/*.webp` | 36 (001~036), 86MB |
| 실패 페이지 폴백 | 15·18·25·26 원본과 mean abs diff 0.0 (픽셀 동일) |
| `translated.cbz` | 88,122,043 B, 39 엔트리 = 36 webp + translation.md/html/json |
| `translation.json` | 36페이지(page_number 1..36), 총 영역 364 |
| `translation.md` / `.html` | `## Page` 36 / `<section>` 36 |
| 실패 페이지 문서 표현 | 영역 jp 존재, ko 빈 문자열 (15,18,19,20,23,25,26) |
| exit code | 2 |

## 6. 테스트 카운트 (`cargo test --workspace`, 2026-12-18)

| 테스트 바이너리 | 결과 |
|---|---|
| core lib | 7 passed |
| llm lib | 58 passed / 1 ignored (`live_translate_short_lines`) |
| llm mock (`tests/llm_http_mock.rs`) | 11 passed |
| ml lib | 88 passed |
| render lib | 2 passed |
| render integration (`tests/render_tests.rs`) | 14 passed |
| server lib | 52 passed / 1 ignored (폰트 asset 필요) |
| server bin | 5 passed |
| server api_integration | 12 passed |
| doc-tests (5 크레이트) | 0 passed (실행됨) |
| **합계** | **249 passed / 0 failed / 2 ignored** |

## 7. 마스크-영역 불일치 정량 근거

detect 캐시(`cache` 테이블, `detect:{image_sha}` → `mask_path`, `regions`)와 마스크 PNG를 36페이지 비교:

- 영역 수 중앙값 10.5 (0~22), 마스크 면적 중앙값 478,062px, 영역 bbox 면적 중앙값 467,639px
- 영역 0개인데 마스크가 비어 있지 않은 페이지: **2**
- 최악: 마스크 1,251,120px / 영역 1개·bbox 3,821px (p33에서 육안 확인: 작가의 말 전체 삭제, '33'만 남음), 마스크 869,879px / 영역 0개
- clean 캐시 PNG 36개 = 288MB, 데이터 디렉터리 전체 305MB

## 8. 시각 증빙 파일

- `docs/qa/opt-e2e-p01-jp.png` / `opt-e2e-p001-ko.png` — 표지 원본 vs 번역본
- `docs/qa/opt-e2e-p03-jp.png` / `opt-e2e-p003-ko.png` — 3페이지
- `docs/qa/opt-e2e-p33-jp.png` / `opt-e2e-p033-ko.png` — 33페이지(작가의 말)
- 모두 긴 변 1000px로 축소한 PNG, 각 173~754KB.
