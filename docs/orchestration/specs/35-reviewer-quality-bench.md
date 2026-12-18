# Worker: Reviewer-Quality — OCR 인식률·번역 품질·속도 정량 검증 (읽기 전용 소스)

## Change tier
- **탐색**: 제품 코드·테스트는 수정하지 않고, 실제 모델/CLI 실행 결과와 품질·성능 측정 리포트(`docs/reviews/quality-bench.md`, `docs/qa/**`, `data/**`)만 작성한다. 머지 대상은 리포트/증빙.

## Mission
CoreML EP 수정 이후 실제 샘플 만화로 **10페이지 품질 정량 평가 + 36페이지 속도 측정**을 수행한다. OCR 인식률(문자 정확도/CER), 번역 적합성·유창성, 렌더 시각 품질, 단계별 지연(P50/P95)·피크 메모리를 측정해 `docs/reviews/quality-bench.md`에 근거와 함께 기록한다. **소스 코드·테스트는 수정하지 않는다.**

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 4장(ML), 6장(서버/파이프라인), 8장
- `docs/reference/MODELS.md` 1~4장
- `docs/reviews/e2e-pipeline-qa.md` (기존 표본/한계), `docs/qa/ml-coreml-fix-e2e.md` (수정 후 E2E)
- `crates/ml/examples/coreml_repro.rs`, `crates/server/src/main.rs` (CLI `--force` 등)

## Environment
- Rust: `source "$HOME/.cargo/env"`. 모델: `data/models/...`. 샘플: `~/Downloads/山姫の実 好美 第3話/01.webp..36.webp` (1967×2880).
- Ollama: `http://127.0.0.1:11434`, 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (이미 적재됨; 첫 호출 지연 가능).
- **소스 수정 금지**. 허용 쓰기: `docs/reviews/**`, `docs/qa/**`, `data/**`. 기존 다른 산출물 삭제 금지(새 디렉터리 사용). git 상태 변경 금지(읽기 전용 status/diff/log만).
- 장시간 프로세스는 종료하고, 서버 사용 시 기본 포트(8787) 대신 8799를 쓰고 반드시 종료한다.

## 측정 방법 (반드시 실제 실행)
### A. 10페이지 품질
1. release 바이너리 빌드:
   `cargo build -p translate-jap-server --release --bin translate-jap`
2. 새 출력 디렉터리로 1~10페이지 실행(캐시 무시):
   `./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 10 --out data/outputs/quality-bench-<timestamp> --force`
3. **OCR 인식률**:
   - 각 페이지의 `translation.json`에서 OCR 원문(`jp`)과 영역 좌표/이미지를 확보(좌표가 JSON에 없으면 `data/debug`/로그/페이지 이미지로 보완).
   - 10페이지 중 텍스트가 있는 페이지에서 **최소 20개 영역**을 표본으로 잡고, 원본 크롭과 OCR 결과를 대조해 ground truth를 수기 기록.
   - 문자 정확도 = `1 - (편집 거리 / 정답 문자 수)`, CER = `편집 거리 / 정답 문자 수`. 짧은 줄/긴 줄, 세로쓰기/가로쓰기, 작은 글씨 여부를 구분해 표로 기록.
   - 중복 검출(narration/speech 동일/근접 좌표) 비율도 페이지별로 기록.
4. **번역 품질**:
   - 최소 20개 영역에 대해 적합성(원문 의미 보존)과 유창성(한국어 자연스러움)을 각 1~5점 루브릭으로 평가(5=완전/자연, 3=부분/어색, 1=오역/누락). 평가 기준과 표본을 리포트에 명시.
   - 자동 검증: 가나 잔존, 한자/중국어 혼입, 거부·설명 문장, 빈 번역, 길이 초과, 용어집 일관성 위반 건수.
   - LLM 검증 재시도(`validation failed, retrying`) 발생 페이지/횟수 기록.
5. **시각 품질**: 렌더된 `pages/001~010.webp`를 열어 잘림/겹침/인페인팅 흔적/폰트 크기 문제를 페이지별 체크리스트로 기록(발견 시 좌표/영역 번호).

### B. 36페이지 속도
1. 새 출력 디렉터리로 전체 실행(가능하면 `--force`; 캐시 히트 여부 명시):
   `./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out data/outputs/speed-bench-<timestamp> --force`
2. 로그의 `page processed ... decode_ms/detect_ms/ocr_ms/translate_ms/inpaint_ms/typeset_ms/total_ms`를 페이지별로 수집해 **P50/P95/평균/최대**와 합계를 계산. 캐시 히트/미스, 실패/재시도 페이지를 구분.
3. 피크 메모리: `/usr/bin/time -l` 또는 주기적 `ps -o rss` 샘플링으로 측정(방법 명시). 서버 경로가 필요하면 `serve --port 8799 --no-warmup`로 1~3페이지 작업을 1회 스모크하고 SSE 완료/실패 이벤트를 기록(과도하면 CLI 결과와 사유 기록).
4. 산출물 크기/페이지 수/CBZ 재열기 여부 확인.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
이 작업은 소스 변경이 없는 품질/성능 측정이므로, 기존 테스트 통과 여부와 실제 모델 E2E 증거를 확인·기록하는 데 목적이 있다. 소스 코드·테스트는 수정하지 않는다.

## Output
- `docs/reviews/quality-bench.md` (한국어):
  - **대조 스냅샷**: HEAD 해시, 대상 파일 mtime, 작성 시각(KST)
  - 실행 명령 전문과 환경(모델/캐시 상태)
  - 10페이지 OCR 표: 영역/정답/OCR/문자 정확도/CER/유형(짧은·긴 줄), 중복 검출률
  - 10페이지 번역 표: 원문/번역/적합성/유창성/자동 검증 위반
  - 시각 품질 체크리스트(페이지별)
  - 36페이지 속도 표: 페이지별 단계 시간, P50/P95/평균/최대, 캐시 히트, 실패/재시도, 피크 메모리
  - 요약(강점/약점/재현 가능한 수치), 한계(표본 수, 평가자 주관, 캐시 상태)
  - 미해결/가정/블로커 및 후속 개선 우선순위
- 원시 데이터는 `docs/qa/quality-bench-data.md` 또는 `data/outputs/...` 경로로 남긴다.
- 완료 보고(`orca orchestration send --type status`)에 측정 명령, 핵심 수치(OCR 정확도/CER, 번역 평균 점수, P50/P95), 산출물 경로, 스냅샷을 포함해 턴을 종료한다.
