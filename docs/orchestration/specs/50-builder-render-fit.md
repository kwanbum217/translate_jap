# Worker: Builder-Render-Fit — 말풍선 넘침·작은 글자 가독성·페이지 경계 잘림 개선 (TDD 필수)

## Change tier
- **일상**: `crates/render/**` 렌더링 품질 개선. TDD 증거 + 코디네이터 검증 + 후속 E2E 확인. 커밋은 코디네이터.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review2.md` 6.2·6.4·8장)에서 남은 렌더 품질 결함을 개선한다.
- **p3**: 일부 한국어 텍스트가 말풍선 경계를 넘어 그려짐(넘침) — 현재 자동 축소가 있으나 `min_font_size=10`에서도 넘치면 그대로 작게 그려/clip되어 레이아웃이 부자연스러움.
- **p26**: 작은 감탄/효과음 영역의 글자가 너무 작아 판독 어려움.
- **p20**: 페이지 가장자리 영역의 텍스트가 일부 잘림.
현재 `render_page`는 `padding=4`, `min_font_size=10`, `default_font_size=40`, `fit_font_size`/`shrink_to_fit`, glyph clip(bbox) 로직을 갖는다. 이를 보강해 **가독성 있는 최소 크기 + 영역 내 안전 배치 + 페이지 경계 보장**을 달성하라. 공개 API(`render_page`, `RenderOptions`, `RenderRegion` 필드/기본값 의미)는 기존 호출자(server pipeline이 default 옵션 사용)와 호환되게 유지(필드 추가는 가능하되 Default로 동작).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review2.md` 6.2/6.4/8장, `docs/qa/optimization-e2e-data2.md`
- `crates/render/src/{render.rs,types.rs,lib.rs,error.rs}`, `crates/server/src/pipeline.rs`의 `render_and_save`(RenderOptions 구성)
- `docs/qa/opt-e2e2-p03-full.png`, `docs/qa/opt-e2e2-p03-top.png`, `docs/qa/opt-e2e2-p20-full.png`, `docs/qa/opt-e2e2-p26-full.png` (육안 참고; 이미지 읽기 가능)

## Required changes
1. **Red 테스트 먼저** (`crates/render/**`; 가능하면 실제 폰트 파일 의존 없는 순수 레이아웃 테스트 + 최소 1개 실제 폰트/이미지 렌더 테스트는 기존 테스트 패턴에 맞춰 `#[ignore]` 또는 예제로 분리; 테스트가 `assets/fonts`에 의존해야 하면 `#[ignore]`로 두고 예제로 검증):
   - **안전 배치/경계 보장**: bbox가 페이지 경계에 붙거나 일부 벗어난 경우(예: x1=0, x2=20, y2=height) 레이아웃/클립 박스가 페이지 안으로 클램프되고, 렌더 결과 어떤 픽셀도 페이지 밖으로 나가지 않으며 글자가 비정상 잘리지 않도록(예: 경계 쪽 여유/정렬 보정) 순수 레이아웃 헬퍼로 검증.
   - **가독성 하한 + 제한적 확장**: 영역 bbox가 작아 min 가독성 크기(예: 12~14px)에서도 들어가지 않으면, 페이지 안에서 허용된 범위(예: bbox를 좌우/상하 최대 일정 비율·px 확장, 인접 영역/페이지 밖 침범 금지 규칙은 합리적으로 정의)까지 확장해 글자를 배치하고 최소 폰트 하한을 보장하는지 테스트. 너무 큰 텍스트는 기존처럼 bbox 안에서 축소. (p26 작은 글자 개선 기대)
   - **넘침 방지/패딩**: 일반 영역에서 `padding`(기본값 조정 가능; 예: 4→6 또는 영역 크기 비례 최소 4~6px) 안에 글자가 들어가도록 `fit_font_size`/measure가 일관되게 동작하고, 측정 높이/폭과 실제 draw 높이/폭이 일치(문단 줄바꿈·마지막 줄·x_offset 포함)하도록 `measure_text` 보정 테스트. `text_fits`를 통과했는데도 그려진 픽셀이 bbox 경계를 넘는 케이스가 없음을 실제 렌더 테스트로 확인(가능하면).
   - **회귀**: 빈 텍스트 스킵, 명시 font_size 존중(범위 clamp), bold 오버드로우, thumbnail/webp 인코딩, 기존 렌더 테스트 전부 유지.
   - 구현을 그대로 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `crates/render/src/render.rs`: 레이아웃 헬퍼(클램프/확장 bbox 계산, 가독성 하한 폰트 선택, measure/draw 일관성) 정리. 글리프 클립은 페이지 + 허용 배치 영역 안으로 보장. 페이지 가장자리 영역은 가능한 한 페이지 안으로 재배치/축소해 잘림 방지.
   - `types.rs`: 기본값 합리적 조정(예: `min_font_size` 가독성 하한 상향, `padding` 상향 등) — server pipeline은 `RenderOptions::default()`를 쓰므로 기본값 변경이 바로 반영된다. 기존 테스트/예제가 깨지지 않게 확인. 새 옵션 필드가 필요하면 `Default` 구현 포함(서버 코드 수정은 금지 범위).
   - `crates/render/**` 외 수정 금지(서버/pipeline/core 수정 금지).
3. **시각 검증**: 실제 폰트(`assets/fonts/NotoSansKR-Variable.ttf`)로 합성/샘플(긴 문장 좁은 박스, 아주 작은 박스, 페이지 가장자리 박스)을 렌더해 before/after PNG를 `/tmp/render_fit_*.png` 또는 `data/debug/`에 저장하고 경로/관찰 결과 보고(코디네이터가 확인). 가능하면 기존 `crates/render/examples/render_sample.rs`도 실행해 회귀 없음 확인.
4. **검증**: `cargo test -p translate-jap-render` 전체 통과(실패 0; 기존 테스트 수 유지+신규), 가능하면 `cargo test -p translate-jap-server` 회귀 확인. 완료 보고에 테스트 매트릭스, 실행 명령, Red 실패 이름/메시지, 최종 통과/실패/무시 수, 변경 파일, 시각 비교 결과·경로, 미해결/한계를 포함해 `orca orchestration send --type worker_done`으로 제출.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/render/**` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, 네트워크/Ollama 호출 금지.
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다. 다른 워커가 `crates/llm`, `crates/ml`, `crates/server`를 병렬 수정 중이므로 자신의 crate만 빌드/테스트하라.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
