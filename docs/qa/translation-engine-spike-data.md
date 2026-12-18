# 원시 데이터: 번역 엔진 스파이크 R2 (translation-engine-spike)

리포트: `docs/reviews/translation-engine-spike.md`. 이 문서는 원시 데이터 요약, 파일 경로, 실행 로그 위치만 담는다. 기존 JSON은 덮어쓰지 않았다.

## 1. 스냅샷 (KST)
- 확인 시각: 2026-12-18 17:01 KST
- 저장소 HEAD: `bfb77d2`. 워킹 트리는 dirty 상태이며, 다른 워커의 미커밋 변경이 `crates/llm/src/{client.rs,lib.rs,validate.rs}`에 있다. 본 작업은 소스를 수정하지 않았다.
- 입력 mtime: `docs/qa/engine-spike-input-pages.json` 16:25, `docs/qa/engine-spike-result-translategemma-4b.json` 16:29, `docs/qa/engine-spike-result-qwen3-8b-rerun.json` 16:57, `data/outputs/quality-bench-20261218-155141/translation.json` 15:56 (KST).

## 2. 입력 구성
- 9페이지 / 67영역. `page_idx`는 0-based, `page_number` = idx+1, 원본 파일명 기준으로 `000,001,002,003,004,005,006,008,009`.
- 제외: `007.webp` (page_idx 7, page_number 8). 기준선 A가 검증 실패(2회 재시도 후)로 번역을 못 만들었다. `run.log`의 `[page.failed] page 8 FAILED` 줄과 일치한다.
- 영역 수: 000=2, 001=0, 002=6, 003=6, 004=12, 005=7, 006=9, 008=17, 009=8 (합 67).

## 3. 결과 파일

| 엔진 | 파일 | 상태 | 요약 |
|---|---|---|---|
| A 기준선 (Qwen4-35B) | `data/outputs/quality-bench-20261218-155141/translation.json`, `run.log` | 재사용 (미수정) | 9페이지 번역 성공 (영역 있는 페이지 8회 호출), 007.webp 실패 |
| A 속도 벤치 (36페이지) | `data/outputs/speed-bench-20261218-155740/` | 재사용 (미수정) | 36페이지 중 10 실패, 총 1,423,818 ms |
| B TranslateGemma 4B | `docs/qa/engine-spike-result-translategemma-4b.json` | 재사용 (미수정) | 67/67 OK, `summary.total_ms` 43,130 |
| C Qwen3 8B (원 실행) | `docs/qa/engine-spike-result-qwen3-8b.json` | **사용 금지** (미수정) | 5/67 OK, 62 connection refused. think가 옵션 안에 있어 thinking 모드 추정 |
| C Qwen3 8B (교정 재실행) | `docs/qa/engine-spike-result-qwen3-8b-rerun.json` | **신규** | 67/67 OK, `summary.total_ms` 18,821, `thinking_present` 전부 false, `eval_count` 합 550 |
| D 검증자 실측 (Qwen4, 1회) | `data/outputs/engine-spike-r2-20261218/verifier-005.json` | **신규** | 005.webp 플래그 4영역, wall 8,827 ms, load 6,358 ms, eval 84, `parse_ok` true, 판정 fix×4 |

## 4. 스크립트

| 파일 | 역할 | 상태 |
|---|---|---|
| `docs/qa/engine-spike-run-standalone.py` | 원 실행 스크립트 (think/keep_alive가 옵션 안에 있음) | **미수정**, 참고용 |
| `docs/qa/engine-spike-run-qwen3-rerun.py` | 교정본 (think/keep_alive 최상위, 타이밍 필드 기록, 실패 기록 후 계속) | 신규 |
| `docs/qa/engine-spike-verifier-call.py` | 하이브리드 검증자 1회 호출 (JSON 스키마, 플래그 영역 지정) | 신규 |
| `data/outputs/engine-spike-r2-20261218/analysis/analyze.py` | 67영역 자동 위반 집계 (spec 36 규칙) | 분석 사본 |
| `data/outputs/engine-spike-r2-20261218/analysis/scores.py` | 블라인드 점수 → 엔진 결합, 평균 계산 | 분석 사본 (cwd를 analysis/로 두고 실행) |

## 5. 실행 로그 및 명령

```text
# Qwen3 교정 재실행 (로그: data/outputs/engine-spike-r2-20261218/qwen3-rerun.log)
python3 -I docs/qa/engine-spike-run-qwen3-rerun.py qwen3:8b docs/qa/engine-spike-input-pages.json docs/qa/engine-spike-result-qwen3-8b-rerun.json
Model: qwen3:8b  Regions: 67  OK: 67  FAIL: 0  total_ms: 18821
Output: docs/qa/engine-spike-result-qwen3-8b-rerun.json

# 검증자 1회 (로그: data/outputs/engine-spike-r2-20261218/verifier-005.log)
python3 -I docs/qa/engine-spike-verifier-call.py docs/qa/engine-spike-input-pages.json docs/qa/engine-spike-result-translategemma-4b.json 005.webp data/outputs/engine-spike-r2-20261218/verifier-005.json 0,3,4,6
EXIT=0  (wall_ms 8827, load_duration_ms 6358, eval_count 84, prompt_eval_count 379)

# 워크스페이스 테스트
cargo test --workspace                  -> 1차: EXIT=101, translate-jap-llm 9 failed (다른 워커 편집 중). 로그: data/outputs/engine-spike-r2-20261218/cargo-test-workspace.log
cargo test --workspace --no-fail-fast  -> 2차: EXIT=0, 201 passed, 0 failed, 1 ignored (contract_tests::live_translate_short_lines). 로그: .../cargo-test-workspace-nofailfast.log
```

Ollama 상태: 측정 후 `qwen3:8b`, `translategemma:4b-it-q4_K_M`, `richardyoung/qwen4-35b-...:IQ3_XXS` 모두 `ollama stop`으로 언로드했고, `ollama ps`는 빈 목록이다. Ollama 서버 자체는 기동 상태로 두었다.

## 6. 엔진별 원시 통계 (`data/outputs/engine-spike-r2-20261218/stats.json`)

| 항목 | A (페이지 호출, 8건) | B (영역 호출, 67건) | C 재실행 (영역 호출, 67건) |
|---|---|---|---|
| 합계 (ms) | 48,752 | 43,130 | 18,821 |
| 평균 (ms) | 6,094 | 644 | 281 |
| P50 (ms, nearest-rank) | 4,066 | 464 | 229 |
| P95 (ms, nearest-rank) | 15,391 | 1,463 | 769 |
| 첫 페이지 콜드 제외 합계 (ms) | 33,361 | — | — |

A의 페이지별 `translate_ms` (quality-bench `run.log`): p1 15,391 · p3 4,644 · p4 5,427 · p5 3,192 · p6 2,170 · p7 2,633 · p9 11,807 · p10 3,488. p2는 영역 0이라 호출 없음.

B의 페이지별 합계 (ms): 000 4,137 · 002 3,682 · 003 2,885 · 004 8,442 · 005 2,764 · 006 5,271 · 008 12,252 · 009 3,697 · 001 0.

## 7. 자동 위반 집계 (67영역)

| 엔진 | 위반 영역 | 세부 | 여러 후보(" / ") 진단 |
|---|---|---|---|
| A | 0 | — | 0 |
| B | 35 | 길이 > 2.5: 35, 한자 혼입: 1 | 31 |
| C 재실행 | 13 | 가나 잔존: 12, 길이 > 2.5: 1 (`</think>`), 한자 혼입: 1 | 0 |

집계 결과 원본: `data/outputs/engine-spike-r2-20261218/analysis/table.json` (`summary.{A,B,C}.flagged` 에 영역별 사유 포함).

B의 플래그 페이지별 개수: 000 = 2, 002 = 3, 003 = 4, 004 = 8, 005 = 4, 006 = 6, 008 = 7, 009 = 1 (합 35, 페이지 8). C는 004 = 3, 005 = 3, 006 = 1, 008 = 4, 009 = 2 (합 13).

## 8. 블라인드 채점 원시

- 시트: `data/outputs/engine-spike-r2-20261218/analysis/blind_sheet.md` (라벨 X/Y/Z, 엔진 정보 없음)
- 매핑: `data/outputs/engine-spike-r2-20261218/analysis/blind_mapping.json` (채점 확정 후 공개)
- 결합 결과: `data/outputs/engine-spike-r2-20261218/analysis/scores_joined.json`
- 평균 (20영역, 적합/유창): A 4.10/4.25 (4.17), B 2.25/2.95 (2.60), C 3.20/3.60 (3.40)
- 한계: 단일 평가자, 기준선 텍스트를 사전에 본 상태라 블라인드 불완전. 자세한 내용은 리뷰 리포트 4장.

## 9. 검증자 원시 출력 (요약)

`verifier-005.json`의 `verdicts` (idx, verdict, ko):
- idx 0: `fix`, 여러 줄 — 원문 `まぁまぁ`가 그대로 섞임
- idx 3: `fix`, `............っ` (가나 그대로)
- idx 4: `fix`, `......` (원문 의미 상실)
- idx 6: `fix`, `まぁまぁ` (가나 그대로)

`raw` 필드에 모델 원출력 전문이 있다.

## 10. 증빙 파일 목록

- `docs/reviews/translation-engine-spike.md` — 리포트
- `docs/qa/translation-engine-spike-data.md` — 이 문서
- `docs/qa/engine-spike-result-qwen3-8b-rerun.json` — C 교정 재실행 결과
- `docs/qa/engine-spike-run-qwen3-rerun.py`, `docs/qa/engine-spike-verifier-call.py` — 신규 스크립트
- `data/outputs/engine-spike-r2-20261218/` — `qwen3-rerun.log`, `verifier-005.json`, `verifier-005.log`, `stats.json`, `cargo-test-workspace.log`, `cargo-test-workspace-nofailfast.log`, `analysis/` (table.json, blind_sheet.md, blind_mapping.json, scores.py, scores_joined.json, analyze.py)
- 기존 원본(미수정): `docs/qa/engine-spike-input-pages.json`, `docs/qa/engine-spike-result-translategemma-4b.json`, `docs/qa/engine-spike-result-qwen3-8b.json`(사용 금지), `docs/qa/engine-spike-run-standalone.py`
