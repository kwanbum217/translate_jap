# 웨이브 5 후 콜드+웜 최종 E2E 검증 (review4)

**Change tier: 탐색.** 제품 코드·테스트·`Cargo.toml`·`scripts/**` 수정 없음. 실제 CLI 실행과 측정·리포트만 작성했다. 커밋은 코디네이터 담당.

## 0. 결론 요약

| 항목 | 기준선 (품질 벤치) | review3 (웨이브 4) | **콜드 (이번)** | **웜 (이번, window 2)** | 판정 |
|---|---|---|---|---|---|
| 총 벽시계 | 1,423.8s | 196.75s | **219.27s** | **88.94s** | 콜드 **악화 11.4%**, 웜 목표 미달 |
| 배율 vs 기준선 | 1.00x | 7.24x | **6.49x** | **16.0x** | 웜 목표 50x 미달 (목표 ≤25s) |
| 성공/실패 | 26 / 10 | 31 / 5 | **36 / 0** | **35 / 1** | 콜드 실패 0 달성 |
| exit code | — | 2 (도출) | **0 (직접 캡처)** | **2 (직접 캡처, p24 실패)** | — |
| translate 합계 | 176.2s | 248.2s | **335.5s** | **62.4s** (캐시 히트 19/35) | 콜드 **+35% 악화** |
| translate P50 / P95 | — | 8.5s / 13.9s | **8.8s / 18.2s** | 1.0s / 7.1s | 콜드 P95 악화 |
| inpaint 합계 | 1,215.1s | 44.1s | **51.3s** | **1.55s** | 콜드 +16% (노이즈 가능), 웜 clean 캐시 효과 확인 |
| 출력 페이지 | 36 | 36 | **36/36** | **36/36 (p24 원본 폴백)** | 완결 |
| CBZ 엔트리 | — | 39 | **39** | **39** | 완결 |
| 워크스페이스 테스트 | 249 | 317 | **334 passed / 0 failed / 2 ignored** (재실행 1회 기준) | | 단, 첫 실행에서 ml 단위테스트 1건 간헐 실패 (§3) |
| 최대 RSS / peak footprint | 2.08GB / 3.53GB | 2.84GiB / 5.61GiB | **1.75GiB / 4.51GiB** | 1.12GiB / 1.34GiB | 콜드 메모리 개선 |

**핵심 판정**

1. **콜드는 개선되지 않았다.** 벽시계는 196.75s → 219.27s로 11.4% 늘었고, translate 합계는 248.2s → 335.5s(+35%)로 늘었다. 대신 실패 페이지는 5 → **0**으로 줄었다. 웨이브 5의 rescue가 실패 5p를 모두 구제했지만 그 대가로 긴 재시도·rescue 호출이 translate 시간을 늘렸다. 단일 실행이라 LLM 출력 분산이 섞여 있다.
2. **웜 재실행은 50배에 미달했다.** 같은 데이터 디렉터리로 CLI를 다시 돌리면 88.94s(기준선 대비 **16.0배**, 콜드 대비 2.47배)다. 목표 ≤25s(50배 ≈ 28.5s)에 미치지 못했다. 원인은 **translate 캐시 미스 16페이지**(§4.3)와 그로 인한 **p24 연쇄 실패**다.
3. **배치 fast path는 실측에서 타지 않았다.** CLI는 실행마다 새 `book_id`를 만든다(콜드 `11d29da6…`, 웜 `9b4f0381…`). 완료 페이지 fast path는 같은 book 재실행에서만 작동하므로 실측 근거가 없다. 단위 테스트 `translate_book_warm_run_fast_paths_every_rendered_page`는 통과(0.07s)했지만 이는 단위 근거일 뿐 실측 50배의 증거가 아니다.
4. **진단 실험(window=1)**: 같은 `$D/data`에서 `TRANSLATE_JAP_PIPELINE_WINDOW=1`로 재실행하면 벽시계 182.37s, translate 합계 166.5s(P50 5.0s)로 window 2 콜드(translate 335.5s, P50 8.8s)보다 빠르다. 단일 표본이므로 확정은 아니지만, 파이프라인 중첩이 translate 시간을 늘리는 신호다(§4.4).

## 1. 스냅샷

- 작성 시각: 2026-12-18 20:07 KST (`date`: `Fri Dec 18 20:07:00 KST 2026`). 콜드 시작 20:07:48, 종료 20:11:27. 웜 20:12:09~20:13:38. 진단 20:14:44~20:17:47.
- `git rev-parse HEAD`: **`b602ab8`** (`feat(perf): per-id rescue retranslation + completed-page cache fast path`). 실행 시점 코드 트리 = `b602ab8`.
- `git status --short`: 추적 파일 수정 없음. 미추적만 존재: `.sakana/`, `docs/orchestration/receipts/55-reviewer-e2e-opt4.{json,err}`, `docs/orchestration/specs/55-reviewer-e2e-opt4.md`(코디네이터/다른 워커 산출물, 이번 작업과 무관). 이번 작업으로 추가된 파일은 `data/outputs/opt-bench5-20261218-200700/`(gitignored), `docs/reviews/optimization-e2e-review4.md`, `docs/qa/optimization-e2e-data4.md`뿐이다.
- 입력: `~/Downloads/山姫の実 好美 第3話/01..36.webp` (36페이지).
- 환경: Apple M4 Pro, macOS (Darwin 27.3.0), ONNX EP 기본(CPU), LaMa `coarse` 기본. Ollama `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 적재 상태(llama-server PID 68327) 그대로 사용.

## 2. 실행 명령

```bash
source "$HOME/.cargo/env"
cargo test --workspace --no-fail-fast            # 로그: scratchpad/opt5/workspace-test-nofailfast.log
cargo build -p translate-jap-server --release --bin translate-jap   # 0.42s (백그라운드 빌드 완료 상태), 경고 0

D=data/outputs/opt-bench5-20261218-200700
# 콜드 (fresh data dir, --force)
TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info \
  /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?   # EXIT=0
# 웜 (같은 data dir, --force 없음)
... --out "$PWD/$D/out-warm" --json > "$D/run-warm.log" 2>&1                              # EXIT=2
# 진단 (같은 data dir, window=1)
TRANSLATE_JAP_PIPELINE_WINDOW=1 ... --out "$PWD/$D/out-diag-w1" --json > "$D/run-diag-w1.log" 2>&1   # EXIT=0
cargo test -p translate-jap-server translate_book_warm_run_fast_paths_every_rendered_page       # 1 passed
```

서버(`translate-jap serve`)는 이번 작업에서 띄우지 않았다. 포트 8799의 기존 `serve`(PID 31590)는 다른 워커/세션의 프로세스로 보여 건드리지 않았다. Ollama 서버도 그대로 두었다.

## 3. 테스트·빌드

### 3.1 워크스페이스 테스트

`cargo test --workspace --no-fail-fast` 최종 결과 (exit 0):

| 바이너리 | passed | failed | ignored |
|---|---|---|---|
| core | 7 | 0 | 0 |
| llm lib | 69 | 0 | 1 |
| llm mock (`llm_http_mock`) | 29 | 0 | 0 |
| ml lib | 102 | 0 | 0 |
| render lib | 12 | 0 | 0 |
| render tests | 17 | 0 | 0 |
| server lib | 81 | 0 | 1 |
| server bin | 5 | 0 | 0 |
| server api_integration | 12 | 0 | 0 |
| **합계** | **334** | **0** | **2** |

- 2 ignored는 `#[ignore]` 실제 모델/폰트 의존 테스트다(llm `live_translate_short_lines`, server 폰트 필요 pipeline 테스트).
- **간헐 실패 1건**: 첫 `cargo test --workspace`(fail-fast)에서 `translate-jap-ml --lib`의 `tests::build_session_missing_path_returns_missing_model`이 `assertion failed: matches!(err, MlError::MissingModel(_))`로 실패했다(`crates/ml/src/lib.rs:105`). 이후 `--no-fail-fast` 전체 실행, `--test-threads=1`, 연속 3회 재실행은 모두 통과(102 passed)했다. 즉 6회 중 1회 실패다.
  - 추정 원인: 같은 테스트 바이너리의 `build_session_rejects_invalid_ep_selection`이 프로세스 전역 환경변수(`TRANSLATE_JAP_ML_EP=bogus`, `EnvVarSetGuard`)를 설정한다. `build_session`은 먼저 `ep_selection_from_env()`를 읽으므로, 병렬 실행 시 `InvalidEp` 오류가 `MissingModel`보다 먼저 나올 수 있다. **가설이며 재현 1회로 확정하지 못했다.** 수정은 이번 탐색 범위 밖(소스 수정 금지)이므로 코디네이터에게 넘긴다.

### 3.2 릴리스 빌드

`cargo build -p translate-jap-server --release --bin translate-jap`: 경고 0, 에러 0, 종료 0. (백그라운드 선행 빌드가 이미 끝나 있어 재컴파일 0.42s.)

## 4. 속도

### 4.1 벽시계·배율

| 구분 | 벽시계 | 기준선 대비 | review3 대비 | 성공/실패 | exit |
|---|---|---|---|---|---|
| 기준선 (품질 벤치) | 1,423.8s | 1.00x | — | 26/10 | — |
| review3 (`opt-bench4`) | 196.75s | 7.24x | 1.00x | 31/5 | 2 (도출) |
| **콜드 (`opt-bench5`)** | **219.27s** | **6.49x** | **0.897x (11.4% 느림)** | **36/0** | **0 (직접)** |
| **웜 (window 2)** | **88.94s** | **16.0x** | — (콜드 대비 2.47x 빠름) | **35/1** | **2 (직접, p24)** |
| 진단 웜 (window 1) | 182.37s | 7.8x | — | 36/0 | 0 (직접) |

- 웜 vs 목표: 목표 ≤25s / 50배(≈28.5s). **미달** (88.94s는 목표의 3.6배).
- CPU 시간: 콜드 user 285.5s + sys 106.4s, 웜 user 11.7s + sys 2.0s.

### 4.2 단계별 합계 (성공 페이지 합, ms)

| 단계 | review3 (31p) | 콜드 (36p) | 웜 (35p) | 진단 window1 (36p) |
|---|---|---|---|---|
| decode | 2,443 | 2,801 | 2,901 | 2,661 |
| detect | 23,098 | 27,258 | **714** | 616 |
| ocr | 23,525 | 28,310 | **60** | 50 |
| **translate** | 248,231 | **335,521** | **62,414** | 166,508 |
| inpaint | 44,100 | 51,325 | **1,550** | 1,555 |
| typeset | 5,990 | 6,587 | 4,975 | 6,257 |
| 페이지 합 (total) | 305,163 | 401,747 | 72,313 | 176,504 |

| translate 분포 | review3 | 콜드 | 웜 | 진단 window1 |
|---|---|---|---|---|
| P50 | 8.5s | 8.8s | 1.0s | 5.0s |
| P95 | 13.9s | 18.2s | 7.1s | 7.3s |
| 최대 | 17.3s | 32.3s (p25) | 14.9s (p14) | 22.1s |
| 캐시 히트 | — | 0/36 | **19/35** | 2/36 |

- 콜드 detect/OCR 합계가 review3보다 약간 늘었다(페이지 수 31→36 영향 포함). 페이지당 중앙값은 detect 668ms, OCR 921ms로 review3(699ms/889ms)과 같다.
- 콜드 inpaint: 페이지당 중앙값 1.51s(review3 1.55s 수준)로 같다. 합계 증가는 페이지 수(31→36) 증가 때문이다.
- 웜의 detect/OCR/inpaint가 거의 0에 가까운 것은 detect·OCR·clean bg 캐시 히트 효과다(페이지당 inpaint 40~71ms, 웜 p1·p2 등 translate 0).

### 4.3 웜 translate 캐시 미스 분석

- 웜 35개 성공 페이지 중 **16페이지가 translate 캐시 미스**(p12, p14, p16, p18, p20, p22, p24(실패), p26, p28, p30, p32, p33 등, `out-warm` 대비 `hit=False`). 이 16페이지가 웜 translate 62.4s의 전부다.
- 번역 캐시 키(`llm::cache_key`, `crates/llm/src/prompt.rs:293~`)는 입력 jp·용어집뿐 아니라 **직전 페이지 한국어 마지막 4줄(`previous`)** 을 포함한다. `previous_context`(`crates/server/src/pipeline.rs:1300`)는 번역 시점에 DB에서 직전 페이지 `ko`를 읽는다.
- 따라서 키는 (a) 직전 페이지 ko가 저장되었는지 여부, (b) LLM이 직전 페이지를 같은 문장으로 다시 냈는지에 의존한다. 콜드와 웜은 LLM 출력이 달라지므로 캐시가 연쇄적으로 빗나간다.
- 진단 증거: window=1(직전 페이지가 항상 완료된 뒤 번역)로 돌리면 히트가 **2/36**으로 더 떨어졌다. 즉 "중첩 레이스만이 원인"은 아니다. 콜드가 레이스로 불완전한 `previous`(빈 문맥 등)로 키를 저장했고, 웜이 완전한 문맥으로 키를 만들면 서로 맞지 않는다는 가설이 가장 설명력이 높다. **가설이며 미검증**(콜드 시점의 `previous` 값을 기록하는 계측이 필요하다).
- 결론: "웜 재실행 near-zero translate"는 현재 설계에서 보장되지 않는다. 캐시 키가 실행 간 비결정적 입력(직전 페이지 LLM 출력)에 의존하기 때문이다.

### 4.4 window 1 진단과 파이프라인 중첩

- 같은 `$D/data`, 같은 입력, `TRANSLATE_JAP_PIPELINE_WINDOW=1`: translate 합계 166.5s, P50 5.0s, 벽시계 182.4s, 실패 0, 재시도 경고 13회(콜드 20회).
- 콜드(window 2)는 36페이지 전부 LLM 호출(히트 0), 진단은 34페이지 LLM 호출이어서 호출 수가 거의 같다. 그래서 translate 차이(335.5s vs 166.5s)는 호출 수 차이로 설명되지 않는다.
- 가설: window 2에서는 다음 페이지의 ONNX(detect/OCR, CPU EP) 추론이 같은 CPU 자원을 쓰며 LLM 요청과 경합해 translate 시간을 늘린다. **단일 표본·LLM 출력 분산 포함이므로 확정 아님.** 확정하려면 콜드를 window 1로 한 번 더 측정해야 한다(§8 제안).

### 4.5 메모리

- 콜드: max RSS 1.75GiB(1,880,375,296 B), peak footprint 4.51GiB(4,845,212,256 B). review3(2.84GiB/5.61GiB) 대비 개선. 기준선(2.08GB/3.53GB)보다 footprint는 크다.
- 웜: RSS 1.12GiB, footprint 1.34GiB.

## 5. 출력 완결성

| 산출물 | 기대 | 콜드 | 웜 | 판정 |
|---|---|---|---|---|
| `pages/*.webp` | 36 | 36 | 36 | ✅ |
| `translated.cbz` 엔트리 | 39 (36 webp + md/html/json) | 39 | 39 | ✅ |
| `translation.json` 페이지 | 36 | 36, 영역 473 | 36, 영역 473 | ✅ |
| `translation.md` `## ` 섹션 | 36 | 36 | 36 | ✅ |
| `translation.html` `<section>` | 36 | 36 | 36 | ✅ |
| 실패 페이지 | 원본 폴백 | 없음 (0) | p24 원본 폴백 (웜 translation.json p24 ko 비어 있음) | ✅ (웜 p24 실패는 ❌ 품질) |
| exit code | 실패>0이면 2 | 0 (실패 0) | 2 (p24) | ✅ 계약 준수 |

- 로그상 `page.rendered`는 콜드 36개(`[page.rendered]` 36회), 웜 35개(p24 제외). 실패 페이지 `page.failed` 1회(웜 p24).

## 6. 실패·재시도·rescue

### 6.1 콜드 (실패 0)

- 검증 실패 재시도 경고 `translation validation failed, retrying` 20회, `after retries`(3회 시도 소진) 7회. 7회 모두 최종 성공으로 끝났다(`batch finished ... done=36 failed=0`). 따라서 **7페이지가 rescue(id별 재번역)로 구제된 것으로 보인다**. 다만 rescue 성공은 로그가 남지 않아 **직접 관측 불가**하다. page_idx도 경고 로그에 없어 페이지 매핑은 하지 않았다.
- 이슈 유형: ChineseMix 다수, JapaneseRemains 다수. InvalidJson 0, EmptyTranslation 0, LaMa fallback 0, 캐시 unusable 0.
- 구제된 페이지의 translate 시간: p25 32.3s(최대), p20 18.2s, p15 16.8s, p24 16.7s, p26 22.5s 등 긴 페이지가 rescue 비용을 나타낸다(페이지-이슈 매핑은 미확정).

### 6.2 웜 (실패 1)

- `[page.failed] page 24 FAILED: llm error: translation validation failed after 3 attempt(s)` (`run-warm.clean.log`).
- 이슈 ids: 3(ChineseMix `相当 조용하네...`), 5, 10, 12(JapaneseRemains). 콜드 p24는 16.7s로 성공했다. 웜에서 p24의 직전 페이지(p23) 문맥이 달라 번역 결과도 달라졌다(§4.3). rescue가 같은 id를 구제하지 못했다.
- 정책: 실패 페이지는 원본 폴백으로 출력 유지, exit 2.

### 6.3 review3 실패 5p와 비교

- review3 실패 집합 {8, 11, 14, 16, 19} → 콜드 실패 **0** (5p 모두 성공, 웨이브 5 rescue 효과).
- 웜 실패 {24} — 콜드에서 성공한 페이지이며 웜 캐시 연쇄에 따른 신규 실패다.

## 7. 품질·회귀

검증은 **텍스트 수준**으로만 수행했다(`quality.py`, `docs/qa/optimization-e2e-data4.md` §9). **bbox 밖 글리프 측정과 육안 crop 비교는 이번 실행에서 수행하지 않았다.** 아래 판정은 텍스트 기준이다.

| 페이지 | review3 판정 | 콜드 (텍스트) | 웜 (텍스트) | 판정 |
|---|---|---|---|---|
| p1 표지 (제목 보존·오버레이 제거) | 해결 (영역 0, 변경 픽셀 0) | 영역 0 (동일) | 영역 0 | **유지 추정** (픽셀 재측정 안 함) |
| p33 작가 글 보존 | 해결 (변경 1,927px = 0.154%) | 영역 1 `33 => 33` (동일) | 동일 | **유지 추정** (픽셀 재측정 안 함) |
| p3 넘침·OCR r7 축약 | 해결 (bbox 밖 0px, r7 199→11자) | 14영역, r7 `時には夜になってからも → 밤이 되어도`(축약 유지), r13 기호 영역 제외 | 14영역, r7 동일 축약 | **유지 (텍스트 기준)** |
| p20 가장자리 여백 | 해결 (최소 여백 49px) | 16영역, r0 `スケベを人に晒してっ => 색기를 드러내서 exposed 하세요` — **영문 `exposed` 잔존** | r0 `색기적인 면을 드러내서` (영문 없음) | **콜드 신규 품질 결함**(영문 잔존), 웜은 해소 |
| p26 가독성 | 부분 (단일 문자 영역 여전히 작음) | 22영역, 번역문 자연스러움; 글자 크기는 미측정 | 번역 캐시 미스로 재번역 | **판정 보류** (렌더 크기 미측정) |

### 7.1 한자·가나 잔존 (번역문 quick check)

- 콜드 `translation.json`에서 한국어 필드에 가나/한자가 남은 영역 **7개** (검사 정규식 `[\u3040-\u30ff\u4e00-\u9fff]`): p6 r8(`...going给出的情况下...`), p14 r9(`人来人往`), p17 r0(`야・・・똥・・・메・・・`, 가나 `・`(U+30FB) 한 글자만 해당하는 오탐 가능), p18 r13(`ー`, 장음 기호 U+30FC), p19 r11(`암퇘지가效했나♪`), p22 r6(`想起来하니까`), p30 r7(`애俩의`). 실질 한자 잔존은 6영역이다.
- 웜: 유사 7개 (p14 `ー`, p18 r3 `集人이나`, p22 `想起来하면`, p30 `애俩의` 등). 콜드와 같은 종류의 잔존이며 위치만 조금 다르다.
- 해석: 검증기를 통과한 최종 결과에도 한자·가나가 섞인 한국어 문장이 있다. 번역 검증 기준(`가나 잔존 금지, 한자 비율 제한`)과 실제 결과가 어긋나는 구간이 있다. **원인 미확정**(검증기 짧은 문장 허용 임계, 또는 rescue 결과 검증 누락 가능성). 코디네이터 점검 항목으로 남긴다.
- 영문 잔존: 콜드 p20 r0 `exposed`(§7).

### 7.2 회귀 정리

- 실패 페이지: 콜드 5 → 0 (개선). 웜 0 → 1 (p24, 회귀).
- 텍스트: p20 영문 잔존 신규(콜드). 웜은 해소.
- 나머지 P0(p1·p33) 텍스트 상태는 review3과 같다(픽셀 재측정 없음).

## 8. TDD 체크리스트 (`docs/guides/TDD.md` 6장) 항목별 판정

| 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러/경계값에 대응 테스트 | ✅ | rescue 메시지 테스트 존재 (`crates/llm/src/prompt.rs` `rescue_messages_are_minimal_and_demand_a_different_translation`, `rescue_messages_second_retry_lists_every_previous_answer`), 완료 페이지 fast path 단위 테스트 `translate_book_warm_run_fast_paths_every_rendered_page`(`crates/server/src/pipeline.rs:3398`) 통과 0.07s. 워크스페이스 334 passed. |
| 구현을 베낀 무의미 테스트 아님 | ⚠️ | 이번 범위에서 테스트 본문 전수 대조는 하지 않았다. 테스트 이름과 단언은 행위 중심으로 보인다(확인 범위 제한). |
| 단위/통합 테스트가 모델·네트워크·실제 `data/`에 비의존 | ⚠️ | 대부분 temp dir·mock. 그러나 `ml` 테스트가 프로세스 전역 환경변수(`TRANSLATE_JAP_ML_EP`)를 공유해 **병렬 실행 간섭**(§3.1, 6회 중 1회 실패)이 확인됐다. 격리 위반 가능성. |
| 빌더 보고에 Red→Green 증거 | ⚠️ | 웨이브 5 빌더 영수증·Red 로그는 이번 검수 범위에서 열람하지 않았다(미확인). |
| `cargo test --workspace` 통과 | ⚠️ 조건부 | `--no-fail-fast` 실행 334 passed / 0 failed / 2 ignored. 단 첫 실행은 ml 간헐 실패로 실패(§3.1). UI 무변경이라 `trunk build` 미실행. |
| 실제 모델/네트워크 E2E 분리·기록 | ✅ | E2E는 CLI 실행(`translate`)으로 기록(이 문서, `optimization-e2e-data4.md`). 테스트 바이너리에는 `#[ignore]`로 분리(2건). |

## 9. 50배 목표 판정 (구성요소별 분리)

| 목표 항목 | 기준 | 실측 | 판정 |
|---|---|---|---|
| **웜 재실행 벽시계** | ≤25s (≥50배, 기준 1,423.8s) | **88.94s (16.0배)** | ❌ **미달** |
| 웜 translate near-zero | 캐시 히트로 translate ≈0 | 웜 translate 62.4s, 히트 19/35 (16 미스) | ❌ 미달 |
| **배치 fast path (같은 book 재실행)** | 완료 페이지 재처리 생략 | CLI 재실행은 새 book_id라 미작동. 단위 테스트만 통과 (0.07s) | ❌ 실측 미검증 (근거 부족) |
| inpaint (웜) | clean bg 캐시 히트 | 1.55s 합계, 페이지당 40~71ms | ✅ 캐시 효과 확인 |
| inpaint (콜드) | 웨이브 5 이후 유지 | 51.3s (review3 44.1s 대비 +16%) | ⚠️ 악화 (노이즈 가능, 단일 표본) |
| **콜드 벽시계 개선** | review3 196.75s 대비 개선 | **219.27s (+11.4%)** | ❌ 악화 |
| 콜드 실패 감소 | 5 → 0 | 0 | ✅ |
| 출력 완결성 | 36/36, CBZ 39 | 36/36, 39 (콜드·웜) | ✅ |

**50배 목표 판정: 미달.** 웜 재실행은 16배, 콜드는 6.5배다. 50배의 주된 장애물은 "웜에서 translate가 캐시로 실제 재사용되지 않는 것"(§4.3)과 "배치 fast path가 CLI 재실행에서 타지 않는 것"이다.

## 10. 잔여 병목·한계·제안

1. **translate 캐시 키의 비결정성 (최우선)**: 키가 직전 페이지 ko(LLM 출력)에 묶여 웜 재실행에서 16/35 미스, window 1 진단에서 34/36 미스. 제안: (a) 키에서 `previous`를 빼거나 jp 기준 안정 키를 쓰고 문맥은 프롬프트에만 쓰기, (b) 콜드 저장 시점의 `previous`를 계측해 레이스 여부 확정, (c) 또는 캐시 키를 번역 결과 대신 입력(jp+glossary+region) 단위로 분리. 설계 결정이므로 코디네이터·사람 승인 대상(핵심 계약: `llm::cache_key`).
2. **CLI 재실행의 fast path 미작동**: CLI `translate`는 새 book을 만든다. 같은 입력 재실행에서 기존 book을 재사용하거나, 입력 해시 기반 book 매칭을 넣어야 배치 fast path가 실측에서 작동한다. 현재 근거는 단위 테스트뿐이다.
3. **window 2의 translate 증가 의심 (진단)**: window 1 진단 translate 166.5s vs window 2 콜드 335.5s. 확정하려면 **콜드를 `TRANSLATE_JAP_PIPELINE_WINDOW=1`로 새 data dir에서 1회 더 측정**할 것을 제안한다(이번 범위 밖이라 실행하지 않음).
4. **콜드 rescue 비용**: 7페이지 `after retries` → rescue 성공이나 로그 부재로 rescue 횟수·시간이 보이지 않는다. 제안: rescue 시작/성공 로그(`page_idx`, `id`, 시도 횟수) 추가 (소스 변경, 코디네이터 판단).
5. **검증 통과 결과의 한자·가나 잔존 (§7.1)**: 번역 검증기 허용 기준 점검 필요.
6. **p20 영문 잔존 (`exposed`)**: 콜드에서만 발생, 웜은 해소. 프롬프트/검증에서 라틴 단어 허용 여부 결정 필요.
7. **ml 테스트 환경변수 간섭**: `build_session_*` 테스트의 전역 env 공유 정리(직렬화 가드 또는 env 비의존 설계).
8. **단일 실행 한계**: 콜드·웜·진단 모두 1회씩이다. LLM 출력 분산 때문에 translate·실패 집합의 신뢰구간은 알 수 없다. 특히 콜드 219s vs 197s 차이는 노이즈와 구별되지 않는다.
9. **픽셀·bbox·육안 검증 미수행**: p1·p33 픽셀 변경량, p3·p20 bbox 밖 글리프, p26 글자 크기는 재측정하지 않았다. 텍스트 수준 판정만 있다. 시각 증빙(`docs/qa/opt-e2e4-*.png`)도 만들지 않았다.
10. **메모리**: footprint 4.51GiB(콜드). 기준선 3.53GB보다 크다. review3 대비로는 개선이다.

## 11. 산출물

- 이 리뷰: `docs/reviews/optimization-e2e-review4.md`
- 원시 데이터: `docs/qa/optimization-e2e-data4.md`
- 실행 산출물(gitignored): `data/outputs/opt-bench5-20261218-200700/`
  - `run.log`, `run.clean.log`, `exit.txt`(EXIT=0), `out/`
  - `run-warm.log`, `run-warm.clean.log`, `exit-warm.txt`(EXIT=2), `out-warm/`
  - `run-diag-w1.log`, `exit-diag-w1.txt`(EXIT=0), `out-diag-w1/`
  - `data/` (공용 데이터 디렉터리, 책 3권 누적: 콜드 `11d29da6…`, 웜 `9b4f0381…`, 진단 1건)
- 스크래치: `/private/tmp/claude-501/s/635153692397/scratchpad/opt5/` (테스트·빌드 로그, 분석 스크립트)
- 소스·테스트·`Cargo.toml`·`scripts/**`·기존 `data/cache/`·모델·`opt-bench4` 데이터: 수정 없음.
- 커밋·git 쓰기 명령: 없음(읽기 전용만 사용).
- 프로세스 정리: 이번에 띄운 프로세스 없음(서버 미기동). 기존 `serve --port 8799`(PID 31590)와 Ollama는 그대로 유지.
