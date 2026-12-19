# Orca 운영 지표 — 단계별 대기 시간 + 품질 쌍 기록

> 목적: 병목이 **모델**인지 **게이트(보고·검증·리뷰)** 인지 데이터로 판단하고, 속도 개선이 품질을 해치지 않았는지 항상 쌍으로 확인한다.
> 원칙: **속도 지표와 품질 지표는 항상 같은 표에 쌍으로 기록**한다. 한쪽만 좋아진 변경(예: 리뷰 생략으로 lead time만 단축, 재작업률 상승)은 채택하지 않는다.
> 도구: [`scripts/orca_metrics.py`](../../scripts/orca_metrics.py) — Orca inbox JSON에서 워커별 메시지 타임라인/응답 지연을 계산해 아래 표에 붙여넣을 수 있는 Markdown을 출력한다.

## 1. 단계 정의 (타임스탬프)

| 기호 | 시점 | 측정 방법 |
|---|---|---|
| `t0` | 워커 dispatch | `receipts/<spec>.json` 파일 mtime(시작 직후 기록) |
| `t1` | 첫 소스 편집 | `find crates -type f -mmin` 또는 git diff mtime (선택) |
| `t2` | 빌더 테스트 Green | 빌더 보고의 최종 `cargo test` 시각(보고 본문 기재 권장) |
| `t3` | 빌더 보고 도착 | `worker_done`/`status` 메시지 `created_at` (Orca inbox) |
| `t4` | 코디네이터 검증 완료 | 코디네이터가 독립 `cargo test` 실행 후 task를 completed로 바꾼 시각 |
| `t5` | 커밋/머지 | `git log` 커밋 시각 |

파생 지표:
- **Lead time** = `t5 - t0` (전체 소요)
- **Build time** = `t2 - t1` (모델 작업 시간)
- **Report lag** = `t3 - t2` (빌더가 완료 후 보고까지 지연)
- **Verification wait** = `t4 - t3` (코디네이터 검증 대기 — **게이트 병목 후보**)
- **Merge lag** = `t5 - t4` (문서/커밋 게이트)

## 2. 품질 지표 (속도와 쌍으로 기록)

| 지표 | 정의 | 목표(가이드) |
|---|---|---|
| **First-pass acceptance** | 추가 후속 지시 없이 코디네이터 검증을 1회에 통과한 비율 | ≥ 80% |
| **Rework rate** | 완료 후 후속 명세/메시지로 재작업이 필요했던 작업 수 / 전체 작업 수 | ≤ 20% |
| **Revert/hotfix rate** | 머지 후 7일 내 revert 또는 별도 수정 커밋이 필요한 비율 | 0%에 가깝게 |
| **Escaped defect** | 빌더 완료·리뷰 후 E2E/사용자 검증에서 발견된 결함 수(심각도별) | P0 = 0 |
| **Reviewer precision** | 리뷰어가 지적한 P0/P1 중 실제 코드 상태와 일치한 비율(표본 검증) | ≥ 80% |
| **TDD evidence completeness** | 보고에 (테스트 매트릭스 + 실제 명령 + Red 실패 이름/메시지 + 최종 통과 수/실패 0)이 모두 있는 작업 비율 | 100% |
| **Test delta** | 동작 변경당 추가된 테스트 수 / 제거·약화된 기존 테스트 수 | 제거·약화 0 |

## 3. 기록 방법 (완료 시마다)

1. 워커 완료 보고를 받으면 아래 표에 행을 추가한다(빈칸은 `-`, 추정치는 `~` 표기).
2. `python3 scripts/orca_metrics.py --inbox /tmp/inbox_full.json` (또는 `orca orchestration inbox --run <id> --limit 200 --full --json > /tmp/inbox_full.json`)으로 메시지 타임라인을 확인해 `t3`/보고 누락 여부를 채운다.
3. 한 주기에 한 번, 4장 "병목 판정"을 갱신하고 게이트 개선안을 1개만 채택한다.
4. 지표 개선안은 **속도·품질 두 수치를 함께** 제시하고, 한쪽만 좋아지면 채택하지 않는다.

## 4. 기준선 (2026-12-18, run_d2e17d72abe2)

시간대 KST. `t0`은 영수증 파일 mtime, `t3`은 Orca inbox `created_at` 기준.

| 작업 | 모델 | t0 | t3 보고 | Lead (t3-t0) | 보고 형태 | 검증 결과 | 품질 메모 |
|---|---|---|---|---|---|---|---|
| Reviewer-E2E-Backend (`ctx_b26b9bd80c9f`) | nemotron-3.5-super-vl:free | 11:40 | 11:59 | 20m | `worker_done` (outcome failed) | 리포트/QA 산출물 정상, 치명 결함 1건(CoreML) 발견 | 보고 preflight가 dirty tree로 차단 → failed로 기록됨 |
| Builder-UI 후속 (`ctx_ba8d027a2625`) | recursive/flint-v1.1:free | 11:40 | 12:51 | 71m | `status` (우회) | `cargo test` 60 passed, `trunk build` OK → 완료 | Red 컴파일 실패 증거 포함, 1회 통과 |
| Builder-Server 후속 (`ctx_f8c9a8339609`) | ~recursive/flint-latest:free | 11:41 | ~12:55(터미널만) | ~74m | **메시지 미전송** (terminal tail에만 보고) | `cargo test -p translate-jap-server` 59 passed → 완료 | 상태 메시지 누락으로 코디네이터가 터미널을 읽어야 했음(≈40m 감지 지연) |
| Builder-ML CoreML 수정 (`ctx_3672911712b3`) | recursive/flint-v1.1:free | 12:00 | 13:54 (보완 13:58) | 114m | 14:00 | N (TDD 매트릭스/Red 증거 보완 1회) | 1 | 0 (리뷰 대기) | +13 (총 44) | 실모델 Red 재현→CPU EP/PreferCPU로 해결, CLI 1p Green; 종료 후 없는 로그 대기 루프 ~10m 소실 |
| Reviewer-CodeML CoreML 리뷰/E2E (`ctx_29f662abdc80`) | nemotron-3.5-super-vl:free | 탐색 | 13:59 | 14:07 | 8m | 14:16 | Y | 0 | 0 | 0 | 스냅샷 HEAD `eb438b4` 일치, P0/P1 0·P2 2·P3 1, CLI 1~3p 3 done/0 failed·CoreML 오류 0건, `--force` LLM 734ms, 서버 health ok |
| Builder-ML P2/P3 정리 (`ctx_dc8d1ff895f2`) | recursive/flint-v1.1:free | 핵심 | 14:16 | 14:49(수동 status 파일) | 33m(훅 오차단 후 중단) | 15:05 | N(worker_done 본문 증거 훅 차단→모델 행동 이탈) | 0(코드 수정) | 0 | +6 (44→50) | P2 2건·P3 1건 해결, 50 passed/0 failed, 워크스페이스 182 passed/1 ignored; 훅 오차단 원인을 훅 완화+규칙 보강으로 수정 |
| Reviewer-Quality 품질/속도 벤치 (`ctx_c2349ed278eb`) | nemotron-3.5-super-vl:free | 탐색 | 15:05 | 16:15 | 70m | 16:20 | Y | 0 | 0 | 0 | 10p OCR CER 0.000(19 정상표본), 번역 적합성 3.9·유창성 3.85, 36p 26성공/10실패(LLM 검증 실패), P50 56.3s·P95 115.3s, 피크 RSS 1.94GiB; 시각 검열 미수행·p8 실패 |
| Reviewer-ML (`ctx_f559c3330091`) | nemotron-3-ultra-550b-a55b:free | 11:40 | 11:44(note) | 4m | `worker_done` | **리포트 부정확** (이미 수정된 Mutex/풀/타일 LaMa를 P0로 지적) | 정적 리뷰가 현재 워크스페이스와 불일치 → 재작성/폐기 필요 |

### 4.1 병목 판정 (데이터 기반)

- **모델 작업 시간**은 UI 71m, Server 74m, E2E 20m로 대체로 정상 범위였고, ML은 실모델 검증 때문에 길다.
- **게이트 병목 1 — 보고/완료 preflight**: 워크스페이스 공유 dirty tree 때문에 worker-mode 확장이 E2E·UI·Server 3명의 `worker_done`을 차단(전체 완료 워커의 60%). UI/Server는 status 우회로 해결했지만 Server는 상태 메시지 자체를 보내지 못해 코디네이터가 터미널을 직접 읽어야 했다.
- **게이트 병목 2 — 리뷰/검증 대기**: ML 리뷰 리포트는 11:44에 나왔지만 부정확해 폐기·재작성이 필요했고, 코디네이터의 검증·문서 갱신이 몰려 지연됐다.
- **결론**: 지금 최적화 대상은 모델 교체가 아니라 **① 완료 보고 채널 단일화(status/worker_done 중 하나로 강제, dirty tree preflight 제거) ② 리뷰어에게 현재 HEAD/working tree 스냅샷 확인 의무 부여 ③ 완료 즉시 코디네이터 검증을 1개씩 끝내는 큐 운영**이다.

### 4.2 게이트 개선 액션(채택안)

| 액션 | 속도 기대 | 품질 위험/보완 |
|---|---|---|
| 완료 보고는 `status` 메시지 한 경로로 통일(Orca preflight 우회, terminal tail 의존 제거) | 감지 지연 40m 제거 | 보고 양식 체크리스트(테스트 매트릭스/Red→Green/명령/통과 수)는 유지 |
| 리뷰어 보고에 "대조한 HEAD + 파일 해시/mtime" 명시 | 재리뷰 왕복 감소 | 스냅샷 불일치 리포트는 자동 반려 |
| 워커 완료 수신 즉시 코디네이터가 1개씩 검증(배치 금지) | verification wait 감소 | 검증 명령/결과를 README 로그에 기록 |
| 새 리뷰 규칙은 섀도 모드로 먼저 평가 (`REVIEW_SHADOW.md`) | 잘못된 리뷰 규칙으로 인한 재작업 방지 | eval 세트 합격 전에는 차단 규칙으로 승격 금지 |

### 4.3 정책 적용 현황 (2026-12-18)

- ✅ 단계별 대기 시간 측정: `scripts/orca_metrics.py` 추가·실행 확인(타임라인/응답 지연/붙여넣기 행 출력).
- ✅ 속도·품질 쌍 기록: 이 문서 표 + `AGENTS.md` 9장 규칙.
- ✅ 변경 등급: `APPROVAL_TIERS.md` + 명세 `28/29/30/31/32`에 `Change tier` 기입 완료, 템플릿에 항목 추가.
- ✅ 섀도 모드: `REVIEW_SHADOW.md` + `shadow-log.md`에 S1(리뷰 5건 소급, 실제 stale 1건=TP), S2(ML 다중 세션 E2E, TP 1건), S3(관찰 대기) 기록.
- ✅ 공용 정책 파일/훅: `AGENTS.md`, `TDD_DISPATCH.md`, 템플릿, `docs/README.md`, 저장소 추적 훅 사본 `scripts/hooks/orca-worker-mode.ts`(+설치 안내).
- ✅ `32-builder-ml-coreml-fix` 완료 행 기록(위 표): t0 12:00 → t3 13:54 → t4 14:00, 보완 1회(N). 다음 작업(`33-reviewer-ml-coreml-fix`, dispatch `ctx_29f662abdc80`)부터 신규 자동 강제 훅·래퍼 적용.
- ✅ `33-reviewer-ml-coreml-fix` 완료 행 기록: Lead 8m, first-pass Y, 스냅샷 일치, 코드/E2E 리뷰 통과(주의 P2/P3는 `34-builder-ml-review-cleanup`으로 선수정).
- ✅ `34-builder-ml-review-cleanup` 처리: 워커가 P2/P3 수정과 전체 보고서를 작성했으나, 완료 보고 본문(3문장 요약)에 "테스트 매트릭스" 문구가 없어 pi 정책 훅이 `worker_done`을 차단 → 모델이 훅 소스를 찾으려 루트 `/` 전체 grep(52분 정체) 후 코디네이터가 터미널 인터럽트로 중단. 작업 내용과 보고서는 `/tmp/orca_reports/builder_ml_p2_p3_report.md`에 보존되어 있었고, 코디네이터가 `cargo test -p translate-jap-ml` 50 passed / 0 failed / 0 ignored 및 `cargo test --workspace` 182 passed / 1 ignored / 0 failed로 직접 검증·수락.
  - 재발 방지: `scripts/hooks/orca-worker-mode.ts`의 빌더/리뷰어 규칙과 차단 사유에 필수 증거 문구 예시를 명시하고, 루트 `/` 전체 검색(grep/rg/find ... /)을 차단. `install_hooks.sh`로 `~/.pi/agent/extensions/` 동기화 완료.
- ✅ `35-reviewer-quality-bench` 완료: Lead 70m, first-pass Y, 코드 변경 0. 결과: OCR 정상 표본 19개 CER 0.000(단 detector 병합 2건·표지 가짜검출 1건), 번역 평균 적합성 3.9/5·유창성 3.85/5·자동 위반 0, 36페이지 26성공/10실패(모두 LLM 검증 실패 — JapaneseRemains/ChineseMix/InvalidJson), P50 56.3s·P95 115.3s·총 23.73m(인페인팅 ~70% 병목), 피크 RSS 1.94GiB·footprint 3.29GiB. 산출물 `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`.
- ▶️ `36-reviewer-translation-engine-spike` 시작 예정(35 결과를 기준선 A로 재사용).
- ⚠️ ML 워커는 자동 강제 패치 이전에 시작된 세션이라 완료 보고에 테스트 매트릭스/Red 증거가 누락 → 코디네이터가 `TDD_DISPATCH.md` 표준 블록을 재첨부해 보완 보고를 받은 뒤 수락. 신규 워커는 pi 훅이 같은 누락을 전송 단계에서 차단한다.

## 4.4 최적화 웨이브 결과 (2026-12-18, 37~48)

| 작업 / dispatch | 모델 | tier | 결과 | 품질 | 테스트 증감 |
|---|---|---|---|---|---|
| 37r2/42 LaMa 필터·coarse (`ctx_d8a4491768cd`/`ctx_667605c4de3c`) | Claude Haiku 5.5 medium / opencode-go iceman | 핵심 | inpaint 40~84s → **1.1~1.9s/페이지** (30× 감소, 기준선 1215s→41s) | 비마스크 변경 0, coarse 마스크 내 블러 트레이드오프(windowed 폴백) | +31 (ml 99) |
| 38/41 LLM 검증·복구 (`ctx_f73e30f5a106`/`ctx_f9cc5913bff8`) | free→Claude Haiku | 핵심 | JSON 균형 추출·기호 오탐 제거, 실패 10→7p | 실제 실패 회복, 재시도 계약 유지 | +26 (llm 81) |
| 39r3 pipeline (`ctx_744f6e960bc1`) | Claude Haiku 5.5 medium | 일상 | 번역·인페인트 중첩, 실패p 원본 폴백, PNG offload | 출력 36/36 완결성 | +33 (server 84) |
| 40 EngineSpike-R2 (`ctx_cda83fb1aa20`) | Claude Haiku 5.5 medium | 탐색 | 4B/Qwen3/하이브리드 모두 **No-Go** | 기준선 유지 결정 | 0 |
| 43r3 detector dedupe (`ctx_39571a108414`) | opencode-go subq-savant | 일상 | 세로열 병합 가드·cross-class 중복 제거 (p1 중복 2→1) | p3는 tall strip 분할로 별도 해결 | +7 |
| 44/48 E2E (`ctx_caac37cc8e92`/`ctx_86eb345cc3ee`) | opencode-go subq-savant | 탐색 | 23.7분→**4.85분 (4.9×)**, 실패 10→5, InvalidJson 0 | **P0 2건 해소**, p3 6→14영역, 말풍선 넘침 잔여 | 0 (검증 287p/2i) |
| 45 mask scope (`ctx_cdcb9f6addcb`) | opencode-go subq-savant | 일상 | bbox0 오검출 제거·마스크 스코프·캐시 키 분리 | p1 픽셀 변경 0, p33 변경 0.15% | +14 |
| 46 LLM budget/retry (`ctx_571bffcbc02c`) | opencode-go subq-savant | 핵심 | num_predict 4096, 재시도 3회(0.2/0.1/0.3) | InvalidJson 2→0; 실패 집합 변동 잔여 | +23 (llm 81) |
| 47 tall split (`ctx_13c8dc2c18eb`) | opencode-go subq-savant | 일상 | p3 tall strip 마스크 y-공백 분할(6/4밴드) | p3 병합 잡음 소멸 | +12 (ml 99) |

- **미해결/후속**: translate 379s(82%) 병목(재시도 24회·출력 4096), 실패 페이지 5p 집합 불안정(ChineseMix/JapaneseRemains), 말풍선 경계 넘침·작은 글자·OCR `ー` 반복 잡음.
- **모델 전환 기록**: Claude CLI 주간 한도 99%(리셋 20:00 KST)로 1% 우선 정책을 소진 → OpenRouter 무료 일일 한도(리셋 09:00 KST) 소진 → **opencode-go/subq-savant-1.4-free**로 42~48 수행(전부 정상 완료).

## 4.5 웨이브 5·6 최종 결과 (2026-12-18, 53~57)

| 항목 | 기준선 | 최종(웨이브6, HEAD 07c0ba8) | 배율/판정 |
|---|---:|---:|---|
| 콜드 36p 벽시계 | 1,423.8s | **205.42s** | 6.93× (translate 308s, 실패 1p 간헐) |
| 웜 재실행 1 | — | **24.02s** | **59.3×** (캐시 히트 30/31) |
| 웜 재실행 2 | — | **9.60s** | **148×** (캐시 히트 31/31, translate 0.02s) |
| 같은 book 배치 fast path | 196.75s 콜드 | **0.06s** (36p 단위) | ~3,000×+ (단위 검증; CLI 새 book 미적용) |
| inpaint(콜드) | 1,215.1s | 51.3s | 23.7× 감소(페이지당 40~87s→1.4~2.1s) |
| 번역 실패 페이지 | 10/36 | 0~1/36 (간헐) | ~10× 감소; rescue가 대부분 구제 |
| 한자 잔존 | 6영역(웨이브5) | **0** | ✅ 제거 |
| 워크스페이스 테스트 | 182 | **337 passed / 0 failed / 2 ignored** | +155 |

- 구현 요지: LaMa coarse 1회 추론(30×), 번역 캐시 키 previous 제외·PROMPT_VERSION v2(웜 100% 히트), 부분재번역+id별 rescue, 한자 1자 거부, OCR 정규화/기호 제외/tall split, 렌더 fit, 마스크 스코프/오검출 제거, 완료 페이지 fast path.
- 잔여: 콜드 간헐 1p(p14 ChineseMix 来往), 라틴 잔존 15토큰(p20 등), p26 소형 글자·p33 서체, CLI 새 book으로 배치 fast path 미실측, 콜드 50배는 35B LLM 직렬 한계로 미달.

## 4.6 웨이브 7 최종 결과 (2026-12-18, 58~61, HEAD 5330064/코드 b149cc4)

| 항목 | 기준선 | review5 | **review6 최종** | 판정 |
|---|---:|---:|---:|---|
| 웜 재실행 (book 재사용+fast path) | 1,423.8s | 24.02s / 9.60s | **4.88s / 4.80s** | **291.8× / 296.6×** ✅ |
| fast path 실측 | 미적용(새 book) | 단위만 | **36/36 fast path, 동일 book_id** | ✅ CLI 실측 |
| 콜드 36p | 1,423.8s | 205.42s (35/1) | **212.92s (6.69×, 36/0, exit 0)** | 실패 0 ✅, 50× 한계 ❌ |
| 번역 실패 | 10/36 | 1/36 간헐 | **0/36** | ✅(단일 표본) |
| 라틴 4자+ 잔존 | — | 15 토큰 | **0** | ✅ |
| 한자 잔존 | — | 0 | **0** | ✅ |
| 테스트 | 182 | 337 | **377 passed / 0 failed / 2 ignored** | +195 |

- 잔여 품질(부분): p20 흰 인페인트 패치, p26 소형 말풍선 글자 크기, p33 원본 디스플레이 서체(굵기는 회복).
- 웨이브 7 커밋: `b149cc4`(58 ingest 재사용·59 LatinRemains/rescue×3/PROMPT v3·60 소형 글자/bold), `5330064` 문서.

## 5. 표 템플릿 (복사용)

| 작업 / dispatch | 모델 | tier | t0 | t3 | Lead | 검증 종료 t4 | First-pass? | Rework 수 | Escaped defect | 테스트 증감 | 비고 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `74-builder-check-gate` | `openrouter/recursive/flint-v1.1:free` | 일상 | 2026-12-19 |  |  | 2026-12-19 | Y | 0 | 0 | +31(sh) / -0 | `check.sh`+CI; 기본 fmt 단계는 기존 lint 부채로 실패(`--allow-lint-debt`) |
| `75-builder-model-gate` | `openrouter/nvidia/nemotron-3.5-super-vl:free` | 일상 | 2026-12-19 |  |  | 2026-12-19 | N | 1 | 0 | +17(py)→+18 | 판독기가 ANSI 로그를 못 읽는 결함을 코디네이터가 TDD로 수정 |
| `76-builder-proptest-render-ml` | `openrouter/recursive/flint-v1.1:free` | 핵심(ml) | 2026-12-19 |  |  | 2026-12-19 | Y | 0 | 0 | +proptest | 반례 없음 |
| `77-builder-proptest-llm` | `openrouter/~recursive/flint-latest:free` | 핵심(llm) | 2026-12-19 |  |  | 2026-12-19 | Y | 0 | 0 | +14 | 검증기 반례 없음 |
| `72/73/78/79 reviewer-*` | nemotron-3.5-super-vl·3-ultra(무료) / 78·79는 `openrouter/deepseek/deepseek-v4.1-flash-1214`(유료, 사용자 허용) | 탐색 | 2026-12-19 |  |  |  | N | 2 | 0 | 0 | 72 오판·73 부적절안 기각, 78/79는 web_search 402로 HF API로 대체 |
| `coordinator: GarbledText + 전송 재시도 + 기본 모델` | Claude Sonnet 5.5 | 핵심(llm,core) | 2026-12-19 |  |  | 2026-12-19 | Y | 0 | 0 | +11 llm, +1 core | 36p 36/0 실측으로 검증 |
| `coordinator: 번역 메모리(llm+server)` | Claude Sonnet 5.5 | 핵심(llm) | 2026-12-19 |  |  | 2026-12-19 | Y | 0 | 0 | +18 llm, +5 server | 36p 실측 일관성 0.897→1.000 |
| `<spec> / ctx_xxx` | `<model>` | 탐색/일상/핵심 |  |  |  |  | Y/N |  |  | +n / -0 |  |
