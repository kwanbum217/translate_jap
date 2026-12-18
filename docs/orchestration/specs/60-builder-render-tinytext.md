# Worker: Builder-Render-TinyText — 소형 말풍선 가독성 개선 + 숫자 전용 영역 굵기 보존 (TDD 필수)

## Change tier
- **일상** (`crates/render/**`): 렌더링 품질 개선. TDD 증거 + 코디네이터 검증 + 후속 E2E 확인. 커밋은 코디네이터.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review5.md` 5.4·7.4·7.5장)에서 남은 렌더 품질 결함 2건을 개선하라.
1. **p26 소형 말풍선 글자가 여전히 작음(부분)**: bbox가 매우 작은 영역(면적 ~2,700~4,000px, 1~2자)이 `readable_min_font_size=13`에서도 판독이 어렵다. 페이지 1967×2880 대비 13px는 너무 작다. **작은 영역 한정으로 허용 확장 범위를 넓혀 가독성 폰트 하한을 상향**(예: 페이지 높이 비례 목표 ~18~20px 또는 영역 대비)하되, 이웃 영역/페이지 경계/말풍선 넘침을 해치지 않도록 확장 상한과 안전 규칙을 명확히 하라. 기존 p3/p20(넘침 0px, 가장자리 여백 유지) 회귀 금지.
2. **p33 숫자 '33' 굵은 서체 시각 회귀(부분)**: 원본의 굵은 서체가 기본 얇은 서체로 재조판됐다. **숫자/기호만으로 이루어진 짧은 영역**(예: `33`)은 bold weight(변수 폰트 weight 축 또는 합성 bold 오버드로우)로 렌더해 원본 느낌을 보존하라. 한글 문장 일반 영역은 기존 weight 유지. `RenderRegion` 공개 API/서버 계약 변경 최소화(내부 판정 또는 RenderOptions 기본 동작).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review5.md` 5.4·7.4·7.5, `docs/qa/optimization-e2e-data5.md`
- `docs/qa/opt-e2e5-p26-compare.png`, `opt-e2e5-p33-compare.png`, `docs/qa/opt-e2e3-p26-compare.png` (육안 참고)
- `crates/render/src/{layout.rs,render.rs,types.rs,lib.rs}`, `crates/render/tests/render_tests.rs`, `crates/render/examples/render_fit_probe.rs`

## Required changes
1. **Red 테스트 먼저** (순수 레이아웃 테스트 + 가능하면 실제 폰트 렌더 테스트는 기존 테스트/예제 패턴 유지; `assets/fonts` 의존 테스트는 `#[ignore]`/example):
   - **소형 영역 가독성**: 아주 작은 bbox(예: 60×50, 80×60, 90×70)에 1~2자 한국어(`앗`, `하`, `꺄`)가 들어갈 때 선택 폰트 크기가 이전 `readable_min`(13)보다 **명확히 커지고**(예: ≥16~18) 페이지/이웃 규칙을 지키며 배치 영역이 합리적 범위 내 확장되는지 테스트. 일반 크기 영역의 폰트 선택/패딩/축소 로직 회귀 없음(기존 layout 테스트 유지).
   - **이웃/페이지 경계**: 확장이 이웃 bbox와 겹치지 않고 페이지 밖으로 나가지 않음; 확장 후에도 `bbox 밖 허용 halo` 한계를 넘지 않음(기존 p3/p20 계약 수치 참고, 예: 허용 최대 초과 ≤~9px 또는 명시된 상한).
   - **숫자/기호 전용 굵기 판정**: `"33"`/`"12"`/`"!?"` 같은 짧은 숫자·기호 전용은 bold 처리, `"앗"`/`"안녕"` 같은 한글 문장은 normal 유지, 빈 문자열/기존 스타일 override와 충돌 없음. 실제 렌더 테스트(가능하면)로 bold 판정 시 잉크 픽셀/폭이 일반보다 큼을 확인하거나 예제 PNG로 증빙.
   - 기존 테스트 29개 유지+신규. 구현 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `layout.rs`/`render.rs`: 소형 영역용 확장 상한/가독성 목표 크기 로직(설정 필드가 필요하면 `RenderOptions`에 `#[serde(default)]`/`Default` 추가; 서버는 Default 사용이므로 기본값으로 동작). 기존 일반 영역 로직 보존.
   - 굵기: cosmic-text `Attrs::new().weight(...)` 또는 기존 bold 오버드로우 메커니즘 활용(기존 `bold` 테스트/구현 확인); 숫자/기호 전용 짧은 텍스트 판정 함수 + 단위 테스트.
   - `crates/render/**` 외 수정 금지. `unsafe`/비테스트 unwrap/expect 금지, git 금지.
3. **시각 증빙(권장)**: 실제 폰트로 소형 영역(60×50), 숫자 `33` bold/normal 비교 PNG를 `/tmp/render_tiny_*.png` 또는 `data/debug/`에 저장·경로 보고. 기존 `examples/render_fit_probe` 회귀 실행.
4. **검증**: `cargo test -p translate-jap-render` 전체 통과(실패 0), 가능하면 `cargo test -p translate-jap-server` 회귀. 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 선택한 폰트 크기/확장 상한/굵기 규칙 수치, 시각 경로, 미해결/한계. `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거** 를 포함한다.

## Constraints
- 소유 범위: `crates/render/**` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 금지, `unsafe` 금지, 비테스트 unwrap/expect 금지, Ollama/네트워크 호출 금지.
- 공유 `target/` cargo 락 대기·빌드 지연 정상. 다른 워커가 `crates/llm`, `crates/server` 수정 중이므로 자신의 crate만 빌드/테스트.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
