# Worker: Builder-UI 후속 — 접근성·터치 타깃·API 계약 테스트

## Mission
`docs/reviews/ui-review.md`의 남은 P3 항목과 테스트 갭을 TDD로 보강한다. 기존 UI 기능/디자인을 유지하고 Apple Inspired 디자인 시스템(`docs/design/DESIGN_SYSTEM.md`)을 지킨다.

## Change tier
- **일상**: 계약 내부 UI 폴리시·접근성·API 계약 테스트 보강. TDD 증거 + 코디네이터 검증(`cargo test`/`trunk build`) + 리뷰어 판정으로 처리(사람 승인 불필요).

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 6.5, 7, 8
- `docs/guides/TDD.md`
- `docs/design/DESIGN_SYSTEM.md` sections 1–8 (특히 Do/Don't, 44px 터치 타깃)
- `docs/reviews/ui-review.md`
- `crates/ui/src/app.rs`, `types.rs`, `api.rs`, `style.css`

## Required changes
1. **영역 오버레이 최소 터치 타깃(P3)**: 시각적 bbox 위치/크기(원본 픽셀→% 매핑)는 유지하면서, 작은 영역 버튼의 실제 클릭/터치 히트 영역이 최소 44×44px가 되도록 구현한다(예: 투명 확장 히트 영역/pseudo-element, 필요 시 z-index/선택 순서 고려). 인접 영역이 겹쳐도 선택 가능하고 키보드 포커스 표시가 유지되어야 한다. 디자인 금지 규칙(그림자/그라디언트/제2 액센트/weight 500)을 위반하지 않는다.
2. **진행 바 접근성**: 서재 카드와 진행 패널의 진행 바에 `role="progressbar"`, `aria-valuemin="0"`, `aria-valuemax="100"`, 동적 `aria-valuenow`, 적절한 `aria-label`을 추가한다. Leptos 0.8 CSR에서 동적 속성이 실제 갱신되는지 확인한다.
3. **API 래퍼 계약 테스트**: `docs/reviews/ui-review.md` TDD 갭에 따라 API endpoint의 HTTP 메서드/경로/요청 형태를 고정하는 호스트 단위 테스트를 추가한다. gloo-net 의존 때문에 어렵다면, 경로/요청 빌더를 순수 함수로 최소 추출해 테스트 가능하게 하되 공개 동작과 에러 메시지는 유지한다. 기존 `api::tests`와 `types::tests`의 PATCH tri-state 테스트는 유지한다.
4. 새 동작은 테스트를 먼저 작성해 Red를 확인한 뒤 구현하고, 최종적으로 호스트 테스트와 릴리스 빌드를 확인한다.

## TDD and verification
- `source "$HOME/.cargo/env" && cd crates/ui && cargo test` (호스트 단위 테스트; wasm 전용 코드는 cfg로 분리되어 있어야 함)
- `source "$HOME/.cargo/env" && cd crates/ui && trunk build --release` (성공 시 `target/site` 산출물 확인)
- 가능한 정적 디자인 점검: 그라디언트 없음, weight 500 없음, box-shadow는 만화 이미지 클래스에만, `#0066cc`/`#2997ff` 외 액센트 없음.
- `worker_done` 보고에 테스트 매트릭스, Red→Green 증거(실제 실패/통과 출력), 실행 명령/결과, 남은 이슈를 포함한다.

## Constraints
- `crates/ui/**`만 수정한다. 다른 크레이트, 루트 Cargo.toml, `docs/**` 수정 금지(코디네이터가 문서/커밋 담당).
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- `data/`나 실제 서버/브라우저에 의존하는 테스트 금지(호스트 단위 테스트는 임시/순수 로직).

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 컴파일 실패 테스트 이름/오류)을 캡처한다.
3. 이미 구현한 모듈도 요구사항/경계/에러 경로(빈 값, 잘못된 숫자, 0/100% 경계, 생략/null/숫자 구분) 테스트 커버리지를 점검해 보강한다.
4. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. "TDD로 했다"는 서술만으로는 인정되지 않는다.
5. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. 공개 동작/계약을 검증한다.
6. 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
