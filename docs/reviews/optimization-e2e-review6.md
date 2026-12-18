# 웨이브 7 콜드+웜 최종 E2E 검증 (review6)

**Change tier: 탐색.** 제품 코드·테스트·`Cargo.toml`·`scripts/**` 수정 없음. 실제 CLI 실행, 측정, 픽셀 분석, 리포트만 작성했다. 커밋·git 쓰기 없음(코디네이터 담당).
원시 데이터: `docs/qa/optimization-e2e-data6.md`. 실행 산출물(gitignored): `data/outputs/opt-bench7-20261218-214213/`.

## 0. 결론 요약

| 항목 | 기준선 (품질 벤치) | review5 콜드 / 웜1 / 웜2 | **콜드 (review6)** | **웜1 (review6)** | **웜2 (review6)** | 판정 |
|---|---|---|---|---|---|---|
| 총 벽시계 | 1,423.8 s | 205.42 / 24.02 / 9.60 s | **212.92 s** | **4.88 s** | **4.80 s** | 웜 ≤25 s 달성 (웜 목표 대비 5배 이상 여유) |
| 배율 vs 기준선 | 1.00x | 6.93 / 59.3 / 148x | **6.69x** | **291.8x** | **296.6x** | 웜 ≥50x 달성 |
| 성공/실패 | 26 / 10 | 35/1 · 36/0 · 36/0 | **36 / 0** | **36 / 0** | **36 / 0** | 콜드 실패 0 (review5 p14 실패 해소) |
| exit code | — | 2 · 0 · 0 | **0** | **0** | **0** | |
| translate 합계 | 176.2 s | 308.0 / 14.5 / 0.02 s | **329.6 s** | **0 ms** | **0 ms** | 웜 translate 0 (LLM 호출 0) |
| LLM 재시도/rescue | — | 검증경고 18 / rescue 5(실패 1) | 검증경고 25 / rescue 7(실패 0) | 0 / 0 | 0 / 0 | 콜드 재시도 증가, 실패는 0 |
| 캐시 히트 (translate) | — | 0/31 · 30/31 · 31/31 | 0 (force) | **36/36** | **36/36** | 전 페이지 fast path |
| **book_id** | — | 세 실행 모두 다름 | `ba3b69e8…` | **`ba3b69e8…` (동일)** | **`ba3b69e8…` (동일)** | **CLI 재사용 작동** (review5 미작동 해소) |
| 출력 완결성 | — | 36/36, CBZ 39, md/html 36 | 36/36, CBZ 39, md/html 36 | 동일 | 동일 | 완결 |
| 한자 잔존 (`ko`, 실질) | — | 0 | **0** | **0** | **0** | 유지 |
| 라틴 4자 이상 단어 잔존 | — | 15 토큰 | **0** | **0** | **0** | **목표 달성** (2~3자 4토큰은 허용 범위) |
| 최대 RSS / 피크 footprint | 2.08 / 3.53 GB | 1.70 GiB / 4.67 GiB | 2.16 GiB / 3.77 GiB | 1.07 GiB / 1.06 GiB | 1.05 GiB / 1.05 GiB | 콜드 RSS 증가 |

**핵심 판정**

1. **웜 목표 달성, 같은 book을 재사용하는 fast path가 CLI에서 실측으로 작동했다.** 콜드·웜1·웜2의 `book_id`가 모두 `ba3b69e8-1428-4ac4-b175-f3031a0c0439`로 같고, 웜1 로그에 `ingest: reusing book with identical input`이 찍혔다. 웜 36페이지 전부 `cache_hit_translate=true`이고 페이지 total_ms는 0~1 ms다. review5에서 "CLI 재실행에서 미작동"이던 문제가 해소됐다.
2. **웜 벽시계 4.88s / 4.80s.** 기준선 대비 291.8배 / 296.6배. review5 웜1(24.02 s, 경계선 값) 대비 4.9배 빠르다. 웜 실행이 번역·렌더를 바꾸지 않았다. 36장 webp 해시 묶음과 `translation.json`(생성 시각·source 제외)이 콜드와 동일하다.
3. **콜드 벽시계는 개선되지 않았다.** 205.42 s → 212.92 s (+3.7%). translate 합계 308.0 → 329.6 s (+7%). 검증 경고가 18 → 25회, rescue가 5 → 7회로 늘었다. 콜드 목표(기준선 대비 배율 개선)는 달성하지 못했다. 콜드 실패는 0이다.
4. **콜드 실패 0 (review5 p14 해소, 단 단일 표본).** review5 콜드에서 `ChineseMix`로 실패했던 페이지는 이번 콜드에서 성공했다. 이번 콜드에는 rescue가 7회 있었고 전부 성공했다. LLM 분산이므로 "안정화"라고 확정하기엔 표본이 1회다.
5. **라틴 잔존 4자 이상 단어 0.** review5의 15 토큰(`exposed`, `kadar`, `together`, `effect`, `hehe`, `pampetly`, 로마자 의성어)이 모두 사라졌다. 한자·실질 가나 잔존 0 유지.
6. **픽셀.** p1 변경 0px. p3 bbox 밖 0px. p20·p26은 bbox 밖 halo(최대 8.6 px / 6.7 px 이내)로 review5와 같다. p33은 `33`이 얇은 기본 서체에서 굵은 글자로 바뀌어 review5의 서체 회귀가 완화됐다(육안 부분 해결). p26 소형 말풍선 글자 가독성은 여전히 부분이다.

## 1. 스냅샷

- `git rev-parse HEAD`: **`5330064eb72d58ea282969cc09edcace9addb37f`**. 기대값 `b149cc4`와 다르지만, 그 사이 커밋(`5330064`)은 `docs/orchestration/README.md`와 61번 명세·영수증 3파일만 추가했다. `git diff --stat b149cc4 HEAD -- crates scripts Cargo.toml`이 빈 출력이므로 **제품 소스는 `b149cc4`와 동일**하다.
- `git status --short` 시작 시: 추적 파일 변경 없음. 미추적만 `.sakana/`, `docs/orchestration/receipts/61-reviewer-e2e-opt6.{err,json}`, `docs/orchestration/specs/61-reviewer-e2e-opt6.md`(다른 워커/코디네이터 산출물). 이번 작업으로 추가된 파일은 이 리포트, `docs/qa/optimization-e2e-data6.md`, `docs/qa/opt-e2e6-*.png`뿐이다.
- 시각: 2026-12-18 21:42 KST 시작. 콜드 21:42:30~21:46:03, 웜1·웜2 각 5초 내외(epoch 기록은 data6 §1).
- 입력: `~/Downloads/山姫の実 好美 第3話/01..36.webp` (36페이지, 1967~1983 × 2880).
- 환경: Apple M4 Pro, macOS (Darwin 27.3.0), ONNX EP 기본(CPU), LaMa `coarse` 기본. Ollama `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 적재 상태 그대로 사용.

## 2. 실행 명령

```bash
source "$HOME/.cargo/env"
cargo test --workspace --no-fail-fast > $D/workspace-test.log 2>&1       # TEST_EXIT=0
cargo build -p translate-jap-server --release --bin translate-jap       # BUILD_EXIT=0

D=data/outputs/opt-bench7-20261218-214213
export TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info
# 콜드 (fresh data dir, --force)
/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json > $D/run.log 2>&1          # EXIT=0
# 웜1 → 웜2 (같은 data dir, --force 없음, 순차)
… --out "$PWD/$D/out-warm1" --json > $D/run-warm1.log 2>&1                      # EXIT=0
… --out "$PWD/$D/out-warm2" --json > $D/run-warm2.log 2>&1                      # EXIT=0
```

서버(`translate-jap serve`)는 띄우지 않았다. 실행 중이던 `serve --port 8799`(PID 31590)는 다른 세션 소유로 보여 건드리지 않았고 현재도 떠 있다. Ollama도 그대로 두었다.

## 3. 테스트·빌드

### 3.1 워크스페이스 테스트
`cargo test --workspace --no-fail-fast`, exit 0.

| 바이너리 | passed | failed | ignored |
|---|---|---|---|
| core | 7 | 0 | 0 |
| llm lib | 88 | 0 | 1 |
| llm `llm_http_mock` | 31 | 0 | 0 |
| ml lib | 102 | 0 | 0 |
| render lib / `render_tests` | 26 / 17 | 0 / 0 | 0 / 0 |
| server lib | 89 | 0 | 1 |
| server bin | 5 | 0 | 0 |
| server `api_integration` | 12 | 0 | 0 |
| **합계** | **377** | **0** | **2** |

- ignored 2건: `contract_tests::live_translate_short_lines`(실제 Ollama 라이브), `pipeline::tests::process_page_overlapped_success_renders_done_with_clean_and_translation`(폰트 자산 필요). 둘 다 `#[ignore]`로 분리.
- review5 대비 +40 (337 → 377). 로그의 `warning` 0건.
- 간헐 실패: 이번 1회 실행에서는 없었다. 간헐성 판정에는 반복이 필요하므로 "해결 확인"이라고 쓰지 않는다.

### 3.2 릴리스 빌드
`cargo build -p translate-jap-server --release --bin translate-jap`: exit 0 (`build.log`에 `BUILD_EXIT=0`).
`trunk build`는 UI를 바꾸지 않아 실행하지 않았다.

## 4. 속도

### 4.1 벽시계·배율

| 구분 | 벽시계 | 기준선 대비 | review5 대비 | 성공/실패 | exit |
|---|---|---|---|---|---|
| 기준선 (품질 벤치) | 1,423.8 s | 1.00x | — | 26/10 | — |
| review5 콜드 | 205.42 s | 6.93x | — | 35/1 | 2 |
| review5 웜1 | 24.02 s | 59.3x | — | 36/0 | 0 |
| review5 웜2 | 9.60 s | 148x | — | 36/0 | 0 |
| **review6 콜드** | **212.92 s** | **6.69x** | **+3.7%** | **36/0** | **0** |
| **review6 웜1** | **4.88 s** | **291.8x** | **−79.7% (4.9배)** | **36/0** | **0** |
| **review6 웜2** | **4.80 s** | **296.6x** | **−50.0% (2.0배)** | **36/0** | **0** |

- CPU 시간: 콜드 user 279.6 s + sys 90.9 s. 웜1 user 4.37 s + sys 0.22 s. 웜2 user 4.35 s + sys 0.21 s.

### 4.2 단계별 합계 (ms)

| 단계 | review5 콜드 (35p 성공) | **review6 콜드 (36p)** | review5 웜1 | **review6 웜1** | review5 웜2 | **review6 웜2** |
|---|---|---|---|---|---|---|
| decode | 2,857 | 2,776 | 2,758 | **0** | 2,802 | **0** |
| detect | 24,804 | 24,638 | 638 | **0** | 635 | **0** |
| ocr | 26,453 | 25,858 | 26 | **0** | 19 | **0** |
| translate | 308,002 | 329,599 | 14,507 | **0** | 16 | **0** |
| inpaint | 46,770 | 47,798 | 1,459 | **0** | 1,394 | **0** |
| typeset | 7,352 | 6,303 | 3,817 | **0** | 3,807 | **0** |
| 페이지 total 합 | 370,704 | 390,234 | 23,415 | **0** | 8,928 | **2** |

- 콜드 translate 분포: P50 8.75 s / P95 19.82 s / max 20.47 s (review5 P50 8.9 / P95 17.0 / max 29.9).
- 웜 translate: 페이지당 0 ms, LLM 호출 0.

### 4.3 book_id·fast path 근거
- 콜드·웜1·웜2 `book_id` 모두 `ba3b69e8-1428-4ac4-b175-f3031a0c0439`. `$D/data/books/`에 book 1개.
- 웜1 로그: `INFO ingest: reusing book with identical input book_id=ba3b69e8-…`.
- 웜1·웜2 36 페이지 전부 `cache_hit_translate=true`, decode/detect/ocr/translate/inpaint/typeset이 전부 0 ms (페이지 total 0~1 ms). 이는 완료 페이지 fast path(`process_page_work` 즉시 성공)가 CLI 경로에서 작동했다는 뜻이다.
- 웜 1회 벽시계 4.88 s에는 프로세스 기동, ONNX 세션 로드, 36장 `translated.cbz`·문서 재생성이 포함된다. 페이지 처리 자체는 1 ms 미만이다.

### 4.4 메모리
- 콜드: RSS 2.16 GiB, 피크 footprint 3.77 GiB. review5 콜드(1.70 / 4.67 GiB)와 비교하면 RSS는 증가하고 footprint는 감소했다. 측정 방식이 같은지 확인하지 않았으므로 원인 판단은 보류한다.
- 웜1: RSS 1.07 GiB, footprint 1.06 GiB. 웜2: RSS 1.05 GiB, footprint 1.05 GiB.

## 5. 출력 완결성·실패·품질

### 5.1 출력 완결성

| 산출물 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| `pages/*.webp` | 36 | 36 | 36 |
| `translated.cbz` 엔트리 | 39 | 39 | 39 |
| `translation.json` pages / regions | 36 / 473 | 36 / 473 | 36 / 473 |
| `translation.md` 섹션 / `translation.html` section | 36 / 36 | 36 / 36 | 36 / 36 |
| 실패 페이지 원본 폴백 | 없음 | 없음 | 없음 |
| exit code | 0 | 0 | 0 |

- 페이지 webp 36장 해시 묶음이 세 실행 모두 같다. `translation.json`은 `generated_at`·`source`를 빼면 세 실행이 동일하다. 웜 출력은 콜드와 같은 번역·렌더다.

### 5.2 실패·재시도·rescue (콜드 로그)

- 실패 0. `page.failed`/`FAILED` 로그 0건.
- 검증 재시도 경고 25회, `after retries` 7회, rescue 시작 7회, rescue 성공 7회, 실패 0회. rescue 호출 수는 1·2·2·2·3·2·2 (합 14).
- 구제된 이슈 예: `ChineseMix 장买东西를…`, `ChineseMix 옷 아래에...那样的인 게…`, `ChineseMix 에...?거짓...吗...`, `ChineseMix 애俩의 엄마…`, `JapaneseRemains/ChineseMix 이렇게 거리에 서서 축제의来往을眺めとる것도`. 이번 콜드에서 `LatinRemains` 경고는 2회(`biraz`, `pampetly`)이며 둘 다 재시도 1회에서 해소된 것으로 보인다(같은 페이지 최종 `ko`에 라틴 4자 이상 0).
- 웜1·웜2: 검증·rescue·실패 0 (LLM 호출 0).
- p14(idx 13): review5 콜드 실패 페이지. 이번 콜드에서 성공했고 최종 `ko`에 한자 0. 로그가 페이지 번호를 찍지 않아 rescue 7건 중 어느 것이 p14인지는 확정하지 못했다.

### 5.3 한자·가나·라틴 잔존 (`translation.json` `ko`)

| 실행 | 실질 한자·가나 | `・`/`ー` 혼입 | 라틴 4자 이상 단어 | 라틴 2~3자 (허용) |
|---|---|---|---|---|
| review5 콜드 | 0 | 3 영역 | 15 토큰 | — |
| **review6 콜드** | **0** | 1 영역 (p17 `지・・・메・・・야・・・`) | **0** | 4 (`wN` p21, `he` p25×2, `ee` p28) |
| **review6 웜1** | **0** | 1 | **0** | 4 (동일) |
| **review6 웜2** | **0** | 1 | **0** | 4 (동일) |

- 한자 잔존 목표(0): 달성. 라틴 4자 이상 목표(0): 달성 (review5 15 토큰 → 0).
- 2~3자 라틴 4토큰은 목표 정의상 허용이다. `he`는 review5의 `hehe` 잔존이 줄어든 형태로 보이지만 원문과 대응을 확인하지는 않았다.
- `지・・・메・・・야・・・`(p17)는 한자·가나가 아닌 가운뎃점이다. 품질 항목으로만 남긴다.
- 기호 전용 영역 13개는 `ko` 공백(jp=None) 설계 그대로다.

### 5.4 픽셀·bbox·육안

| 페이지 | 픽셀 (콜드 = 웜) | 육안 판정 | 판정 |
|---|---|---|---|
| **p1 표지** | 영역 0, 변경 0 px | 원본과 동일 | ✅ 유지 (회귀 없음) |
| **p3 넘침·소형 32px 확장** | 14영역, bbox 밖 변경 0 px, 가장자리 여백 122 px | 말풍선 번역이 말풍선 안에 배치, 넘침·이웃 침범 육안 없음. 소형 확장으로 인한 악화 없음 | ✅ 해결 |
| **p20 가장자리·halo·라틴** | 16영역, bbox 밖 5,200 px (최대 8.57 px), 가장자리 여백 24 px | 잘림 없음. `exposed`·로마자 의성어 소멸(라틴 0). 흰색 치환 영역(인페인트 흰 패치)은 review5와 같이 남음 | ⚠️ 부분 (라틴 해결, 흰 패치 잔존) |
| **p26 소형 말풍선 가독성** | 22영역, bbox 밖 2,180 px (최대 6.73 px), 가장자리 여백 139 px | 말풍선 배치 양호, 이웃 침범 없음. 소형 말풍선 글자는 여전히 작아 가독성은 제한적. 18 px 하한 효과는 픽셀로 측정하지 않음 | ⚠️ 부분 (배치 해결, 글자 가독성 개선 미확인) |
| **p33 `33` bold 서체** | 영역 1, 변경 1,678 px (bbox 내 43.4%), bbox 밖 0 | review5 얇은 기본 서체 → 이번에는 굵은 고딕 계열로 `33` 굵기가 회복됨. 원본의 둥근 굵은 디스플레이 서체 원형은 재현되지 않음 | ⚠️ 부분 개선 (굵기 회복, 서체 원형 불일치) |

- 크롭: `docs/qa/opt-e2e6-p01-compare.png`(332 KB), `opt-e2e6-p03-compare.png`(375 KB), `opt-e2e6-p20-compare.png`(431 KB), `opt-e2e6-p26-compare.png`(459 KB), `opt-e2e6-p33-compare.png`(6 KB). 좌 원본, 우 번역본(빨간 상자 = region bbox, 분석용 주석).
- p33 변경 px는 review5(1,751) 대비 −73 px. bbox 내 비율은 45.8% → 43.4%.

## 6. TDD 체크리스트 (`docs/guides/TDD.md` 6장)

| 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API·에러·경계값 테스트 | ✅ | wave7 테스트 확인(로그 `ok`): `validate::tests::latin_remains_rejects_ascii_words_of_four_or_more_letters`, `validate::tests::latin_remains_allows_short_tokens_digits_symbols_and_hangul`, `client::tests::rescue_budget_is_three_temperatures_and_twelve_calls_per_page`, `translate_page_rescue_calls_are_capped_per_page`, `translate_page_rescue_exhausted_returns_validation_error_attempts_3`, `prompt::tests::prompt_version_is_v3_for_latin_rule`, `layout::tests::readable_floor_is_raised_only_for_small_regions`. 경계(2~3자 허용, 4자 거부)와 실패(exhausted) 경로가 모두 있다. |
| 구현을 베낀 무의미한 테스트 아님 | ⚠️ 미확인 | 테스트 본문을 전수 대조하지 않았다. 이름은 행위 중심이다. |
| 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않음 | ✅ (ignore 제외 기준) | 실행된 테스트 중 실제 Ollama·폰트 의존은 `#[ignore]` 2건뿐이다. 단 테스트 본문 대조는 하지 않았다. |
| 빌더 보고의 Red→Green 증거 | ⚠️ 미확인 | 워커 영수증·Red 로그를 열람하지 않았다. 판정 보류. |
| `cargo test --workspace` 통과 | ✅ | 377 passed / 0 failed / 2 ignored, exit 0. UI 변경 없음 → `trunk build` 미실행. |
| 실제 모델/네트워크 E2E 분리·기록 | ✅ | `#[ignore]` 2건으로 분리. 실제 E2E는 CLI 실행 3회(콜드 1, 웜 2)로 기록(data6). |

## 7. 50배 목표 구성요소별 최종 판정

| 구성요소 | 근거 | 판정 |
|---|---|---|
| **웜 CLI book 재사용** | 세 실행 `book_id` 동일(`ba3b69e8`), 웜1 로그 `reusing book with identical input` | ✅ 달성 (review5 ❌ 해소) |
| **웜2 (재실행)** | 4.80 s, 296.6배, LLM 0 | ✅ 달성 |
| **웜1 (재실행)** | 4.88 s, 291.8배 (review5 24.02 s 경계선 대비 해소) | ✅ 달성 |
| **fast path (완료 페이지 재사용)** | 36/36 `cache_hit_translate=true`, 페이지 total 0~1 ms, decode·detect·OCR·inpaint 0 | ✅ 실측 작동 (review5 ❌ 해소) |
| **콜드 벽시계** | 212.92 s, 6.69배 (review5 6.93배보다 3.7% 느림) | ❌ 개선 없음. 콜드 목표는 미달성 |
| **inpaint (웜 clean bg 캐시)** | 웜 0 ms (fast path가 inpaint까지 건너뜀). 콜드 47.8 s | ✅ 웜 측면 달성, 콜드는 개선 없음 |
| **품질 결함: 콜드 실패** | 콜드 실패 0 (review5 1건 해소). 단 표본 1회 | ✅ 이번 실행 기준 (안정성은 단일 표본) |
| **품질 결함: 한자 잔존** | 0 (review5 0, 유지) | ✅ |
| **품질 결함: 라틴 잔존** | 4자 이상 0 (review5 15 토큰 해소). 2~3자 4토큰은 허용 | ✅ |
| **품질 결함: p33 서체** | 굵기 회복, 서체 원형 불일치 | ⚠️ 부분 개선 |
| **품질 결함: p26 소형 가독성** | 배치 양호, 글자 크기 개선은 픽셀로 미확인 | ⚠️ 부분 |
| **품질 결함: p20 흰 패치** | halo 최대 8.6 px, 잘림 없음, 흰 패치 잔존 | ⚠️ 부분 |

**종합:** "웜 재실행 50배" 목표는 **달성**했다(4.8~4.9 s, 290배 이상). 그 근거는 book 재사용과 완료 페이지 fast path가 CLI에서 실측으로 작동한 것이다. 번역 캐시만으로 얻은 결과가 아니다. 콜드 벽시계는 개선되지 않았고(212.92 s), 콜드 실패 0·라틴 잔존 0·한자 잔존 0은 이번 1회 실행 결과다.

## 8. 잔여 한계·제안

1. **콜드 속도.** 콜드 translate 329.6 s가 review5보다 늘었다(검증 재시도 25회, rescue 7회). 콜드 목표를 다시 잡으려면 LLM 호출 수 자체(페이지당 호출 횟수)나 병렬성 정책을 봐야 한다. 설정 변경은 코디네이터 판단 사항이다.
2. **콜드 단일 표본.** 콜드 1회, 웜 2회. 콜드 실패 0·p14 해소는 LLM 분산으로 바뀔 수 있다. 신뢰구간이 필요하면 콜드를 2~3회 반복해야 한다.
3. **rescue 로그에 page_idx 없음.** 구제된 페이지를 일부만 특정할 수 있다. rescue 로그에 `page_idx`를 추가하는 것을 제안한다(소스 변경, 코디네이터 판단).
4. **p20 흰 패치.** 인페인트 결과가 흰색으로 치환된 영역이 남아 있다. 마스크 확장·bbox 과대 추정 여부는 이번 범위에서 확정하지 못했다.
5. **p26 소형 말풍선 글자 크기.** 18 px 하한 효과를 픽셀로 측정하지 않았다. 글자 높이 측정(OCR 없이 렌더 메타데이터 출력)을 추가하면 판정 근거가 생긴다.
6. **p33 서체.** 굵기는 회복됐지만 원본 디스플레이 서체 원형과 다르다. 작가 글 영역을 원본 글자 굵기 상속 또는 제외하는 규칙이 여전히 후보다.
7. **p17 `・`/`ー` 혼입.** 한자는 없지만 한국어 문장에 가운뎃점이 섞인다. 기호 정규화 규칙을 번역 후처리에 추가할지 검토한다.
8. **프로세스.** `translate-jap serve --port 8799`(PID 31590)가 다른 세션 소유로 계속 떠 있다. 건드리지 않았다.

## 9. 산출물

- 이 리포트: `docs/reviews/optimization-e2e-review6.md`
- 원시 데이터: `docs/qa/optimization-e2e-data6.md`
- 육안 비교: `docs/qa/opt-e2e6-p01-compare.png`, `opt-e2e6-p03-compare.png`, `opt-e2e6-p20-compare.png`, `opt-e2e6-p26-compare.png`, `opt-e2e6-p33-compare.png`
- 실행 산출물(gitignored): `data/outputs/opt-bench7-20261218-214213/` (`out/`, `out-warm1/`, `out-warm2/`, `data/`, `run*.log`, `analysis/`, `workspace-test.log`)
- 소스·테스트·`Cargo.toml`·`scripts/**`·기존 `data/cache/`·모델·`opt-bench4/5/6` 데이터: 수정 없음. 커밋·git 쓰기 없음.

## 10. 한계 요약
- 콜드 1회, 웜 2회. 간헐성 판정 불가.
- 웜 값은 book 재사용 + 완료 페이지 fast path 경로의 측정이다. 콜드는 `--force`라 캐시를 무시한 경로다.
- 육안 판정은 PNG 크롭 기준이며 글자 크기는 픽셀로 측정하지 않았다.
- 워커 Red→Green 증거와 테스트 본문 대조는 이번 탐색 범위에서 확인하지 않았다.
