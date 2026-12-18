# Worker: Builder-Inpaint-Quality — coarse 결과 품질 판정 + 선택적 고해상도 보정 (TDD 필수, 속도 홀드)

## Change tier
- **핵심** (`crates/ml/**`, ML 추론 경로). TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
속도를 홀드하면서 인페인트 품질(흰 패치/블러/smear)을 개선한다. 현재 `Lama::inpaint`는 기본 coarse(전면 512 1회 추론, ~1.1s)를 쓰지만, 어두운 아트/복잡한 배경의 마스크 영역이 흰색/뭉개짐으로 채워지는 사례가 있다(p20 흰 패치). **coarse 결과가 주변(마스크 경계 원본 픽셀) 색/분산과 크게 어긋나는 영역**은 해당 영역만 기존 windowed(512 클러스터) 경로로 고해상도 보정하고, 그렇지 않은 페이지/영역은 coarse만 사용해 속도를 유지하라. 새 외부 의존/모델 추가 금지.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md` 5.4·7·8장(p20 흰 패치), `docs/qa/optimization-e2e-data6.md`
- `docs/architecture/CONTRACT.md` 4장(LaMa coarse/windowed, `TRANSLATE_JAP_LAMA_MODE`/`LAMA_EP`), `docs/reference/MODELS.md` 4장
- `crates/ml/src/lama.rs` (coarse_layout/windowed/cluster/plan_inpaint_windows), `crates/ml/examples/lama_bench.rs`, `crates/ml/src/{lib.rs,execution.rs}`
- 데이터: `data/models/lama/lama-manga.onnx`, 샘플 페이지 `~/Downloads/山姫の実 好美 第3話/*.webp`, 기존 마스크 `data/cache/masks/*.png` (p20 = 20.webp/irrelevant cached masks)

## Required changes
1. **Red 테스트 먼저** (합성 이미지/마스크, 모델 비의존; 추론 호출은 주입/모의 가능하게):
   - **품질 판정 순수 헬퍼**(예: `coarse_needs_refinement(original, coarse, mask)` 또는 클러스터별): 마스크 경계 링(원본) 평균/분산 대비 coarse 채움 영역의 색/분산이 크게 어긋나면 true(흰 패치 사례), 충분히 유사하면 false(흰 말풍선 내부). 클러스터별로 판정·해당 클러스터만 windowed 보정 대상. 빈 마스크/모두 유사/경계 없음 등 경계 케이스.
   - **속도 홀드 로직 테스트**: 판정 false 페이지는 coarse 1회만; true 클러스터가 있으면 해당 클러스터만 windowed 창 추가, 전체 페이지 재타일링 금지. 마스크 밖 픽셀 완전 보존, 출력 크기/에러 계약 유지.
   - 기존 테스트(coarse 1창, windowed 창 계획, `TRANSLATE_JAP_LAMA_MODE`, EP, 비마스크 보존) 유지+신규.
2. **구현(Green)**:
   - `lama.rs`: coarse 결과 업샘플 후 클러스터(마스크 컴포넌트/병합 bbox)별로 판정 헬퍼 실행. 품질 의심 클러스터만 기존 windowed 타일 경로로 512 고해상도 결과를 계산해 **해당 마스크 영역만** 합성. 의심 없으면 기존 coarse 경로 비용 그대로. 과도한 보정(임계값 너무 민감)으로 속도·품질 악화 금지; 임계값/근거를 주석·보고에 명시. `TRANSLATE_JAP_LAMA_MODE=windowed` 명시 시 기존 전체 windowed 동작 유지.
   - 새 공개 API 추가 최소화(내부 헬퍼 + 테스트). `unsafe`/비테스트 unwrap/expect 금지, git 금지. `crates/ml/**` 외 수정 금지.
3. **실제 모델 검증(필수)**: `examples/lama_bench.rs` 확장 또는 별도 예제로 p20(20.webp)과 흰 패치 의심 영역을 실제 LaMa로 before/after PNG(`data/debug/` 또는 `/tmp`), 마스크 내부 흰 패치 비율/경계 색차 지표, 처리 시간을 측정·보고하라. 그 외 페이지 2장 이상에서 coarse 대비 속도 영향(평균 ms)도 기록(목표: 비의심 페이지 영향 0, 콜드 증가 +5% 이내). 출력 이미지 경로 보고.
4. **검증**: `cargo test -p translate-jap-ml` 전체 통과(기존 102 + 신규), 가능하면 `cargo test -p translate-jap-server` 회귀. 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 판정 임계/선택 비율, 실제 모델 품질·시간 표, 변경 파일, 미해결/한계. `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/ml/**`만. 다른 크레이트/문서/루트 Cargo 금지. git 금지. 공유 target 락 대기 정상. Ollama 호출 금지(LaMa ONNX만 예제 실행).
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
