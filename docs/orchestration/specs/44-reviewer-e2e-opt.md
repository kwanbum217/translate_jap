# Worker: Reviewer-E2E-Opt — 최적화 후 36페이지 실측 E2E 벤치·품질/출력 완결성 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 사람 승인 전 커밋 금지.

## Mission
최적화 웨이브(LaMa coarse, LLM 검증/JSON 복구, 파이프라인 중첩·실패 페이지 원본 폴백, detector 후처리) 적용 후 **동일한 36페이지 실측 E2E**로 속도·품질·출력 완결성을 독립 검증하라. 기준선은 `docs/reviews/quality-bench.md` / `data/outputs/speed-bench-20261218-155740/` (36p 총 벽시계 23.7분, 페이지별 inpaint 40~87초, 10페이지 LLM 검증 실패로 출력 누락).

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` (5~7장 변경 반영), `docs/reference/MODELS.md` 4장
- `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`
- `docs/orchestration/README.md` 최신 로그 (변경 내역·모델/환경)
- `crates/server/src/main.rs` CLI 인자(`translate <input> --from 1 --to 36 --out <dir> --force --json`)
- 현재 작업 트리 diff (`git diff --stat`): `crates/llm/`, `crates/ml/`, `crates/server/src/{pipeline,main}.rs` 변경분이 **미커밋** 상태다(기준: 현재 워킹 트리).

## Required work
1. **스냅샷 기록**: `git rev-parse HEAD`, `git status --short`, `git diff --stat`, `date` (KST). 미커밋 변경이 검증 대상임을 명시.
2. **워크스페이스 테스트**: `cargo test --workspace` 실행(느리면 충분한 timeout 또는 백그라운드+대기). 통과/실패/무시 수 기록. (실패 시 원인과 재현 명령을 리포트; 소스 수정 금지.)
3. **릴리스 빌드**: `cargo build -p translate-jap-server --release --bin translate-jap` (경고/에러 확인).
4. **실측 E2E (콜드, 캐시 오염 방지)**:
   - 새 데이터 디렉터리를 사용해 이전 캐시(clean/translate/render/DB)가 재사용되지 않게 하라:
     `TRANSLATE_JAP_DATA_DIR=data/outputs/opt-bench-<YYYYMMDD-HHMMSS>/data`
     `TRANSLATE_JAP_MODELS_DIR=$PWD/data/models` (모델은 기존 경로 재사용)
     `RUST_LOG=info`
   - 실행:
     `/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out data/outputs/opt-bench-<ts>/out --force --json > data/outputs/opt-bench-<ts>/run.log 2>&1` (time/로그 리다이렉트; `--json` 최종 요약 라인 보존; 셸 timeout 충분히 예: 900s; 백그라운드로 돌리고 완료 대기해도 좋다. 종료 후 프로세스 정리 확인.)
   - **총 벽시계 시간**, exit code, `summary`(성공/실패/캐시 히트/총 소요) 기록.
   - **단계별 합계/분포**: `run.log`의 `page processed` 라인에서 `decode_ms/detect_ms/ocr_ms/translate_ms/inpaint_ms/typeset_ms/total_ms`를 파싱해 합계·P50·P95·최대를 표로. 기준선(성공 26p 합계: decode 2.0s, detect 13.0s, ocr 13.2s, translate 176.2s, inpaint 1215.1s, typeset 4.3s, total 1423.8s; 전체 벽시계 23.7분)과 비교 배율 산출. 중첩 실행(translate/inpaint)로 합계≠벽시계임을 설명.
   - **실패/폴백**: `[page.failed]`/`ERROR` 로그 수와 원인 분류. 실패가 있더라도 출력 완결성 확인:
     - `out/pages/` 파일 수 = 36개(001.webp~036.webp)인지, 실패 페이지는 원본 폴백 WebP인지
     - `out/translated.cbz` 엔트리 수 = 36 (가능하면 Python zipfile로 확인)
     - `out/translation.json` 페이지 수/순서, md/html 페이지 수
     - exit code가 실패 수에 맞게 2인지(실패 0이면 0)
5. **품질 검증**:
   - 이전 기준선에서 실패했던 10페이지(LLM 검증 실패)가 이번에 번역되었는지/남은 검증 실패 수를 목록으로 제시(이전 런 `translation.json`과 페이지별 비교). `InvalidJson`/`JapaneseRemains`/`ChineseMix` 잔존 여부.
   - p1(첫 페이지) 중복 검출('그것은' 2회) 제거 여부, p3(3번째 페이지) 세로 열 병합이 분리되어 OCR 원문이 깨끗해졌는지(`translation.json`의 해당 페이지 regions jp/ko 확인; 기준선 `docs/qa/quality-bench-data.md`의 p1/p3 덤프와 비교).
   - 렌더 결과 육안 검사: 최소 페이지 1, 3, 33의 원본 vs 번역본 비교(이미지 read 가능; 과도하면 crop 저장 후 확인). 한국어 텍스트 가독성/잘림/오버레이, 남은 일본어, coarse 인페인팅 블러가 눈에 띄는지(마스크 영역) 기록. 필요 시 crop PNG를 `docs/qa/`에 저장(각 ≤1MB)하거나 `data/outputs/...` 경로를 인용.
   - 참고: 캐시가 아닌 콜드 실행이므로 LaMa coarse 1회 추론(~1.1s)이 모든 페이지에 실제 수행되어야 한다(`inpaint_ms` 분포로 확인).
6. **산출물**:
   - `docs/reviews/optimization-e2e-review.md` (한국어): 스냅샷, 실행 명령 전문, 환경, 테스트/빌드 결과, 총 벽시계·단계별 표·기준선 비교 배율, 실패/폴백/출력 완결성, 품질 검증(p1/p3/10페이지/육안), TDD 체크리스트 항목별 판정, 잔여 병목과 후속 제안(예: LLM 지연, coarse 품질 트레이드오프, windowed 폴백).
   - `docs/qa/optimization-e2e-data.md`: 원시 로그/요약/파일 목록 경로, 페이지별 타이밍 표 요약, 테스트 카운트.
   - 프로세스/서버 정리 확인. git 명령(커밋/체크아웃/리셋/push/add) 금지(코디네이터 담당). 소스 수정 금지.
7. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt 완료" --body-file <요약 파일 또는 본문> --json`. 요약에 핵심 수치(총 벽시계, inpaint/translate 합계, 배율, 실패 수, 출력 36/36, p1/p3/10p 결과, 테스트 결과)와 산출물 경로·한계를 포함.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.

## Constraints
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review.md`, `docs/qa/optimization-e2e-data.md`, `docs/qa/opt-e2e-*.png`(작게), `data/outputs/opt-bench-*` (gitignored), `/tmp`.
- 기존 `data/cache/` 및 모델 파일을 삭제/변경하지 말 것(콜드 실행은 별도 `TRANSLATE_JAP_DATA_DIR` 사용). 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 `git status`/`git diff`/`git rev-parse`만 허용). Ollama는 필요 시 사용(현재 실행 중, qwen4 모델).
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
