# 웨이브 6 콜드+웜 최종 E2E 검증 (review5)

**Change tier: 탐색.** 제품 코드·테스트·`Cargo.toml`·`scripts/**` 수정 없음. 실제 CLI 실행, 측정, 픽셀 분석, 리포트만 작성했다. 커밋·git 쓰기 없음(코디네이터 담당).
원시 데이터는 `docs/qa/optimization-e2e-data5.md`에 있다.

## 0. 결론 요약

| 항목 | 기준선 (품질 벤치) | review4 (웨이브 5) | **콜드 (review5)** | **웜1 (review5)** | **웜2 (review5)** | 판정 |
|---|---|---|---|---|---|---|
| 총 벽시계 | 1,423.8s | 219.27s (콜드) / 88.94s (웜) | **205.42s** | **24.02s** | **9.60s** | 웜1·웜2 목표 달성 |
| 배율 vs 기준선 | 1.00x | 6.49x / 16.0x | **6.93x** | **59.3x** | **148x** | 웜 ≥50x 달성 (웜1 경계선) |
| 성공/실패 | 26 / 10 | 36 / 0 / 35 / 1 | **35 / 1 (p14)** | **36 / 0** | **36 / 0** | 콜드 실패 0 목표 **미달** |
| exit code | — | 0 / 2 | **2** | **0** | **0** | 실패 있으면 2 (계약 준수) |
| translate 합계 | 176.2s | 335.5s (콜드) / 62.4s (웜) | **308.0s** | **14.5s** | **0.02s** | 콜드 −8%, 웜 translate ≈0 |
| 캐시 히트 (영역 있는 31 페이지) | — | 0 / 19(35 중) | 0 / 31 | **30 / 31** | **31 / 31** | 웜 히트율 목표 충족 |
| 출력 완결성 | — | 36/36, CBZ 39 | pages 36 (p14 원본 폴백), CBZ 39, md/html 36 | 36/36, CBZ 39, md/html 36 | 36/36, CBZ 39, md/html 36 | 완결 |
| 한자 잔존 (실질, `ko`) | — | 6영역 | **0** | **0** | **0** | 목표 달성 (review4 6영역 소멸) |
| 라틴 잔존 | — | `exposed` (콜드 p20) | 15 토큰 (p20 로마자 SFX 포함) | 15 (캐시 동일) | 15 | 미해결 (신규 아님, 캐시 재사용) |
| 최대 RSS / 피크 footprint | 2.08GB / 3.53GB | 1.75GiB / 4.51GiB | **1.70GiB / 4.67GiB** | 1.07GiB / 1.40GiB | 0.86GiB / 1.34GiB | 콜드 footprint 소폭 증가 |

**핵심 판정**

1. **웜 50배 목표 달성 (웜1 24.02s ≤ 25s, 59.3배; 웜2 9.60s, 148배).** review4 웜(88.94s, 16배)에서 개선. 달성 근거는 **번역 캐시 히트**다. 웜1은 콜드에서 실패했던 p14 한 페이지만 LLM을 호출했고(14.5s), 웜2는 LLM 호출이 0이다. 웜1 수치는 25s 경계에 가까운 단일 표본이다.
2. **배치 fast path는 CLI 재실행에서 작동하지 않았다.** 콜드·웜1·웜2 `batch finished`의 `book_id`가 모두 다르다(`01701b99…`, `b1c14710…`, `cf321e5f…`). 웜 속도는 fast path가 아니라 번역 캐시와 detect/OCR/inpaint 캐시 덕분이다. 같은 book을 재사용하는 fast path는 단위 테스트(`translate_book_warm_run_fast_paths_every_rendered_page`, 0.06s, 통과)로만 근거가 있다.
3. **콜드 실패 0 목표는 미달.** 콜드에서 p14(idx 13) 1페이지가 `ChineseMix`(`축제의来往을`)로 3회 시도와 rescue 2회 후에도 실패해 원본 폴백(exit 2)됐다. review4 콜드(실패 0)와 달라졌다. 웜1에서는 같은 페이지가 rescue로 성공했다. LLM 출력 분산이 원인인지 단일 표본이라 확정할 수 없다.
4. **한자 잔존 제거 확인.** 콜드·웜1·웜2 `translation.json`의 `ko`에서 한자·가나 잔존 0(review4 6영역 소멸). 기호 `・`/`ー`가 남은 영역은 4개(§5.1)이며 한자가 아니다.
5. **콜드 벽시계는 개선이 작다.** 219.27s → 205.42s(−6.3%). translate 합계 335.5s → 308.0s(−8%). 콜드 기준 목표는 달성하지 못했다. 기준선 대비 6.93배.
6. **픽셀 판정.** p1은 변경 0(원본과 동일). p3·p26은 bbox 밖 변경 px가 0 또는 halo(6.7px 이하) 수준이다. p20은 bbox 밖 5,200px, 최대 8.6px 이내로 인페인트 halo 수준이고 가장자리 여백 24px로 잘림은 없다. p33은 bbox 내 45.8%가 바뀌었는데, 육안상 원본 굵은 `33` 서체가 얇은 기본 서체로 재조판되었다(내용 보존, 서체 보존 실패).

## 1. 스냅샷

- `git rev-parse HEAD`: **`07c0ba8191b20bfcbac01c7a16c62f597c28a630`** (기대값과 일치).
- `git status --short`: 추적 파일 변경 없음. 미추적만 존재 — `.sakana/`, `docs/orchestration/receipts/57-reviewer-e2e-opt5.{err,json}`, `docs/orchestration/specs/57-reviewer-e2e-opt5.md`(다른 워커/코디네이터 산출물, 이번 작업과 무관). 이번 작업으로 추가된 파일은 `docs/reviews/optimization-e2e-review5.md`, `docs/qa/optimization-e2e-data5.md`, `docs/qa/opt-e2e5-p{01,03,20,26,33}-compare.png`, gitignored `data/outputs/opt-bench6-20261218-202559/`뿐이다.
- 시각: 작성 시작 2026-12-18 20:24 KST. 콜드 20:26:02~20:29:27, 웜1 20:29:47~20:30:11, 웜2 20:30:11~20:30:20 KST(`cold_start.txt`/`warm1_start.txt` 등 epoch 기록).
- 입력: `~/Downloads/山姫の実 好美 第3話/01..36.webp` (36페이지, 1967~1983×2880).
- 환경: Apple M4 Pro, macOS (Darwin 27.3.0), ONNX EP 기본(CPU), LaMa `coarse` 기본. Ollama `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 적재 상태(llama-server PID 68327)를 그대로 사용했다. `/api/ps` 확인: 모델 로드됨.

## 2. 실행 명령

```bash
source "$HOME/.cargo/env"
cargo test --workspace --no-fail-fast > …/workspace-test.log 2>&1   # TEST_EXIT=0
cargo build -p translate-jap-server --release --bin translate-jap     # Finished, 12.03s (경고 없음)

D=data/outputs/opt-bench6-20261218-202559
# 콜드 (fresh data dir, --force)
TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info \
  /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1            # EXIT=2
# 웜1 → 웜2 (같은 data dir, --force 없음, 순차 실행)
… --out "$PWD/$D/out-warm1" --json > "$D/run-warm1.log" 2>&1                          # EXIT=0
… --out "$PWD/$D/out-warm2" --json > "$D/run-warm2.log" 2>&1                          # EXIT=0
cargo test -p translate-jap-server translate_book_warm_run_fast_paths_every_rendered_page   # 1 passed
```

서버(`translate-jap serve`)는 띄우지 않았다. 포트 8799의 기존 `serve`(PID 31590)는 다른 세션 소유로 보여 건드리지 않았다. Ollama도 그대로 두었다.

## 3. 테스트·빌드

### 3.1 워크스페이스 테스트
`cargo test --workspace --no-fail-fast`, exit 0.

| 바이너리 | passed | failed | ignored |
|---|---|---|---|
| core | 7 | 0 | 0 |
| llm lib | 72 | 0 | 1 |
| llm `llm_http_mock` | 29 | 0 | 0 |
| ml lib | 102 | 0 | 0 |
| render lib / `render_tests` | 12 / 17 | 0 / 0 | 0 / 0 |
| server lib | 81 | 0 | 1 |
| server bin | 5 | 0 | 0 |
| server `api_integration` | 12 | 0 | 0 |
| **합계** | **337** | **0** | **2** |

- ignored 2건은 실제 Ollama 라이브(`live_translate_short_lines`)와 폰트 필요 파이프라인 테스트(`process_page_overlapped_success_renders_done_with_clean_and_translation`)이며 `#[ignore]`로 분리되어 있다.
- 로그에 `warning` 문자열 0건. 이번 실행은 1회이며, review4에서 나온 ml 테스트 간헐 실패(`build_session_missing_path_returns_missing_model`)는 재현되지 않았다. 다만 간헐성 판정에는 여러 번의 실행이 필요하므로 "해결 확인"이라고 쓰지 않는다. 커밋 `a1e7788`(환경변수 변경 테스트 직렬화)이 그 수정이다.
- review4 대비 테스트 수는 334 → 337 (+3)이다.

### 3.2 릴리스 빌드
`cargo build -p translate-jap-server --release --bin translate-jap`: 12.03s, 종료 0. 전체 빌드 로그에서 경고를 검사하지 않고 마지막 5줄만 캡처했다. 경고 0 판정은 워크스페이스 테스트 로그(디버그 빌드, `warning` 0건)로 대신한다. `trunk build`는 UI를 바꾸지 않아 실행하지 않았다.

### 3.3 `translate_book_warm_run_fast_paths_every_rendered_page`
`1 passed; 0 failed`, 0.06s. 단위 근거일 뿐 CLI 실측 근거는 아니다(§4.3).

## 4. 속도

### 4.1 벽시계·배율

| 구분 | 벽시계 | 기준선 대비 | review4 대비 | 성공/실패 | exit |
|---|---|---|---|---|---|
| 기준선 (품질 벤치) | 1,423.8s | 1.00x | — | 26/10 | — |
| review4 콜드 | 219.27s | 6.49x | 1.00x | 36/0 | 0 |
| review4 웜 | 88.94s | 16.0x | 1.00x | 35/1 | 2 |
| **review5 콜드** | **205.42s** | **6.93x** | **−6.3%** | **35/1** | **2** |
| **review5 웜1** | **24.02s** | **59.3x** | **−73%** | **36/0** | **0** |
| **review5 웜2** | **9.60s** | **148x** | **−89%** | **36/0** | **0** |

- 웜 목표 ≤25s (50배 ≈ 28.5s): **웜1 24.02s 달성, 웜2 9.60s 달성.** 웜1은 25s 경계선이라 여러 번 측정하면 넘을 수도 있다.
- CPU 시간: 콜드 user 289.1s + sys 109.6s, 웜1 user 11.6s + sys 1.5s, 웜2 user 11.5s + sys 1.4s.

### 4.2 단계별 합계 (ms)

| 단계 | review4 콜드 (36p) | **review5 콜드 (35p 성공)** | review4 웜 (35p) | **review5 웜1 (36p)** | **review5 웜2 (36p)** |
|---|---|---|---|---|---|
| decode | 2,801 | 2,857 | 2,901 | 2,758 | 2,802 |
| detect | 27,258 | 24,804 | 714 | 638 | 635 |
| ocr | 28,310 | 26,453 | 60 | 26 | 19 |
| **translate** | **335,521** | **308,002** | **62,414** | **14,507** | **16** |
| inpaint | 51,325 | 46,770 | 1,550 | 1,459 | 1,394 |
| typeset | 6,587 | 7,352 | 4,975 | 3,817 | 3,807 |
| 페이지 total 합 | 401,747 | 370,704 | 72,313 | 23,415 | 8,928 |

translate 분포: 콜드 P50 8.9s / P95 17.0s / max 29.9s(p25). 웜1 P50 1.0ms / P95 3ms / max 14.5s(p14, LLM 호출 1건). 웜2 max 2ms.

### 4.3 50배 목표 구성요소별 판정

| 구성요소 | 근거 | 판정 |
|---|---|---|
| 웜 재실행 벽시계 ≤25s (≥50배) | 웜1 24.02s (59.3배), 웜2 9.60s (148배) | ✅ 달성 (웜1은 경계선) |
| 웜 translate ≈0 | 웜1 14.5s (미스 1 페이지), 웜2 16ms | ✅ 달성 (웜2), 웜1은 실패 페이지 1건의 LLM 호출 |
| 번역 캐시 히트 | 웜1 30/31, 웜2 31/31 (영역 있는 페이지 기준) | ✅ |
| 배치 fast path (같은 book 재사용) | 세 실행의 book_id가 모두 달라 CLI 재실행에서 미작동. 단위 테스트 0.06s 통과 | ❌ 실측 미작동, 속도 향상의 근거가 아님 |
| inpaint (웜 clean bg 캐시) | 웜 inpaint 합계 1.4~1.5s (콜드 46.8s) | ✅ 캐시 효과 확인 |
| 콜드 벽시계 | 205.42s (review4 219.27s 대비 −6.3%, 기준선 대비 6.93배) | ❌ 개선 폭이 작고 실패 1건 발생 |
| 품질 결함 (실패·한자·라틴·서체) | 콜드 p14 실패, 라틴 15 토큰, p33 서체 치환 | ⚠️ 잔여 결함 있음 (§5) |

**결론:** 웜 50배 목표는 **번역 캐시 히트 경로로 달성**했다. 배치 fast path는 실측에서 작동하지 않았고, 이번 달성에 기여하지 않았다. 콜드 개선은 작고 실패가 1건 생겼다.

### 4.4 메모리
- 콜드: RSS 1.70GiB, 피크 footprint 4.67GiB (review4 1.75GiB / 4.51GiB 대비 footprint +3.5%).
- 웜1: RSS 1.07GiB, footprint 1.40GiB. 웜2: RSS 0.86GiB, footprint 1.34GiB.

## 5. 출력 완결성·실패·품질

### 5.1 출력 완결성

| 산출물 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| `pages/*.webp` | 36 | 36 | 36 |
| `translated.cbz` 엔트리 | 39 (webp 36) | 39 | 39 |
| `translation.json` pages / regions | 36 / 473 | 36 / 473 | 36 / 473 |
| `translation.md` `## ` 섹션 | 36 | 36 | 36 |
| `translation.html` `<section` | 36 | 36 | 36 |
| 실패 페이지 원본 폴백 | p14 (원본과 변경 px 0 확인) | 없음 | 없음 |
| exit code | 2 | 0 | 0 |

### 5.2 실패·재시도·rescue (로그 기준)

- **콜드**: 검증 재시도 경고 18회, `after retries` 5회, rescue 5회 (성공 4, 실패 1). 실패는 `page 14 FAILED: … after 3 attempt(s)` 1건. 마지막 이슈 `ChineseMix { id: 9, text: "이렇게 거리에 서서 축제의来往을 바라보는 것도" }`, rescue는 2회 호출 후 `failed_ids=[9]`로 끝났다.
- 콜드 rescue 성공 사례(회복된 id 9): 로그상 `recovered 3/3`, `1/1`, `4/4`, `1/1`. 페이지 번호는 rescue 로그에 없어 실패 페이지(p14) 외에는 확정하지 못했다.
- **웜1**: 검증 재시도 2회, `after retries` 1회(p14), rescue 1회: `remaining=[9, 20] → succeeded recovered=2`. 실패 0.
- **웜2**: 재시도·rescue 0, 실패 0.
- review4의 "콜드 실패 0" 대비 **1건 회귀**. 웜 실패(review4 p24)는 이번에 없었다. 콜드·웜 모두 같은 번역 캐시 안에서 결과가 달라지는 LLM 분산이 원인으로 보이지만, 단일 실행이라 확정하지 못했다.

### 5.3 한자·가나·라틴 잔존 (텍스트, `quality.py`)

| 실행 | 실질 한자·가나 잔존 (`ko`) | 기호 `・`/`ー` 잔존 | 라틴 단어 잔존 |
|---|---|---|---|
| review4 콜드 | 6영역 | — | `exposed` (p20) |
| **review5 콜드** | **0** | 3 (p17, p18, p30) | 15 토큰 (p4, p6, p19, p20×9, p21, p25, p27) |
| **review5 웜1** | **0** | 4 (+ p14 `최고ー♪`) | 15 (캐시 동일) |
| **review5 웜2** | **0** | 4 | 15 |

- 한자 잔존 목표(0): ✅ 달성. review4 실질 한자 잔존 6영역(`going给出的`, `人来人往`, `암퇘지가效했나♪`, `想起来하니까`, `애俩의` 등)이 모두 소멸했다.
- 라틴 잔존: p20은 `exposed`와 로마자 의성어(`Fuu taao... oo... mes...oooo`, `quee...queuu♡ queee♡♡`)가 남았다. p4 `kadar`, p6 `together`, p19 `effect`, p21 `wN`, p25 `hehe`, p27 `pampetly`도 남았다. 검증기 규칙이 라틴 단어를 허용하기 때문이다. 이것은 review4 이후 새로 생긴 결함이 아니고 캐시가 재사용한 결과다.
- 기호 `ー`·`・`가 한국어 문장에 섞인 영역(p14 `최고ー♪`, p17 `야・・・똥・・・메・・・`, p18 `자ー...님...`, p30 `오ー`)은 한자·가나 검증 대상은 아니지만 품질 항목으로 남긴다.

### 5.4 픽셀·bbox·육안 (review4 누락 항목)

| 페이지 | 픽셀 측정 (콜드 = 웜) | 육안 판정 (PNG) | 판정 |
|---|---|---|---|
| **p1 표지** | 영역 0, 변경 0px (0.000%) | 원본과 동일, 제목 보존 | ✅ 해결 (유지) |
| **p33 작가 글** | 영역 1 (`33 => 33`), 변경 1,751px (0.031% of page, bbox 내 45.8%), bbox 밖 0 | 내용은 보존되나 원본 굵은 `33` 서체가 얇은 기본 서체로 재조판되어 시각 회귀 | ⚠️ 부분 (내용 보존, 서체 보존 실패) |
| **p3 넘침·OCR r7** | 14영역, bbox 밖 변경 0px, 가장자리 여백 122px | 말풍선 번역 대부분 배치, r7 `때로는 밤이 되어도`(축약 유지), 넘침 없음 | ✅ 해결 |
| **p20 가장자리·잘림** | 16영역, bbox 밖 5,200px (최대 8.57px halo), 가장자리 여백 24px | 잘림 없음. 로마자/영문 잔존(`exposed`, `Fuu taao…`), 일부 말풍선 배경이 흰색으로 치환된 영역이 많음 | ⚠️ 부분 (잘림 해결, 라틴 잔존) |
| **p26 가독성** | 22영역, bbox 밖 2,180px (최대 6.73px), 가장자리 여백 139px | 대부분 번역 배치. 소형 말풍선(면적 약 2,700~4,000px) 글자가 작아 가독성 낮음 | ⚠️ 부분 (글자 크기 미해결) |

크롭 파일: `docs/qa/opt-e2e5-p01-compare.png`(332KB), `opt-e2e5-p03-compare.png`(376KB), `opt-e2e5-p20-compare.png`(432KB), `opt-e2e5-p26-compare.png`(460KB), `opt-e2e5-p33-compare.png`(6KB). 좌 원본, 우 번역본(빨간 상자 = region bbox, 분석용 주석).

웜1·웜2의 픽셀은 콜드와 동일했다(같은 번역 캐시와 같은 렌더). 웜 실행으로 육안 품질이 바뀌지 않았다.

### 5.5 rescue로 새로 성공한 페이지 표본
- 웜1 p14, id 9: `이렇게 거리 위에 서서 축제의 드나드는 사람들을 바라보는 것도` (jp `こうして通りに立って祭りの往来を眺めとるのも`). 한자 없음, 의미 자연스러움.
- 웜1 p14, id 20: `살짝살짝 시선을 옮기며...` (jp `チラチラ見ていく...`). 양호.
- 콜드 번역문 표본(한자 혼입 없음): `장보기를 잊을 정도로`(p3 id 2)와 `자, 다음 이곳은...♪`(p11 id 3)는 rescue 로그의 실패 문장(`장买东西를…`, `자, 다음这里是…♪`)과 원문으로 대응된다. `기분이... 좋아서...♡ 흐음`(p26)은 rescue 대상이었는지 로그로 확정하지 못했다.

## 6. TDD 체크리스트 (`docs/guides/TDD.md` 6장)

| 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러/경계값에 대응하는 테스트 | ✅ | 한자 검증 테스트(`crates/llm/src/validate.rs`: `detect_chinese_mix`, `detect_chinese_mix_any_hanja_is_mix`, `detect_chinese_mix_regression_from_logs`, `validate_flags_exact_threshold_chinese_mix` 등), rescue 메시지 테스트(`crates/llm/src/client.rs`: `correction_message_chinese_mix_asks_hangul_only`), warm fast path 테스트(`pipeline.rs:3398`). 워크스페이스 337 passed. |
| 구현을 베낀 무의미한 테스트 아님 | ⚠️ 미확인 | 이번 작업은 탐색이라 테스트 본문을 전수 대조하지 않았다. 테스트 이름은 행위 중심이다. |
| 단위/통합 테스트가 모델·네트워크·실제 `data/` 비의존 | ✅ (추정) | 실패 가능성이 있는 `#[ignore]` 2건 외에는 실행 로그상 실제 모델·네트워크를 요구한 테스트가 없었다. 프로세스 전역 env 간섭(review4 §3.1)은 `a1e7788`에서 직렬화됐지만 이번 1회 실행으로만 확인했다. |
| 빌더 보고의 Red→Green 증거 | ⚠️ 이번 범위 밖 | 탐색 워커라 빌더 영수증·Red 로그를 열람하지 않았다. 판정 보류. |
| `cargo test --workspace` 통과 | ✅ | 337 passed / 0 failed / 2 ignored (`workspace-test.log`, exit 0). UI 변경 없음 → `trunk build` 미실행. |
| 실제 모델/네트워크 E2E 분리·기록 | ✅ | 테스트 바이너리에서 `#[ignore]`로 분리(2건). 실제 E2E는 CLI 실행 3회로 기록(`optimization-e2e-data5.md`). |

## 7. 잔여 병목·한계·제안

1. **배치 fast path의 CLI 실측 부재 (최우선).** 같은 입력 재실행이 새 `book_id`를 만들어 fast path가 타지 않는다. 웜 목표는 번역 캐시로 달성했지만, 설계 목표인 "완료 페이지 재처리 생략"은 CLI에서 검증되지 않았다. 입력 해시 기반 book 매칭 또는 기존 book 재사용을 넣고 같은 data dir 재실행으로 측정해야 한다. 소스 변경이므로 코디네이터 판단 사항이다.
2. **콜드 실패 1건 (p14, ChineseMix).** rescue 2회 후에도 한자 `来往`이 남았다. 제안: rescue 실패 시 한자 1~2자에 한해 후처리 치환(사전 기반)하거나, 실패 페이지 재시도 횟수·rescue 호출 수를 늘리는 대신 한자 치환 사전을 쓰는 방안을 검토한다. 어느 쪽이든 검증 기준(한자 1자 이상 거부)은 유지해야 한다.
3. **라틴 잔존 허용 정책 (p20 `exposed`, 로마자 의성어 9토큰, p4/p6/p19/p21/p25/p27).** 검증기는 라틴을 허용하고 있다. 제안: 라틴 2자 이상 단어 또는 로마자 의성어를 거부하는 규칙을 섀도 모드(`docs/orchestration/REVIEW_SHADOW.md`)에서 먼저 측정한 뒤 켠다.
4. **원본 굵은 서체 보존 (p33 `33`).** 작가 글·장식 글자가 얇은 기본 서체로 재조판된다. 제안: 원본 글자 굵기를 상속하거나, 작가 글 영역을 typeset 대상에서 제외하는 규칙을 검토한다.
5. **소형 말풍선 가독성 (p26).** 작은 글자 크기 하한(최소 pt) 또는 말풍선 면적 기준 글자 크기 상한을 검토한다. 이번 판정은 육안 기준이며 픽셀 수치로 글자 크기를 재지는 않았다.
6. **p20 흰 치환 영역.** 말풍선 배경이 흰색으로 바뀌어 아트가 일부 지워진 것처럼 보인다. 원인(bbox 과대 추정 또는 마스크 확장)은 이번 범위에서 확정하지 못했다.
7. **단일 실행 한계.** 콜드·웜1·웜2 각각 1회다. LLM 출력 분산 때문에 translate 시간과 실패 집합의 신뢰구간은 알 수 없다. 특히 웜1의 24.02s는 25s 기준선에 가깝다. 목표 판정을 확정하려면 같은 설정으로 3회 이상 반복해야 한다.
8. **window 2 콜드 translate 증가 가설(review4 §4.4)**은 이번에도 확정하지 못했다. 콜드 translate 308.0s는 review4 335.5s보다 낮지만, window=1 콜드 측정은 하지 않았다.
9. **rescue 로그의 page 번호 부재.** rescue 시작·성공 로그에 page_idx가 없어 구제된 페이지를 일부만 특정할 수 있었다. 제안: rescue 로그에 `page_idx`를 추가(소스 변경, 코디네이터 판단).

## 8. 산출물
- 이 리뷰: `docs/reviews/optimization-e2e-review5.md`
- 원시 데이터: `docs/qa/optimization-e2e-data5.md` (페이지별 타이밍 표, 로그 경로, 실패·캐시 목록)
- 육안 비교: `docs/qa/opt-e2e5-p01-compare.png`, `opt-e2e5-p03-compare.png`, `opt-e2e5-p20-compare.png`, `opt-e2e5-p26-compare.png`, `opt-e2e5-p33-compare.png`
- 실행 산출물(gitignored): `data/outputs/opt-bench6-20261218-202559/` (`out/`, `out-warm1/`, `out-warm2/`, `data/`, 로그, JSON 요약, 픽셀 JSON, `workspace-test.log`)
- 분석 스크립트 원본: `/private/tmp/claude-501/s/186141051503/scratchpad/opt5/` (`summarize.py`, `quality.py`, `pixels.py`, `crops.py`, `warm.sh`; 사본은 실행 디렉터리에도 있음)
- 소스·테스트·`Cargo.toml`·`scripts/**`·기존 `data/cache/`·모델·`opt-bench4/5` 데이터: 수정 없음. 커밋·git 쓰기 없음.
- 프로세스 정리: 이번에 띄운 서버 없음. 실행한 `translate-jap translate` 3회 모두 종료(exit 기록). 기존 `serve --port 8799`(PID 31590)와 Ollama는 그대로 둠.

## 9. 한계 요약
- 단일 실행 (콜드 1, 웜 2). 간헐성 판정 불가.
- 배치 fast path는 CLI 실측 근거 없음 (단위 테스트만).
- 육안 판정은 PNG 크롭 기준이고 글자 크기·서체는 픽셀로 측정하지 않았다.
- 워커 Red→Green 증거는 이번 범위 밖이라 검증하지 않았다.
