# 최적화 E2E 원시 데이터 (review6)

리포트: `docs/reviews/optimization-e2e-review6.md`. 이 문서는 원시 수치·경로·로그 요약만 담는다.
산출물 루트(gitignored): `data/outputs/opt-bench7-20261218-214213/`

## 1. 스냅샷

| 항목 | 값 |
|---|---|
| `git rev-parse HEAD` | `5330064eb72d58ea282969cc09edcace9addb37f` (커밋 메시지: `docs(orchestration): record wave7 completion and dispatch final E2E review6`) |
| 직전 소스 커밋 | `b149cc45f0adc57d0e418eb62db0be6d13eb8d19` |
| `git diff --stat b149cc4 HEAD -- crates scripts Cargo.toml` | 출력 없음 → **소스·스크립트·Cargo.toml은 b149cc4와 동일** (5330064는 docs 3파일만 추가) |
| 시작 시 `git status --short` | `?? .sakana/`, `?? docs/orchestration/receipts/61-reviewer-e2e-opt6.err`, `.json`, `?? docs/orchestration/specs/61-reviewer-e2e-opt6.md` (다른 워커/코디네이터 산출물) |
| 시작 시각 | 2026-12-18 21:42 KST (`date`) |
| 콜드 시작/끝 (epoch) | 1797597750 / 1797597963 |
| 웜1 시작/끝 | 1797597963 / 1797597968 |
| 웜2 시작/끝 | 1797597968 / 1797597973 |
| 입력 | `~/Downloads/山姫の実 好美 第3話/01..36.webp` (1967~1983 × 2880) |
| Ollama | `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 적재 상태 유지 (`/api/ps` context_length 8192, runner llamacpp) |
| 호스트 | Apple M4 Pro, Darwin 27.3.0, ONNX EP 기본(CPU), LaMa `coarse` 기본 |

## 2. 실행 명령

드라이버 스크립트: `/private/tmp/claude-501/s/136081759721/scratchpad/run7.sh` (순차 실행, 로그 분리)

```bash
source "$HOME/.cargo/env"
cargo test --workspace --no-fail-fast > $D/workspace-test.log 2>&1      # TEST_EXIT=0
cargo build -p translate-jap-server --release --bin translate-jap > $D/build.log 2>&1   # BUILD_EXIT=0

export TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info
# 콜드 (fresh data dir, --force)
/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json > $D/run.log 2>&1          # EXIT=0
# 웜1, 웜2 (같은 data dir, --force 없음, 순차)
... --out "$PWD/$D/out-warm1" --json > $D/run-warm1.log 2>&1                      # EXIT=0
... --out "$PWD/$D/out-warm2" --json > $D/run-warm2.log 2>&1                      # EXIT=0
```

분석 스크립트(review5 것을 재사용, 실행은 `python3 -I` / venv):
- `/private/tmp/claude-501/s/186141051503/scratchpad/opt5/summarize.py` → `$D/analysis/summary-{cold,warm1,warm2}.json`
- `.../opt5/quality.py` → `$D/analysis/quality.json` (2자 이상 라틴 기준, 아래 §5 참고)
- `.../opt5/pixels.py` → `$D/analysis/pixels-{cold,warm1,warm2}.json`
- 크롭: `/private/tmp/claude-501/s/136081759721/scratchpad/crops6.py` (review5 `crops.py`에서 출력 이름만 `opt-e2e6-p*`로 변경)
- 4자 이상 라틴/2~3자 라틴 재집계: 인라인 python (`[A-Za-z]{4,}`, `[A-Za-z]{2,3}`)

## 3. 테스트·빌드

- `cargo test --workspace --no-fail-fast`: exit 0 (`test_exit.txt` = `TEST_EXIT=0`)
- 바이너리별 결과 (workspace-test.log `test result:` 줄):

| 바이너리 | passed | failed | ignored |
|---|---|---|---|
| core | 7 | 0 | 0 |
| llm lib | 88 | 0 | 1 |
| llm 통합 (`llm_http_mock`) | 31 | 0 | 0 |
| ml lib | 102 | 0 | 0 |
| render lib | 26 | 0 | 0 |
| render `render_tests` | 17 | 0 | 0 |
| server lib | 89 | 0 | 1 |
| server bin | 5 | 0 | 0 |
| server `api_integration` | 12 | 0 | 0 |
| **합계** | **377** | **0** | **2** |

- ignored: `contract_tests::live_translate_short_lines`(실제 Ollama), `pipeline::tests::process_page_overlapped_success_renders_done_with_clean_and_translation`(폰트 자산 필요). 둘 다 `#[ignore]`로 분리.
- 로그의 `warning` 문자열 0건.
- review5 대비 +40 (337 → 377).
- `cargo build -p translate-jap-server --release --bin translate-jap`: exit 0 (`build_exit.txt` = `BUILD_EXIT=0`).
- wave7 신규 테스트 이름 샘플(로그에서 `ok` 확인): `client::tests::rescue_budget_is_three_temperatures_and_twelve_calls_per_page`, `validate::tests::latin_remains_rejects_ascii_words_of_four_or_more_letters`, `validate::tests::latin_remains_allows_short_tokens_digits_symbols_and_hangul`, `prompt::tests::prompt_version_is_v3_for_latin_rule`, `translate_page_latin_remains_is_retried_as_partial_with_word_hint`, `translate_page_rescue_calls_are_capped_per_page`, `translate_page_rescue_exhausted_returns_validation_error_attempts_3`, `layout::tests::readable_floor_is_raised_only_for_small_regions`, `lama::tests::plan_small_image_window_is_image_sized`.
- 로그상 실패 테스트 0. 간헐 실패는 이번 1회 실행으로만 확인(간헐성 판정 불가).

## 4. 속도 원시값

### 4.1 summary (`summary-*.json`)

| 항목 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| exit | 0 | 0 | 0 |
| `time real` | 212.92 s | 4.88 s | 4.80 s |
| user / sys | 279.59 / 90.87 s | 4.37 / 0.22 s | 4.35 / 0.21 s |
| max RSS | 2,316,222,464 B (2.16 GiB) | 1,149,452,288 B (1.07 GiB) | 1,129,611,264 B (1.05 GiB) |
| peak footprint | 4,044,886,072 B (3.77 GiB) | 1,132,889,576 B (1.06 GiB) | 1,126,434,280 B (1.05 GiB) |
| done / failed / cancelled | 36 / 0 / false | 36 / 0 / false | 36 / 0 / false |
| timings 건수 | 36 | 36 | 36 |
| `cache_hit_translate=true` | 0 (force) | **36 / 36** | **36 / 36** |

### 4.2 단계별 합계 (ms)

| 단계 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| decode | 2,776 | 0 | 0 |
| detect | 24,638 | 0 | 0 |
| ocr | 25,858 | 0 | 0 |
| translate | 329,599 | 0 | 0 |
| inpaint | 47,798 | 0 | 0 |
| typeset | 6,303 | 0 | 0 |
| 페이지 total 합 | 390,234 | 0 | 2 |

- 콜드 translate: P50 8,753.5 ms / P95 19,820 ms / max 20,468 ms (p14, idx 14).
- 콜드 translate > 0인 페이지 31개(영역 있는 페이지). 나머지 5개는 영역 0 또는 기호 전용.
- 콜드 상위 translate: idx14 20,468 / idx18 20,084 / idx24 19,820 / idx19 18,963 / idx25 18,474 ms.
- 웜 페이지 max total_ms: 웜1 0, 웜2 1 ms.

### 4.3 배율 계산

- 기준선 1,423.8 s.
- 콜드 1423.8 / 212.92 = **6.69배**.
- 웜1 1423.8 / 4.88 = **291.8배**.
- 웜2 1423.8 / 4.80 = **296.6배**.
- review5 대비: 콜드 205.42 → 212.92 (+3.7%), 웜1 24.02 → 4.88 (−79.7%, 4.9배 빠름), 웜2 9.60 → 4.80 (−50%, 2.0배 빠름).

## 5. 출력 완결성·book_id·검증

### 5.1 book_id (로그 `book_id=`)

- 콜드 `book_id=ba3b69e8-1428-4ac4-b175-f3031a0c0439`
- 웜1 `book_id=ba3b69e8-1428-4ac4-b175-f3031a0c0439`, 로그 `INFO ingest: reusing book with identical input book_id=ba3b69e8-…`
- 웜2 `book_id=ba3b69e8-1428-4ac4-b175-f3031a0c0439`
- `$D/data/books/` 에 book 디렉터리 1개만 존재 (재생성 없음).

### 5.2 출력 완결성

| 산출물 | 콜드 `out` | 웜1 `out-warm1` | 웜2 `out-warm2` |
|---|---|---|---|
| `pages/*.webp` | 36 | 36 | 36 |
| `translated.cbz` 엔트리 | 39 | 39 | 39 |
| `translation.json` pages / regions | 36 / 473 | 36 / 473 | 36 / 473 |
| `translation.md` `## ` 섹션 | 36 | 36 | 36 |
| `translation.html` `<section` | 36 | 36 | 36 |

- 페이지 webp 36개 전체 md5 묶음 해시 동일: 세 실행 모두 `2da8b950f51cfae86bf5e2d44d56c92b` (`find … -name '*.webp' -exec md5 -q` 결과를 다시 md5).
- `translation.json`: `generated_at`·`source` 제외 비교 시 **cold == warm1, cold == warm2 (True)**. 개별 파일 md5는 `generated_at` 때문에 다르다.

### 5.3 실패·재시도·rescue (콜드 `run.log`, ANSI 제거 후)

- 실패 페이지: 0 (`page.failed`/`FAILED` 로그 0건). exit 0.
- `translation validation failed, retrying` 경고: 25회.
- `after retries` (3회 시도 후 잔여): 7회.
- `llm rescue start`: 7회. `llm rescue succeeded`: 7회. `rescue ... fail` 로그: 0회.
- rescue 호출 수 (`succeeded calls=`): 1, 2, 2, 2, 3, 2, 2 (합 14).
- 웜1·웜2 로그: 검증 경고 0, rescue 0, 실패 0.

rescue 대상 (`remaining=[…]`, 페이지 번호는 로그에 없음; 로그 순서로 보존):

| # | 잔여 id 문제 | 결과 |
|---|---|---|
| 1 | `[2]` ChineseMix `장买东西를 잊을 정도로` | 성공 (calls=1, recovered=1) |
| 2 | `[3]` ChineseMix `옷 아래에...那样的인 게` | 성공 (calls=2) |
| 3 | `[9, 20]` (`来往` 잔존, `チラチラ看着いく`) | 성공 (calls=2, recovered=2) |
| 4 | `[14]` ChineseMix `에...?거짓...吗...` | 성공 (calls=2) |
| 5 | `[11, 16]` (`暴露`/`効いたか` 잔존 등) | 성공 (calls=3, recovered=2) |
| 6 | `[13, 18]` (`ヘー`, `ド...어...서`) | 성공 (calls=2, recovered=2) |
| 7 | `[7]` ChineseMix `애俩의 엄마` | 성공 (calls=2, recovered=1) |

- review5 콜드에서 실패했던 p14(idx 13)는 이번 콜드에서 성공(`ko` 14행, 한자 0).
- 검증 경고 중 LatinRemains 관련: `LatinRemains { id: 12, text: "biraz 부탁받은 게..." }`, `LatinRemains { id: 2, text: "더 pampetly 해줄까?" }` — 각각 재시도 1회에서 해결된 것으로 보임(같은 페이지의 최종 `ko`에 라틴 4자 이상 0).

### 5.4 한자·가나·라틴 잔존 (`translation.json` `ko`)

| 실행 | 실질 한자·가나 (`[\u3040-\u30ff\u4e00-\u9fff]`, `・ー` 제외) | `・`/`ー` 혼입만 | 라틴 4자 이상 단어 | 라틴 2~3자 (허용 범위) | 영역 `ko` 공백 |
|---|---|---|---|---|---|
| review5 콜드 (2자 이상 기준) | 0 | 3 영역 | 15 토큰 | — | — |
| **콜드** | **0** | 1 (p17 `지・・・메・・・야・・・`) | **0** | `wN`(p21), `he`×2(p25), `ee`(p28) | 13 (기호 전용, jp=None) |
| **웜1** | **0** | 1 | **0** | 동일 4개 | 13 |
| **웜2** | **0** | 1 | **0** | 동일 4개 | 13 |

- review5에서 남았던 라틴 15토큰(`exposed`, `kadar`, `together`, `effect`, `hehe`, `pampetly`, 로마자 의성어 등) 중 4자 이상은 전부 소멸.
- 2~3자 토큰 `wN`, `he`, `ee`는 허용 범위(4자 미만)로 집계한다. 단 `he`(p25)는 review5의 `hehe` 잔존이 축약된 형태로 보인다.

## 6. 픽셀 (`pixels.py`, changed = max channel diff > 20)

| 페이지 | 영역 | 변경 px (전체) | bbox 내 합 | bbox 밖 변경 px | bbox 밖 최대 거리 | 가장자리 최소 여백 | review5 대비 |
|---|---|---|---|---|---|---|---|
| p1 | 0 | 0 (0.000%) | 0 | 0 | — | — | 동일 (0 변경) |
| p3 | 14 | 114,218 (2.014%) | 377,213 | 0 | 0 | 122 px | 동일 (review5 bbox 밖 0 — 변화 없음) |
| p20 | 16 | 196,666 (3.444%) | 931,768 | 5,200 | 8.57 px | 24 px | 동일 (review5 5,200 px) |
| p26 | 22 | 125,334 (2.203%) | 531,956 | 2,180 | 6.73 px | 139 px | 동일 (review5 2,180 px) |
| p33 | 1 | 1,678 (0.030%) | 3,869 | 0 | 0 | 101 px | review5 1,751 px → 1,678 px (−73 px) |

- 콜드 = 웜1 = 웜2 픽셀 수치 동일 (웜 실행이 렌더를 바꾸지 않음).
- p33 bbox 내 변경 비율: 1,678 / 3,869 = **43.4%** (review5 45.8%).
- p1: 원본과 완전 동일 (영역 0).

## 7. 크롭 파일 (원본 좌 / 번역본 우, 번역 쪽 빨간 상자 = region bbox)

| 파일 | 크기 | 크롭 박스 (x1,y1,x2,y2) | 캔버스 |
|---|---|---|---|
| `docs/qa/opt-e2e6-p01-compare.png` | 332,322 B | 0,0,1967,2880 (영역 없음, 전체) | 914×655 |
| `docs/qa/opt-e2e6-p03-compare.png` | 374,995 B | 121,169,1887,2663 | 914×631 |
| `docs/qa/opt-e2e6-p20-compare.png` | 431,316 B | 0,80,1886,2805 | 914×646 |
| `docs/qa/opt-e2e6-p26-compare.png` | 458,944 B | 96,154,1840,2738 | 914×662 |
| `docs/qa/opt-e2e6-p33-compare.png` | 6,133 B | 139,2691,292,2824 | 326×133 |

모두 1MB 이하.

## 8. 페이지별 번역 원문 표본 (콜드 `out/translation.json` `ko`)

- p3: `장바구니를 잊을 정도로`, `엄마는 늘 옆집으로 최근 찾아온 아이들에게 계속 달려가는 것 같다...`, `누구 엄마인지...` 등 라틴·한자 없음.
- p14: `이렇게 거리에 서서 축제의 드나드는 사람들을 바라보는 것도`, `살짝살짝 시선을 옮기며...`, `사과 사탕 최고~♪` 등. 한자 없음(rescue 경로로 생성).
- p20: `암퇘지가 아니면 뭐냐!!`, `이......아...후아...오오...암컷......오오오......!!`, `암퇘지 엄마아♪` 등. 라틴 없음(review5 `exposed`, 로마자 의성어 소멸).
- p26: `두 사람 모두... 함께... 있어...♡`, `정말... 상쾌하고...... 무섭다...♡`, `서로 잘 지내는 것 같아서 정말 좋네요...` 등. 라틴 없음.
- p33: `33` (내용은 숫자 그대로).

## 9. 프로세스·정리

- 이번 작업으로 띄운 서버 없음. `translate-jap translate` 3회 모두 종료(EXIT 0 기록).
- 시작 전부터 떠 있던 `./target/release/translate-jap serve --port 8799 --no-warmup` (PID 31590, 다른 세션 소유로 보여 건드리지 않음). 작업 종료 시점에도 실행 중.
- Ollama 적재 상태 그대로 유지.
- 쓰기: `data/outputs/opt-bench7-20261218-214213/`(gitignored, 890MB), `docs/reviews/optimization-e2e-review6.md`, `docs/qa/optimization-e2e-data6.md`, `docs/qa/opt-e2e6-*.png`. 소스·테스트·Cargo.toml·scripts·`data/cache`·`opt-bench4/5/6` 변경 없음. git 쓰기 명령 없음.

## 10. 한계

- 콜드 1회, 웜 2회. 웜 값은 번역 캐시·fast path 경로만 측정했다. LLM 분산에 따른 콜드 신뢰구간은 모름.
- 콜드는 `--force`라 캐시를 무시한 실행이다. 콜드 book 생성 직후 재사용이 바로 일어나는지는 웜 로그로만 확인.
- 육안 판정은 PNG 크롭 기준. 글자 크기(px)는 측정하지 않았다.
- rescue 로그에 page_idx가 없어 구제 페이지 번호는 일부만 확정 가능 (p14만 대응 확인).
