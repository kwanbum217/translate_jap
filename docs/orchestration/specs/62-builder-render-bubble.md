# Worker: Builder-Render-Bubble — 말풍선 인식 레이아웃·페이지 비례 최소 글자 (TDD 필수, 속도 홀드)

## Change tier
- **일상** (`crates/render/**`). TDD 증거 + 코디네이터 검증 + E2E 확인. 커밋은 코디네이터.

## Mission
속도(웜 CLI 4.8s ≈292×, 콜드 212.9s)를 홀드한 채 렌더 품질을 높인다. review6 잔여:
- **p26 소형 말풍선 글자가 너무 작음**: 절대 하한 18px은 1967×2880 페이지에서 판독이 어렵다. **페이지 높이 비례 최소 글자 크기**(예: `max(20, page_h * 0.008)` ≈ 23px 수준)를 우선 시도한다.
- **말풍선 경계 인식**: `render_page`에 전달되는 `clean_bg` 이미지에서 bbox 주변 **밝은(말풍선 내부) 영역**을 스캔해 확장 가능 공간을 판단(어두운 선/아트 경계·이웃 bbox·페이지 경계는 침범 금지). 공간이 있으면 소형 영역의 배치/폰트를 키우고, 없으면 기존 안전 축소.
- 기존 p3(넘침 0px)·p20(가장자리 여백·halo ≤~9px)·p1(0px) 계약을 악화시키지 않는다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md` 5.4·7·8장, `docs/qa/optimization-e2e-data6.md`
- `docs/qa/opt-e2e6-p26-compare.png`, `opt-e2e6-p03-compare.png`, `opt-e2e6-p20-compare.png`
- `crates/render/src/{layout.rs,render.rs,types.rs,lib.rs}`, `crates/render/tests/render_tests.rs`, `crates/render/examples/render_fit_probe.rs`

## Required changes
1. **Red 테스트 먼저** (순수 이미지/레이아웃 테스트; 실제 폰트 의존은 기존 패턴/예제):
   - 페이지 비례 최소 글자 하한 계산 테스트(작은 페이지/큰 페이지, 상한·하한 보정). 작은 말풍선 bbox + 밝은 주변 영역이면 하한(≈20~24px)에 도달, 주변 어두운/이웃 bbox로 막혀 있으면 확장하지 않음.
   - `clean_bg` 기반 확장 가용성 판정(합성 흰 영역 + 검은 경계선 이미지): bbox 주변 흰 영역까지만 확장, 검은 경계/페이지 밖/이웃 침범 금지. p3/p20 회귀 방지(기존 layout 테스트 유지 + 확장 후 halo 상한 테스트).
   - 소형/일반/큰 영역, 빈 텍스트, 숫자 bold auto(기존) 회귀 유지.
2. **구현(Green)**: `layout.rs`에 페이지 비례 하한/가용 영역 계산 헬퍼 추가(순수 함수), `render.rs`에서 `clean_bg` 픽셀 기반 가용 영역을 계산해 layout에 전달. `RenderOptions` 기본값/필드 추가는 `Default` 호환 유지(서버는 Default 사용). 공개 API 시그니처 유지. `crates/render/**` 외 수정 금지.
3. **시각 증빙**: 실제 폰트로 작은 말풍선(60×50·80×70) + 흰 여백/검은 테두리 합성 이미지를 before/after PNG(`/tmp/render_bubble_*.png` 또는 `data/debug/`)로 저장·보고. `cargo run -p translate-jap-render --example render_fit_probe` 회귀 실행.
4. **검증**: `cargo test -p translate-jap-render` 전체 통과, 가능하면 `cargo test -p translate-jap-server` 회귀. 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 선택한 하한/확장 상한 수치, 시각 경로, 속도 영향 추정(CPU 렌더만; LLM 호출 0). `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 시 `cargo test` 실제 실행/실패 출력 캡처.
3. 정상 경로 + 경계/실패/빈 입력/순서 보존 테스트 포함.
4. 단위 테스트는 모델·네트워크·실제 `data/`에 의존하지 않는다(폰트 의존은 예제/#[ignore]).
5. `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, 무의미 테스트 금지, **git 명령 금지**(코디네이터 커밋).
6. 완료 보고에 테스트 매트릭스 + Red→Green 증거 + 최종 통과 수를 포함한다.

## Constraints
- 소유 범위: `crates/render/**`만. 다른 크레이트/문서/루트 Cargo 금지. 다른 워커가 `crates/llm`, `crates/ml`, `crates/server`를 병렬 수정 중.
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
