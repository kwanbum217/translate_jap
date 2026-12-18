# 웨이브 4 품질 수정 후 36페이지 실측 E2E 최종 검증 (속도·품질·출력 완결성)

**Change tier: 탐색** — 제품 코드·테스트 수정 없음. 실제 모델/CLI 실행과 품질·성능 측정 리포트만 작성. 커밋은 코디네이터.

## 0. 결론 요약

| 항목 | 기준선(품질 벤치) | 직전 E2E (`opt-bench3`) | 이번 런 (`opt-bench4`) | 판정 |
|---|---|---|---|---|
| 총 벽시계 | 1,423.8s | 290.55s | **196.75s** | **1.48배 빠름** (기준선 대비 7.2배) ✅ |
| 성공/실패 | 26 / 10 | 31 / 5 | **31 / 5** | 동일 (실패 집합은 변동) |
| inpaint 합계 | 1,215.1s | 41.3s | 44.1s | 1.07배 느림 (노이즈 수준) |
| **translate 합계** | 176.2s | 379.1s | **248.2s** | **1.53배 빠름** ✅ |
| translate P50 / P95 | — | 11.9s / 25.3s | **8.5s / 13.9s** | P50 1.40배·P95 1.82배 개선 ✅ |
| 출력 페이지 수 | 36/36 | 36/36 | **36/36** | 유지 ✅ |
| p1 표지(제목 보존·오버레이 제거) | P0 | 해소 | **변경 픽셀 0, 영역 0** | 해소 유지 ✅ |
| p33 작가의 말 | P0 | 해소 | **1,927px = 원본 마스크의 0.154%** | 해소 유지 ✅ |
| p3 말풍선 넘침 | 결함 | 잔여 | **bbox 밖 글리프 0px** | 해소 ✅ (육안 확인) |
| p20 페이지 가장자리 잘림 | 결함 | 잔여 | **글리프 최소 여백 49px, 클립 없음** | 해소 ✅ |
| p26 작은 글자 가독성 | 결함 | 잔여 | **bbox 밖 0px, 일부 영역 여전히 작음** | **부분** ⚠️ |
| OCR 잡음(p3 r7 199자 `ー` 반복) | 결함 | 잔여 | **199 → 11자** | 해소 ✅ |
| 전체 jp 문자 수 | — | 6,570 | **5,491 (-16.4%)** | 개선 ✅ |
| 기호 전용 영역 번역 | — | 14개 번역/렌더 | **0개 (jp 비움 13개)** | 해소 ✅ |
| InvalidJson | 2페이지 | 0 | **0** | 유지 ✅ |
| 검증 재시도(`retrying`) | — | 24회 | **19회** | 감소 ✅ |
| 워크스페이스 테스트 | 249 passed | 287 passed / 2 ignored | **317 passed / 0 failed / 2 ignored** | ✅ |
| 최대 RSS / peak footprint | 2.08GB / 3.53GB | 1.80 / 3.58GB | **2.84 / 5.61GB** | **악화** ⚠️ |

**핵심:** 웨이브 4의 세 수정은 의도대로 작동했다. ① 부분 재번역 병합으로 translate 합계가 379.1s → 248.2s(1.53배), P95가 25.3s → 13.9s(1.82배)로 줄었고 재시도 횟수도 24 → 19회로 감소했다. ② OCR 정규화로 전체 jp가 16.4% 줄고 p3 r7의 199자 `ー` 반복이 11자로 축약됐으며, 기호 전용 영역은 더 이상 번역·렌더되지 않는다. ③ 렌더 fit/가독성/경계 보정으로 p3·p20·p26에서 bbox를 벗어난 글리프가 사실상 사라졌다(p20 최대 5.2px = 허용 확장 범위, 나머지 0px). P0 2건(p1·p33)은 해소 상태가 유지된다. 다만 **실패 페이지 수는 5로 그대로**이고 집합이 또 바뀌었으며(8·11·16 신규, 4·6·24 해소), **메모리(RSS 2.84GiB, footprint 5.61GiB)가 직전보다 커졌다**는 점이 후속 과제다.

## 1. 대조 스냅샷

- 작성 시각: 2026-12-18 19:31~19:35 KST (`date`: Fri Dec 18 19:31:00 KST 2026, 런 19:31:58 시작, `real 196.75s`).
- `git rev-parse HEAD`: **`5bd73c5a9e7629ea61a2a67321ceb1309c7d4897`**
  - 명세 기대값은 `cca4a67`. `git diff --stat cca4a67 HEAD` = `docs/orchestration/receipts/52-reviewer-e2e-opt3.json | 1 +`, `docs/orchestration/specs/52-reviewer-e2e-opt3.md | 52 +` → **문서 2개만**이며 코드 트리는 `cca4a67`과 동일하다.
- `git status --short`: 소스 수정 없음. 미추적 항목만: `.sakana/`, `docs/orchestration/receipts/52-reviewer-e2e-opt3.err`, 이번에 만든 `docs/qa/opt-e2e3-*.png`.
- 대상 입력: `~/Downloads/山姫の実 好美 第3話/01..36.webp` (36페이지, 1966~1982×2880).

## 2. 실행 명령과 환경

```bash
cargo test --workspace                      # /tmp/optbench3/workspace-test.log
cargo build -p translate-jap-server --release --bin translate-jap

D=data/outputs/opt-bench4-20261218-193158
TRANSLATE_JAP_DATA_DIR="$D/data" \
TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" \
RUST_LOG=info \
/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$D/out" --force --json > "$D/run.log" 2>&1
# real 196.75s / user 282.73s / sys 102.72s
```

- 하드웨어: Apple M4 Pro, 24 GiB, macOS. ONNX EP는 CPU 기본(`TRANSLATE_JAP_ML_EP`/`LAMA_EP` 미설정), LaMa 기본 `coarse`.
- Ollama 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`는 실행 전 이미 적재된 상태였다(`/api/ps`, context 8192, expires 2319) → 모델 로드 오버헤드 없음. 비교 공정성은 직전 E2E와 동일 조건이다.
- exit code: **2** (직접 캡처는 백그라운드 실행으로 유실, `crates/server/src/main.rs`의 `summary.failed > 0 → ExitCode::from(2)` 계약과 실측 summary `failed=5`로 도출). 이 점은 한계다.
- 포트 8799의 기존 `translate-jap serve`(PID 31590)는 내가 띄운 것이 아니며 이 런은 사용하지 않았다(종료하지 않음). 내가 띄운 프로세스는 모두 종료됐다.

## 3. 테스트·빌드 결과

- `cargo test --workspace`: **317 passed / 0 failed / 2 ignored** (exit 0)
  - core 7, llm lib 66 + 1 ignored(`live_translate_short_lines`), llm mock 23, ml 102, render 12 + 17, server lib 73 + 1 ignored(로컬 폰트 필요), server bin 5, api_integration 12, doc-tests 0.
  - 직전 E2E 287 passed/2 ignored 대비 **+30** (llm mock 15→23, render 16→29, ml 99→102, server lib 67→73 등 웨이브 4 테스트 포함).
- 릴리스 빌드: `Finished release profile [optimized] target(s) in 10.35s`, 경고/에러 0.
- UI는 이번 웨이브 4 변경 범위가 아니므로 `trunk build --release`는 실행하지 않았다(UI 무변경).

## 4. 속도

### 4.1 벽시계·메모리

| 항목 | 기준선 | 직전 E2E | 이번 E2E |
|---|---|---|---|
| 벽시계 | 1,423.8s | 290.55s | **196.75s** |
| 배율(직전/이번) | 7.24x(기준선) | — | **1.48x 빠름** |
| exit code | — | 2 | 2 (도출) |
| 성공/실패 | 26/10 | 31/5 | **31/5** |
| 최대 RSS | 2.08GB | 1.80GiB | **2.84GiB** |
| peak footprint | 3.53GB | 3.58GiB | **5.61GiB** |

### 4.2 단계별 (성공 페이지 합계, ms)

| 단계 | 이번 | 직전 | 배율(직전/이번) | P50 (이번/직전) | P95 (이번/직전) | 최대 (이번/직전) |
|---|---|---|---|---|---|---|
| decode | 2,443 | 2,405 | 0.98x | 83/85 | 116/107 | 132/134 |
| detect | 23,098 | 22,395 | 0.97x | 699/666 | 1,048/1,063 | 1,083/1,076 |
| ocr | 23,525 | 24,400 | 1.04x | 889/919 | 1,322/1,306 | 1,965/2,153 |
| **translate** | **248,231** | 379,085 | **1.53x** | **8,524/11,916** | **13,941/25,308** | **17,307/37,999** |
| inpaint | 44,100 | 41,339 | 0.94x | 1,553/1,397 | 2,242/2,231 | 2,379/2,272 |
| typeset | 5,990 | 6,823 | 1.14x | 160/168 | 366/366 | 385/966 |
| total(페이지 합) | **305,163** | 436,218 | 1.43x | 10,952/13,338 | 16,215/27,348 | 19,150/40,212 |

- 성공 페이지 수가 31으로 같아 합계 비교가 직전보다 공정하다. translate가 유일하게 큰 폭으로 개선됐고(1.53배), P95·최대도 크게 줄었다(최대 38.0s → 17.3s). 부분 재번역이 긴 재시도를 없애고 출력이 짧아진 결과로 보이나, 원인을 단정하지 않는다.
- inpaint는 44.1s(페이지당 1.38~2.38s)로 직전 41.3s와 사실상 동일하다. coarse 최적화 회귀는 없다.
- 중첩 파이프라인(window 2)으로 페이지 합 305.2s > 벽시계 196.8s.

## 5. 실패·폴백·출력 완결성

- 실패 페이지(1-based): **8, 11, 14, 16, 19** — 모두 `translation validation failed after 3 attempt(s)` (페이지당 3회 시도).
- 직전 실패 집합 {4,6,14,19,24} 대비: **14·19 공통**, 4·6·24는 이번 성공, **8·11·16 신규 실패**. 수는 5로 같지만 집합 변동이 커 "안정적으로 해결"은 아니다.
- 최종 실패 이슈: ChineseMix 3페이지(8, 11, 16), JapaneseRemains 1페이지(14), 19는 두 유형 혼재. **InvalidJson 0**, EmptyTranslation 0, TooLong/거부 0.
- 검증 이벤트 총 24회(재시도 19 + 최종 실패 5) vs 직전 29회(24+5). 이슈 출현 수 ChineseMix 20, JapaneseRemains 26 (직전 33/33).
- **부분 재번역 동작 근거**(로그): 재시도 시 문제 id만 다시 요청하고 유효 id는 유지된다.
  - p5: 1차 이슈 id {3,4,5,6,12} → 2차 {12} → 성공.
  - p14: 1차 {0,2,9,20} → 2차 {9,20} → 3차 {9} → 최종 실패.
  - p3: 1차 {2} → 2차 {2} → 성공(병합 후 13영역 번역).
  - 한계: p8(id 4)·p11(id 3)·p16(id 11)은 재시도에서도 동일 문자열이 반복돼(`예: "자, 다음这里是...♪"`) 실패했다. 모델이 부분 재요청을 무시하면 같은 결과가 남는다.
- 출력 완결성:

| 산출물 | 기대 | 실측 | 판정 |
|---|---|---|---|
| `out/pages/*.webp` | 36 (001~036) | 36 | ✅ |
| 실패 페이지 내용 | 원본 폴백 | 8·11·14·16·19 모두 원본과 평균절대차 **0.0**(픽셀 동일) | ✅ |
| `translated.cbz` | 36p + 문서 | 39 엔트리 = 36 webp(001~036) + translation.md/html/json, 92,035,856 B | ✅ |
| `translation.json` | 36페이지/순서 | 36페이지 page_number 1..36 순서, 총 영역 473 | ✅ |
| `translation.md` / `.html` | 36페이지 | `## Page` 36 / `<section>` 36 | ✅ |
| 실패 페이지 문서 표현 | 영역 jp 유지, ko 빈 값 | 5페이지 영역의 ko 빈 값(실패 페이지 빈 ko 94) | ✅ |
| `page.rendered` 로그 | 36 | 31 (실패 5페이지 제외) | ✅ |
| exit code | 실패>0이면 2 | 2 (도출) | ✅ |

## 6. 품질 검증

### 6.1 translate 속도/실패
- translate 합계 248.2s(직전 379.1s), P50 8.5s(11.9), P95 13.9s(25.3), 최대 17.3s(38.0) → **큰 폭 개선**.
- 이전 실패 5p 재검: p4 → 성공(15영역, 12.5s), p6 → 성공(17영역, 9.7s), p14 → **실패**(재시도 2회), p19 → **실패**(재시도 2회), p24 → 성공(16영역, 9.8s). 즉 5p 중 **3p 해소, 2p 잔존**.
- 신규 실패 3p(8·11·16)는 모두 ChineseMix(한자 혼입) 계열이며 재시도에서 같은 이슈가 반복됐다.

### 6.2 OCR 정규화 (p3 r7, 기호 전용)
- p3 r7 `jp`: **199자(대부분 `ー` 반복) → 11자 `時には夜になってからも`**, ko `때로는 밤이 되어도`. (직전 data2 기록과 일치)
- 기호 전용 영역: 전체 문서에서 **가나/한자/라틴/숫자가 없는 jp 영역 0개**(직전 14개). p3 r13은 DB에 `jp=NULL, ko=NULL`로 저장되어 번역·렌더·마스크 스코프에서 제외된다(문서 직렬화상 `{"jp": "", "ko": ""}`로 표시됨). p3 로그도 `translated (13 regions)` (검출 14, 기호 전용 1 제외).
- 전체 jp 문자 수: **6,570 → 5,491 (-1,079, -16.4%)**. 영역 총수는 473으로 동일(우연).

### 6.3 p3/p20/p26 렌더 품질 (직전 결함)
bbox 밖 글리프 측정: 번역본에서 새로 그려진 잉크 `(translated<110) & (원본 7px 이웃 전부 >170)`를 DB 영역 bbox(±4px)와 비교.

| 페이지 | 영역 수 | 글리프 px | bbox 밖 >6px | bbox 밖 >15px | 최대 초과 | 페이지 가장자리 최소 여백 |
|---|---|---|---|---|---|---|
| 3 | 14 | 16,206 | **0** | 0 | 0.0px | 132px |
| 20 | 16 | 16,896 | **0** | 0 | 5.2px(허용 확장) | 49px |
| 26 | 22 | 17,354 | **0** | 0 | 0.0px | 152px |

- **p3(말풍선 경계 넘침)**: 영역 14, 최대 bbox 높이 316px(거대 tall strip 없음). 한국어가 말풍선 안에 들어간다(육안 `docs/qa/opt-e2e3-p03-compare.png`, `opt-e2e3-p03-top-orig-new-prev.png`). r13은 더 이상 번역되지 않는다. → **해결**.
- **p20(페이지 가장자리 잘림)**: 글리프가 페이지 경계에서 최소 49px 안쪽에 있고, bbox 밖 초과는 최대 5.2px(레이아웃 허용 확장 한도). 하단 좌측 세로 텍스트도 잘리지 않는다(육안 `opt-e2e3-p20-compare.png`, `opt-e2e3-p20-prev-vs-new.png`). → **해결**.
- **p26(작은 글자 가독성)**: bbox 밖 초과 0px로 넘침은 없다. 다만 단일 문자/작은 효과음 영역(`は` → `하`, `ハ` 등)은 bbox 자체가 작아 가독성 하한(13px)에서도 육안 판독이 여전히 어렵다(`opt-e2e3-p26-compare.png`, `opt-e2e3-p26-prev-vs-new.png`). → **부분**.
- 주의: 런마다 LLM 번역문이 달라 페이지 간 텍스트가 다르므로, 직전 이미지와의 단순 픽셀 비교는 렌더 개선의 직접 증거가 아니다. 위 bbox 초과 측정과 육안 판정을 함께 사용했다.

### 6.4 회귀 (p1·p33)
- **p1(표지)**: `translation.json` 영역 **0개**, 원본 대비 변경 픽셀 **0 / 5,664,960**. 표지 제목 '山姫の実'·'好美 第3話'이 보존된다(육안 `opt-e2e3-p01-compare.png`). P0 해소 유지 ✅
- **p33(작가의 말)**: 영역 1개(bbox (180,2732)-(252,2784), `33` → `33`). 변경 픽셀 **1,927**(bbox (184,2741)-(247,2778)) = detect 원본 마스크 **1,251,120px의 0.154%**. 작가 서명·본문은 보존된다(육안 `opt-e2e3-p33-bottom.png`). P0 해소 유지 ✅
- 실패 페이지(8·11·14·16·19)는 모두 원본 폴백(픽셀 동일)으로 문서 완결성이 유지된다.

### 6.5 육안 요약

| 페이지 | 직전 결함 | 이번 판정 | 근거 |
|---|---|---|---|
| p1 | 제목 삭제 + 오버레이(P0) | **해결** | 영역 0, 변경 픽셀 0, `opt-e2e3-p01-compare.png` |
| p3 | 말풍선 경계 넘침, `ー` 잡음, 기호 영역 | **해결** | bbox 밖 0px, r7 199→11자, r13 미번역, `opt-e2e3-p03-compare.png` |
| p20 | 가장자리 텍스트 잘림 | **해결** | bbox 밖 최대 5.2px, 최소 여백 49px, `opt-e2e3-p20-*.png` |
| p26 | 작은 글자 판독 불가 | **부분** | 넘침 0px이나 단일 문자 영역은 여전히 작음, `opt-e2e3-p26-*.png` |
| p33 | 작가 글 삭제(P0) | **해결** | 변경 1,927px = 마스크 0.154%, `opt-e2e3-p33-bottom.png` |

## 7. TDD 준수 검증 (`docs/guides/TDD.md` 6장)

| 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러 경로/경계값 대응 테스트 | ✅ | `cargo test --workspace` **317 passed / 0 failed / 2 ignored**. 웨이브 4 대응: llm mock 23(`build_partial_messages`/`validate_partial` 부분 재번역 병합), render 29(`layout.rs`의 `clamp_to_page_keeps_partial_boxes_and_drops_offscreen`, `expand_bbox_stops_at_page_edges`, `expand_bbox_shares_gap_with_neighbour`, `choose_font_size_prefers_readable_floor_then_shrinks` 등), ml 102(`split_tall_regions` 밴드·빈 마스크·읽기 순서 등), server 90(`normalize_ocr_text_*` 4종, `symbol_only_ocr_text_is_not_translatable`, `process_page_skips_symbol_only_ocr_region`). |
| 구현을 베낀 무의미 테스트 아님 | ⚠️ 부분 | 테스트 이름과 단언 대상(경계·이웃·하한·빈 입력)은 행위 중심으로 확인했으나, 신규 테스트 전문을 전수 대조하지는 않았다. |
| 모델·네트워크·실제 `data/` 비의존 | ✅ | 유닛/통합은 temp dir·HTTP mock. 실제 모델·폰트 의존 2건만 `#[ignore]`(live_translate_short_lines, 폰트 필요 pipeline 테스트). |
| 빌더 보고에 Red→Green 증거 | ⚠️ 부분 | `docs/orchestration/README.md`: 50은 Red `layout 7 failed + 컴파일 2 + 통합 2 failed` → Green `29 passed/0 failed`로 실패 항목이 구체적. 49(최종 lib 66+mock 23=89/1 ignored), 51(ml 102, server 90/1 ignored)은 최종 Green 수치만 기록되어 **실패 테스트 이름/메시지가 남아있지 않다**. 영수증 원문과 테스트 매트릭스 전문은 대조하지 못했다. |
| `cargo test --workspace` 통과 | ✅ | **317 passed / 0 failed / 2 ignored** (직접 실행). UI 무변경 → trunk 미실행. |
| 실제 모델/네트워크 E2E 분리·기록 | ✅ | `#[ignore]` 라이브 테스트, `examples/`, 그리고 이 36p 실측 E2E(이 문서 + `optimization-e2e-data3.md`)로 기록. |

## 8. 잔여 병목·남은 결함·제안

1. **translate가 여전히 최대 병목(248.2s, 페이지 합의 81%)**: 1.53배 개선됐지만 재시도 19회·3회 시도 구조가 남는다. 부분 재번역이 같은 문자열을 반복 반환하는 경우(p8·p11·p16)가 다음 표적이다. 재시도 시 이전 응답 재사용 금지 지시가 실제로 지켜지는지, 동일 이슈 반복 시 다른 전략(문자 지목·분할 번역·해당 id만 별도 컨텍스트)으로의 전환이 필요하다.
2. **실패 페이지 집합 불안정(5p: 8·11·14·16·19)**: 수는 5로 고정이고 매 런 집합이 바뀐다(14·19는 연속 실패). 단일 실행으로는 분산을 알 수 없어 동일 페이지 반복 실행 측정이 필요하다.
3. **메모리 악화**: RSS 1.80→2.84GiB, peak footprint 3.58→5.61GiB. 렌더 레이아웃/측정 추가 할당 또는 실행 환경(동시 cargo 빌드·다른 워커) 영향 가능성이 있으나 이번 단일 측정으로 원인을 단정하지 않는다. 직전 5.28GiB였던 review1 수준으로 돌아간 것이라 회귀 여부를 재측정할 필요가 있다.
4. **p26 작은 글자**: bbox가 한 글자 폭이면 가독성 하한도 물리적으로 불가능하다. 영역 확장 상한(이웃·페이지) 완화나 폰트 최소 크기 정책 재검토가 필요하다.
5. **p1 표지 장식 텍스트 미번역**: 내용 손실은 없으나 제목은 일본어 그대로다. 번역 대상 여부는 제품 결정.
6. **속도-품질 균형 판정**: 속도(벽시계 1.48배, translate 1.53배)와 품질(p3/p20 해소, OCR 절감, P0 유지)이 함께 개선되어 AGENTS.md의 쌍 지표 원칙을 충족한다. 단 메모리 악화와 실패 집합 불안정은 후속 과제. **조건부 채택**을 권고한다.
7. **미검증/한계**: 단일 실행·단일 평가자, exit code 직접 캡처 실패(계약·summary로 도출), 직전 런의 DB가 정리되어 이전 bbox 기반 정량 비교 불가, UI `trunk build` 미실행(무변경), 서버 SSE 스모크 미실행(범위 아님).

## 9. 산출물

- 이 리뷰: `docs/reviews/optimization-e2e-review3.md`
- 원시 데이터: `docs/qa/optimization-e2e-data3.md`
- 실행 산출물(gitignored): `data/outputs/opt-bench4-20261218-193158/{run.log, out/, data/}`
- 시각 증빙(각 ≤1MB): `docs/qa/opt-e2e3-p01-compare.png`, `opt-e2e3-p03-compare.png`, `opt-e2e3-p03-top-orig-new-prev.png`, `opt-e2e3-p20-compare.png`, `opt-e2e3-p20-prev-vs-new.png`, `opt-e2e3-p26-compare.png`, `opt-e2e3-p26-prev-vs-new.png`, `opt-e2e3-p33-bottom.png`
- git 상태 변경·커밋 없음(코디네이터 담당). 소스/테스트/기존 `data/cache` 수정 없음.
