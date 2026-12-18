# Worker: Reviewer-ML — ML 크레이트 계약/TDD 정적 리뷰 (읽기 전용)

## Change tier
- **탐색**: 소스 수정 없는 정적 리뷰 리포트 작성. 머지 대상은 리포트뿐이며, 리포트가 현재 워크스페이스와 일치하는지(HEAD/파일 해시) 확인해야 한다.

## Mission
`crates/ml/**`는 아직 독립 리뷰가 없었다. CONTRACT 4장, `docs/reference/MODELS.md`, TDD 기준으로 정적 리뷰하고 실행 가능한 결함/테스트 갭을 `docs/reviews/ml-review.md`에 보고한다. **소스 코드는 수정하지 않는다.**

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 1, 2, 4
- `docs/reference/MODELS.md` sections 1–4, 6
- `docs/guides/TDD.md` sections 3, 4, 6
- `docs/planning/PLAN.md` ML 관련 절
- `docs/qa/TEST_MATRIX.md` ML 절
- `crates/ml/**` (`Cargo.toml`, `src/*.rs`, `examples/probe.rs`)

## Scope and checklist
- `ModelPaths::{from_models_dir, missing}` 파일명/경로/누락 보고.
- `Detector`: 1024×1024 CatmullRom 전처리, `blk` 디코딩(cx,cy,w,h,conf,class), conf/NMS/좌표 스케일, `seg` 임계/리사이즈/마스크, `Mutex<Session>`/Send+Sync, 에러 경로.
- `MangaOcr`: grayscale→rgb, 224 Lanczos3, [-1,1], encoder/decoder 입출력 이름·차원, greedy token 2→EOS 3/max 200, vocab >=5 디코딩, decoder pool(env `TRANSLATE_JAP_OCR_POOL`) 동시성/복원(panic/에러 시 세션 반환), Send+Sync.
- `Lama`: 512 타일/128 overlap(384 stride), 마스크 없는 타일 스킵, reflect padding, 입력 범위/이름, raised-cosine 가중 블렌딩, 마스크 밖 원본 보존, Send+Sync.
- `dilate_mask`, `group_and_order`(병합/노이즈 필터/일본어 만화 읽기 순서), 공개 API/타입, 비테스트 `unwrap/expect/unsafe`, panic 가능 경로, 로그.
- TDD: 요구사항/경계/실패 경로 테스트가 충분한가, TEST_MATRIX ML 절에 매핑할 테스트 이름 목록 제시.
- `examples/probe.rs`가 spec(박스/마스크/크롭/OCR JSON/clean/boxes)을 충족하는지.

## Rules
- 근거 없는 추측 금지. 발견은 심각도(P0/P1/P2/P3), 정확한 `파일:라인`, 관찰 동작, 계약/문서 인용, 최소 수정 제안을 포함한다. 불확실하면 "확인 필요"로 표시.
- 소스 수정 금지; `docs/reviews/ml-review.md`만 생성/편집한다.
- 다른 워커가 빌드/테스트 중이므로 `cargo build/test`는 실행하지 않는다(정적 리뷰; 실행하지 않았음을 리포트에 명시). 필요하면 테스트 이름/구조만 대조한다.
- git 명령 금지. `.env*`/사설 픽스처/`data/` 런타임 파일은 검사하지 않는다.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.

## Output
- `docs/reviews/ml-review.md` (한국어): 요약, 심각도별 발견, 잘 확인된 계약 항목, TEST_MATRIX용 요구사항↔테스트 매핑(존재하는 테스트 이름), TDD/테스트 갭, 검사 경로/제한.
- `worker_done` 보고에 치명/높음 이슈와 리포트 경로를 요약한다.
