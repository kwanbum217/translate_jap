# optimization-e2e-data5 — 웨이브 6 콜드+웜 최종 검증 원시 데이터

리포트: `docs/reviews/optimization-e2e-review5.md`. 이 문서는 원시 수치·경로·목록만 담는다.
실행 대상 HEAD `07c0ba8`, 측정 시각 2026-12-18 20:24~20:31 KST.

## 1. 경로

| 구분 | 경로 (repo 루트 기준) |
|---|---|
| 실행 디렉터리 | `data/outputs/opt-bench6-20261218-202559/` (gitignored) |
| 공용 데이터 디렉터리 | `data/outputs/opt-bench6-20261218-202559/data/` (`app.db`, cache, books) |
| 콜드 출력 | `…/out/` (pages 36, translated.cbz, translation.{json,md,html}) |
| 웜1 출력 | `…/out-warm1/` |
| 웜2 출력 | `…/out-warm2/` |
| 콜드 로그 | `…/run.log`(ANSI 원본), `…/run.clean.log`(ANSI 제거), `…/exit.txt`, `…/cold_start.txt`, `…/cold_end.txt` |
| 웜 로그 | `…/run-warm1.log`, `…/run-warm1.clean.log`, `…/exit-warm1.txt`, `…/warm1_start.txt`, `…/warm1_end.txt`, 웜2 동일 |
| 테스트 로그 | `…/workspace-test.log` (cargo test --workspace --no-fail-fast 원본) |
| 요약 JSON | `…/summary-cold.json`, `…/summary-warm1.json`, `…/summary-warm2.json` (페이지별 타이밍 포함) |
| 픽셀 분석 JSON | `…/pixels-cold.json`, `…/pixels-warm1.json`, `…/pixels-warm2.json` |
| 텍스트 품질 JSON | `…/quality.json` |
| 분석 스크립트 사본 | `…/summarize.py`, `…/quality.py`, `…/pixels.py`, `…/crops.py`, `…/warm.sh` |
| 육안 비교 PNG | `docs/qa/opt-e2e5-p01-compare.png`, `p03`, `p20`, `p26`, `p33` (좌: 원본 / 우: 번역본, 우측 빨간 상자 = region bbox) |
| 스크래치 | `/private/tmp/claude-501/s/186141051503/scratchpad/opt5/` (venv, 스크립트 원본) |

## 2. 실행 명령

```bash
git rev-parse HEAD                       # 07c0ba8191b20bfcbac01c7a16c62f597c28a630
cargo test --workspace --no-fail-fast > …/workspace-test.log 2>&1      # TEST_EXIT=0
cargo build -p translate-jap-server --release --bin translate-jap      # Finished in 12.03s

D=data/outputs/opt-bench6-20261218-202559
# 콜드 (fresh data dir, --force)
TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info \
  /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1   # EXIT=2
# 웜1, 웜2 (같은 data dir, --force 없음, 순차)
… translate "$IN" --from 1 --to 36 --out "$PWD/$D/out-warm1" --json   # EXIT=0
… translate "$IN" --from 1 --to 36 --out "$PWD/$D/out-warm2" --json   # EXIT=0
cargo test -p translate-jap-server translate_book_warm_run_fast_paths_every_rendered_page   # 1 passed, 0.06s
```

## 3. 실행 요약 (summary JSON에서 추출)

| 항목 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| 벽시계 (`/usr/bin/time -l` real) | 205.42s | 24.02s | 9.60s |
| user / sys | 289.14s / 109.62s | 11.57s / 1.49s | 11.51s / 1.44s |
| max RSS | 1,825,193,984 B (1.70GiB) | 1,151,582,208 B (1.07GiB) | 920,993,792 B (0.86GiB) |
| peak memory footprint | 5,020,537,632 B (4.67GiB) | 1,505,970,072 B (1.40GiB) | 1,440,024,304 B (1.34GiB) |
| exit code | 2 | 0 | 0 |
| total / done / failed | 36 / 35 / 1 | 36 / 36 / 0 | 36 / 36 / 0 |
| book_id (batch finished) | 01701b99-7599-426a-9614-31bf38e78b23 | b1c14710-a2f2-4034-98ac-c729d029bf39 | cf321e5f-0a2c-42af-8d5f-c45f561e965d |
| 단계 합계 decode / detect / ocr (ms) | 2,857 / 24,804 / 26,453 | 2,758 / 638 / 26 | 2,802 / 635 / 19 |
| 단계 합계 translate / inpaint / typeset (ms) | 308,002 / 46,770 / 7,352 | 14,507 / 1,459 / 3,817 | 16 / 1,394 / 3,807 |
| 페이지 total 합 (ms) | 370,704 | 23,415 | 8,928 |
| translate P50 / P95 / max (ms) | 8,921 / 16,967 / 29,929 (p25) | 1.0 / 3 / 14,473 (p14) | 0 / 1 / 2 |
| translate 캐시 히트 (translate_ms>0 페이지 기준) | 0 / 31 | 30 / 31 | 31 / 31 |
| 번역 호출 페이지 (미스, translate_ms>0) | 31 (실패 p14 포함) | p14 1 | 0 |
| 영역 없는 페이지 (translate 0, 호출 없음) | p1, p2, p34, p35, p36 | 동일 | 동일 |
| 검증 재시도 경고 (`translation validation failed, retrying`) | 18 | 2 | 0 |
| `after retries` 경고 | 5 | 1 | 0 |
| rescue 로그 (start/succeeded/failed) | 5 / 4 / 1 | 1 / 1 / 0 | 0 / 0 / 0 |
| `[page.failed]` | `page 14 FAILED: llm error: translation validation failed after 3 attempt(s)` | 없음 | 없음 |

### 3.1 콜드 rescue 상세 (로그 순서)

| 시각(UTC) | 남은 id | 결과 |
|---|---|---|
| 11:26:21 | [2, 3, 11] | 3/3 recovered (calls=3) |
| 11:27:07 | [3] | 1/1 recovered |
| 11:27:24 | [9] | **failed_ids=[9]** (calls=2, recovered=0) → p14 실패 |
| 11:28:24 | [2, 3, 5, 10] | 4/4 recovered (calls=5) |
| 11:28:42 | [13] | 1/1 recovered |

rescue 로그에 page 번호가 없어서 대응 페이지는 실패 페이지(p14)만 확정된다. 나머지 4건의 페이지 번호는 로그로 확정하지 못했다.

### 3.2 웜1 rescue 상세
- 11:30:01 remaining=[9, 20] → `llm rescue succeeded calls=3 recovered=2` (p14). 콜드 실패 페이지가 웜1에서는 rescue로 성공했다.

## 4. 페이지별 타이밍 (1-based 페이지 번호, ms)

| 페이지(1-based) | cold total ms | cold translate ms | warm1 total ms | warm1 translate ms | warm1 hit | warm2 total ms | warm2 translate ms | warm2 hit |
|---|---|---|---|---|---|---|---|---|
| 1 | 1172 | 0 | 222 | 0 | N | 342 | 0 | N |
| 2 | 1070 | 0 | 204 | 0 | N | 322 | 0 | N |
| 3 | 17235 | 14901 | 282 | 0 | Y | 269 | 0 | Y |
| 4 | 6799 | 4968 | 242 | 1 | Y | 243 | 1 | Y |
| 5 | 7529 | 5665 | 281 | 1 | Y | 273 | 0 | Y |
| 6 | 15539 | 12872 | 249 | 1 | Y | 248 | 0 | Y |
| 7 | 13575 | 11672 | 267 | 0 | Y | 267 | 1 | Y |
| 8 | 11536 | 9670 | 235 | 1 | Y | 233 | 0 | Y |
| 9 | 11236 | 9137 | 280 | 1 | Y | 271 | 1 | Y |
| 10 | 10926 | 8933 | 250 | 3 | Y | 242 | 0 | Y |
| 11 | 11527 | 9722 | 244 | 0 | Y | 250 | 0 | Y |
| 12 | 10403 | 8585 | 283 | 0 | Y | 283 | 1 | Y |
| 13 | 8080 | 6383 | 272 | 0 | Y | 269 | 0 | Y |
| 14 | 실패 | - | 14888 | 14473 | N | 266 | 1 | Y |
| 15 | 17029 | 15087 | 289 | 1 | Y | 282 | 1 | Y |
| 16 | 11806 | 9331 | 286 | 1 | Y | 285 | 1 | Y |
| 17 | 9153 | 7690 | 311 | 0 | Y | 280 | 2 | Y |
| 18 | 9437 | 7418 | 280 | 13 | Y | 278 | 1 | Y |
| 19 | 15981 | 13871 | 301 | 1 | Y | 258 | 1 | Y |
| 20 | 13929 | 12138 | 278 | 1 | Y | 259 | 0 | Y |
| 21 | 7579 | 6107 | 261 | 1 | Y | 246 | 0 | Y |
| 22 | 7188 | 5439 | 232 | 1 | Y | 236 | 0 | Y |
| 23 | 8218 | 6357 | 234 | 0 | Y | 233 | 0 | Y |
| 24 | 19982 | 16967 | 248 | 1 | Y | 247 | 0 | Y |
| 25 | 32497 | 29929 | 247 | 1 | Y | 244 | 1 | Y |
| 26 | 25241 | 23027 | 247 | 1 | Y | 240 | 1 | Y |
| 27 | 15031 | 13090 | 251 | 1 | Y | 253 | 1 | Y |
| 28 | 12114 | 10157 | 259 | 1 | Y | 252 | 1 | Y |
| 29 | 10698 | 8921 | 257 | 1 | Y | 265 | 0 | Y |
| 30 | 11822 | 9874 | 254 | 1 | Y | 276 | 1 | Y |
| 31 | 9262 | 7966 | 246 | 0 | Y | 255 | 0 | Y |
| 32 | 2524 | 1579 | 180 | 0 | Y | 187 | 0 | Y |
| 33 | 2274 | 546 | 180 | 0 | Y | 199 | 0 | Y |
| 34 | 627 | 0 | 129 | 0 | N | 131 | 0 | N |
| 35 | 695 | 0 | 122 | 0 | N | 107 | 0 | N |
| 36 | 990 | 0 | 124 | 0 | N | 137 | 0 | N |

- `translate ms 0 · N` 인 1·2·34·35·36 페이지는 영역이 없어 LLM을 호출하지 않는다(`translation.json` regions 0).
- 콜드 p14 `실패(원본 폴백)`: 출력 `out/pages/014.webp`는 원본과 변경 픽셀 0(원본 폴백 확인).

## 5. 품질 원시 수치

### 5.1 텍스트 (`quality.py` → `…/quality.json`)

| 실행 | 영역 수 | 실질 한자/가나 잔존(`ko`) | 기호 `・`/`ー` 잔존 | 라틴 단어 잔존 (페이지, 토큰) | ko 빈 영역 |
|---|---|---|---|---|---|
| 콜드 | 473 | **0** | 3 (p17 `야・・・똥・・・메・・・`, p18 `자ー...님...`, p30 `오ー`) | 15 (아래) | 31 (p14 실패 페이지 21 포함) |
| 웜1 | 473 | **0** | 4 (위 3 + p14 `사과 사탕 최고ー♪`) | 15 | 13 |
| 웜2 | 473 | **0** | 4 | 15 | 13 |

라틴 잔존 목록(콜드·웜 동일, 캐시 재사용): p4 `kadar`, p6 `together`, p19 `effect`, p20 `exposed`, p20 `Fuu`/`taao`/`oo`/`mes`/`oooo`/`quee`/`queuu`/`queee`, p21 `wN`, p25 `hehe`, p27 `pampetly`.
- p20 `exposed`: `색기를 드러내서 exposed 하세요` (jp `スケベを人に晒してっ`)
- p4: `그놈들한테 이 kadar 흔들리고 있었구나...` (jp `どれだけアイツらに振り回されているのさ・・・っ`)

### 5.2 픽셀·bbox (`pixels.py`, 변경 판정 = 채널 최대 차이 > 20)

| 페이지 | 콜드 영역 | 변경 px (비율) | bbox 밖 변경 px | 최대 bbox 밖 거리 | 가장자리 최소 여백 |
|---|---|---|---|---|---|
| p1 (표지) | 0 | 0 (0.000%) | 0 | — | — |
| p3 | 14 | 115,899 (2.044%) | 0 | 0 | 122 px |
| p20 | 16 | 197,566 (3.459%) | 5,200 | 8.57 px (인페인트 halo) | 24 px |
| p26 | 22 | 126,403 (2.222%) | 2,180 | 6.73 px | 139 px |
| p33 | 1 (`33`) | 1,751 (0.031%), bbox 내 45.8% (1,751/3,821) | 0 | 0 | 101 px |

웜1·웜2의 픽셀 결과는 콜드와 바이트 단위로 동일 수치였다(같은 번역 캐시·같은 렌더). 원본 파일: `~/Downloads/山姫の実 好美 第3話/NN.webp`.

### 5.3 육안 판정 근거 (PNG 확인)
- p3: 말풍선 내 번역문 대부분 자연스럽게 배치, r7 `時には夜になってからも → 때로는 밤이 되어도`(축약 유지). 텍스트가 bbox 밖으로 나가는 픽셀 없음.
- p20: 번역 적용되었으나 로마자 잔존(`Fuu taao... oo... mes...oooo`, `quee...queuu♡ queee♡♡`, `exposed`). 원본 말풍선 배경이 흰색으로 치환된 영역이 많고 일부 영역에 아트 흔적이 보인다(원인 미확정).
- p26: 대부분 말풍선 번역 배치. 작은 말풍선(면적 2,706~3,953 px 영역 다수)의 글자가 작아 가독성이 떨어진다.
- p33: 원본 굵은 `33` 서체가 사라지고 얇은 기본 서체 `33`으로 재조판됨. 내용은 보존(`33 => 33`), 서체는 보존되지 않음.
- p1: 원본과 픽셀 동일(표지 제목 보존).

## 6. 실패 목록
- 콜드: p14 (idx 13). 마지막 이슈 `ChineseMix { id: 9, text: "이렇게 거리에 서서 축제의来往을 바라보는 것도" }`. 3회 시도 + rescue 2회 실패.
- 웜1: 실패 0. 같은 페이지가 rescue로 성공(`이렇게 거리 위에 서서 축제의 드나드는 사람들을 바라보는 것도`).
- 웜2: 실패 0.

## 7. 캐시 히트 목록
- 웜1 translate 미스: p14(1-based) 한 페이지. 나머지 영역 있는 30 페이지 히트.
- 웜2 translate 미스: 없음(영역 있는 31 페이지 전부 히트).
- 영역 없는 페이지 1·2·34·35·36은 `cache_hit_translate=false`로 기록되지만 LLM 호출이 없어 translate 0ms다.

## 8. 산출물 완결성
| 항목 | 콜드 | 웜1 | 웜2 |
|---|---|---|---|
| `pages/*.webp` | 36 | 36 | 36 |
| `translated.cbz` 엔트리 | 39 (webp 36) | 39 | 39 |
| `translation.json` pages / regions | 36 / 473 | 36 / 473 | 36 / 473 |
| `translation.md` `## ` | 36 | 36 | 36 |
| `translation.html` `<section` | 36 | 36 | 36 |
| 실패 페이지 원본 폴백 | p14 (변경 px 0) | 없음 | 없음 |

## 9. 테스트 (workspace-test.log)
| 바이너리 | passed | failed | ignored |
|---|---|---|---|
| core | 7 | 0 | 0 |
| llm lib | 72 | 0 | 1 (`contract_tests::live_translate_short_lines`) |
| llm `llm_http_mock` | 29 | 0 | 0 |
| ml lib | 102 | 0 | 0 |
| render lib | 12 | 0 | 0 |
| render `render_tests` | 17 | 0 | 0 |
| server lib | 81 | 0 | 1 (`process_page_overlapped_success_renders_done_with_clean_and_translation`, 폰트 필요) |
| server bin | 5 | 0 | 0 |
| server `api_integration` | 12 | 0 | 0 |
| **합계** | **337** | **0** | **2** |

- `grep -c warning` on workspace-test.log = 0.
- `translate_book_warm_run_fast_paths_every_rendered_page`: `1 passed; 0 failed`, 0.06s.
- 이번 실행은 1회다. 간헐 실패(review4의 ml `build_session_missing_path_returns_missing_model`)는 재현되지 않았다. 간헐성 판정은 여러 번 실행해야 한다.

## 10. 프로세스 정리
- 이번 작업에서 서버(`translate-jap serve`)를 띄우지 않았다. 실행한 프로세스는 `translate-jap translate` 3회(모두 종료, exit 기록 있음)뿐이다.
- 기존 `./target/release/translate-jap serve --port 8799 --no-warmup`(PID 31590, 다른 세션 소유로 보여 건드리지 않음)와 Ollama(llama-server PID 68327) 유지.
- git: 읽기 전용(`rev-parse`, `status`, `check-ignore`)만 사용.
