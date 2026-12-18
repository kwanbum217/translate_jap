# Worker: Reviewer-EngineSpike-R2 — 번역엔진 스파이크 비교 리포트 완성 (탐색, 읽기 전용 소스)

## Change tier
- **탐색**: 제품 코드·테스트는 수정하지 않는다. 리포트/증빙(`docs/reviews/translation-engine-spike.md`, `docs/qa/translation-engine-spike-data.md`, 기존 `docs/qa/engine-spike-*.json` 재사용/필요 시 `data/outputs/engine-spike-*/**`)만 남긴다. 채택은 사용자 승인 후 별도 핵심 등급 작업.

## Mission
중단된 worker 36 이어받기 — worker 36(`Reviewer-EngineSpike`, `ctx_c10514658d92`)이 Qwen3 배치 실행 중 Ollama runner 행(hang)으로 중단됐다. 이미 생성된 실측 산출물과 기준선을 사용해 **spec 36의 비교 스파이크 리포트를 완성**하라. 시간을 과도하게 쓰지 말고, 측정된 것과 추정/미실행을 정직하게 구분해 Go/No-Go 판정을 제출한다.

## 이미 확보된 산출물 (읽기 전용 재사용)
- 입력: `docs/qa/engine-spike-input-pages.json` — 9페이지(1~7, 9, 10; 페이지 8은 기준선 번역 실패로 제외) / 67영역 OCR 원문.
- (A) 기준선 LLM(Qwen4-35B) 단독: `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`, `data/outputs/speed-bench-20261218-155740/translation.json`·`run.log`.
- (B) TranslateGemma 4B: `docs/qa/engine-spike-result-translategemma-4b.json` — 67/67 응답, 총 43.1초, 페이지당 OCR 원문/번역/지연 포함.
- (C) Qwen3 8B: `docs/qa/engine-spike-result-qwen3-8b.json` — 직전 실행이 connection refused 60건으로 불완전(5/67만 유효). Ollama는 현재 정상 복구됨(방금 막힌 runner 정리, `qwen3:8b` 로드·생성 정상). **선택**: 평가 표본 20영역만 `docs/qa/engine-spike-run-standalone.py`로 재실행(최대 ~5분, `ollama stop qwen3:8b`로 뒤 정리). 시간이 부족하면 부분 결과임을 명시하고 진행.
- 실험 스크립트: `docs/qa/engine-spike-run-standalone.py` (수정 금지, 참고용).

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/orchestration/specs/36-reviewer-translation-engine-spike.md` (원래 요구사항·판정 기준·산출물 형식)
- `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`
- `docs/qa/engine-spike-input-pages.json`, `docs/qa/engine-spike-result-translategemma-4b.json`, `docs/qa/engine-spike-result-qwen3-8b.json`, `docs/qa/engine-spike-run-standalone.py`

## Required work
1. **평가 루브릭 먼저 명시**: 적합성/유창성 1~5점, 5/3/1 예시를 리포트에 먼저 적고, A(기준선)/B(4B)/C(Qwen3) 번역 라벨을 숨긴 채 순서를 섞어 **최소 20영역**을 채점(가능하면 67영역 전체 자동 위반 카운트도 집계). 평가자(본인)의 주관 한계 명시.
2. **자동 위반 집계**: (B)/(C) 결과에 spec 36의 자동 규칙(가나 잔존, 한자/중국어 혼입, 빈 번역, 길이비율 <0.3/>2.5, 거부/설명 문장)을 적용해 영역별 위반 수와 표본 예시를 표로 제시. (A) 기준선의 위반/실패 통계는 quality-bench에서 인용.
3. **하이브리드(D)**: B 결과에 결정론적 플래그 규칙을 적용해 플래그된 영역 수/비율을 계산하고, 검증자 호출이 필요한 영역 수·예상 호출 지연을 산출. **가능하면** 소수(예: 플래그 영역 3~5개) Qwen4-35B 검증자를 실제 1회 호출해 검증자 지연·수정 건수를 실측(로드에 ~1~2분 걸릴 수 있음; 무리면 미실행으로 표기하고 추정치와 명시). 플래그→수정/재번역 비율, 폴백 비용 추정, 최종 품질 비교.
4. **판정(Go/No-Go)**: spec 36 기준(평균 품질 LLM 단독 대비 -0.3 이내, 자동 위반 증가 0, 10페이지 지연 2배 이상 빠름/LLM 호출 50% 이상 감소)으로 판정. 미달·근거 부족 시 No-Go/보류를 정직하게. 12B는 시간/디스크(여유 ~21GB) 사유로 미실행 가능(명시).
5. **산출물**:
   - `docs/reviews/translation-engine-spike.md` (한국어): 스냅샷(HEAD 해시, mtime, KST 시각), 실행 명령 전문, 환경(모델/양자화/디스크/캐시), 엔진별 품질·지연(P50/P95/평균)·위반·피크 메모리 표, 하이브리드 표, 원문↔A/B/C 번역 대조표(≥20영역), 라이선스 표, Go/No-Go·한계·후속 제안(채택 시 계약/설정/캐시 키 변경 범위).
   - `docs/qa/translation-engine-spike-data.md`: 원시 데이터 요약·파일 경로·실행 로그. (기존 JSON은 덮어쓰지 말고 필요 시 새 파일명 사용; Qwen3 부분 재실행 결과는 `docs/qa/engine-spike-result-qwen3-8b-subset.json` 등 새 파일)
6. **완료 보고**: `orca orchestration send --type worker_done --subject "Reviewer-EngineSpike-R2 완료" --body-file <보고서 파일> --json` 로 제출 후 턴 종료. 보고에는 실행 명령, 핵심 수치(품질 평균 A/B/C, 위반 수, 지연, Qwen3 부분 여부, 하이브리드 플래그/호출 수), Go/No-Go, 산출물 경로, 미해결/한계 포함.
   - git 명령(커밋/체크아웃/리셋/브랜치/push) 금지 — 코디네이터가 커밋.
   - 소스 코드(`crates/**`, `scripts/**`, 루트 Cargo 등) 수정 금지. 프로세스는 모두 종료하고 서버를 띄웠다면 종료하라. 다른 모델 삭제 금지.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다. 이 작업은 소스 변경 없는 비교 측정이므로, 기존 테스트/이전 리뷰(quality-bench·ML/core/llm 리뷰)의 통과 근거를 확인·기록하는 데 목적이 있다.
