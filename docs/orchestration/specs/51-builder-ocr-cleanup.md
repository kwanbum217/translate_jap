# Worker: Builder-OCR-Cleanup — OCR 반복 잡음 정규화·기호 전용 영역 제거 + p3 밴드 bbox x 타이트화 (TDD 필수)

## Change tier
- **일상**: `crates/server/src/pipeline.rs`(OCR 텍스트 정규화/필터), `crates/ml/src/postprocess.rs`(tall split bbox x 타이트화). TDD 증거 + 코디네이터 검증 + 후속 E2E 확인. 커밋은 코디네이터.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review2.md` 6.2·8장)에서 남은 두 품질 결함을 고친다.
1. **OCR 반복 잡음/기호 전용 영역**: p3 r7은 `ー`가 199자 반복된 문자열(나머지 텍스트가 묻힘), p3 r13은 `'・・・・・・・・'` 기호만 있는 OCR 결과가 번역·렌더된다. 이런 잡음은 프롬프트 토큰 낭비·번역 품질/검증 실패 위험을 키운다. `data/outputs/opt-bench3-20261218-184752/out/translation.json`에서 실제 jp 패턴(반복 `ー`, 긴 동일문자 반복, 기호 전용)을 분석해 **보수적 정규화/필터**를 적용하라. 의도된 말줄임(`......`, `…`), 단일 가나(`っ`, `はっ`), 숫자/라틴(`33`, `A1`) 등은 보존해야 한다.
2. **p3 밴드 bbox x 타이트화**: 현재 `split_tall_regions`는 분할된 각 밴드에 원래 tall 박스의 전체 x 범위를 유지해, 밴드별 실제 텍스트보다 넓은 bbox가 생겨 렌더 시 말풍선 경계 넘침을 유발할 수 있다. 각 밴드의 mask가 점유한 x 열 범위(min~max nonzero x)로 bbox x를 타이트하게 맞춰라(최소 1~2px 안전 여백은 선택 가능; 페이지 클램프 유지).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review2.md` 6.2·8장, `docs/qa/optimization-e2e-data2.md`
- `docs/architecture/CONTRACT.md` ML 후처리/검출·OCR·파이프라인 장
- `data/outputs/opt-bench3-20261218-184752/out/translation.json` (실제 p3 r7/r13 및 전체 jp 반복 패턴 통계), `run.log`
- `crates/server/src/pipeline.rs` (OCR 결과 upsert/번역 대상/마스크 스코프 흐름 — 최근 추가된 `split_tall_regions`/`filter_regions_by_mask`/`scope_mask_to_regions` 변경 보존), `crates/ml/src/postprocess.rs` (`split_tall_regions` 및 테스트)

## Required changes
1. **Red 테스트 먼저** (외부 상태 비의존 단위 테스트):
   - `crates/server/src/pipeline.rs`: `normalize_ocr_text`(이름 예시; private 헬퍼) 테스트:
     - `"時には夜になってからも" + "ー"*195` → `ー` 반복이 합리적 길이로 축약되고 나머지 텍스트 보존(구체 규칙은 합리적으로 정의·문서화; 예: `ー` 연속이 임계값(예: 5~6) 초과 시 2~4개로 축약).
     - 일반 의도 문장 `"いったい......"`, `"あ......ああ...っ"`, `"はっ"`, `"ママ♪"`, `"33"`, `"A1"` 는 변형 없이 보존(달라지지 않음을 단언).
     - 매우 긴 동일 문자 반복(예: `ー` 또는 `.` 100자 이상)은 상한 적용(단, 의도된 6개 이하 말줄임은 보존).
     - 공백/제로폭 문자 트림; 빈 문자열 처리.
   - **기호 전용 영역 처리**: `'・・・・・・・・'`, `'...'`, `'……'` 처럼 가나/한자/라틴/숫자가 전혀 없는 jp는 번역/렌더 대상에서 제외(예: region upsert 제외 또는 jp 정리 후 필터)되고, `'っ'`(가나), `'33'`(숫자), `'A1'`(라틴)은 유지됨을 테스트. 파이프라인에서 이 필터로 인한 region/idx/문서/마스크 스코프 동작이 일관되는지 기존 테스트 스타일로 검증(필요 시 관련 기존 테스트 기대값 갱신, 근거 보고).
   - `crates/ml/src/postprocess.rs`: `split_tall_regions` 밴드별 x 타이트화 테스트:
     - 합성 마스크에서 밴드1과 밴드2의 mask x 범위가 다르면 각 조각 bbox x가 각 밴드의 mask min/max x(±정의된 여백)로 타이트해지고, 두 조각 모두 모든 마스크 픽셀을 포함.
     - tall 아님/마스크 없음/최소 조각 드롭/읽기 순서/클램프/class·confidence 보존 기존 테스트 갱신·유지.
   - 구현을 그대로 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `pipeline.rs`: OCR 결과를 저장/번역 전에 정규화(규칙은 함수 doc 주석에 명시; 보존 사례 근거 포함). 기호 전용(가나/한자/라틴/숫자 없음) 영역은 번역 대상/렌더/마스크 스코프에서 제외(원본 페이지의 기호는 그대로 유지). 기존 45/47에서 추가된 zero-mask 필터·split·mask scope·캐시 키 로직 보존.
   - `postprocess.rs`: 각 밴드의 mask x 점유 범위(최소 nonzero column ~ 최대 nonzero column, 0-based inclusive)로 bbox x를 타이트화(페이지 경계 클램프, 최소 폭 보장). 공개 시그니처 유지.
   - `crates/llm`/`crates/render`/`crates/core` 수정 금지(다른 워커가 병렬 수정 중).
3. **검증**:
   - `cargo test -p translate-jap-ml` (기존 99 + 신규/갱신), `cargo test -p translate-jap-server` (기존 84 + 신규/갱신) 전부 통과.
   - 실제 모델/Ollama 실행 불필요. 오프라인 분석: opt-bench3 translation.json에서 정규화 전후 토큰/문자 수 절감(예: p3 r7 199→N자)을 수치로 보고.
   - 완료 보고에 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 변경 파일, 규칙 요약/보존 사례, 미해결/가정을 포함해 `orca orchestration send --type worker_done`으로 제출.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/server/src/pipeline.rs`, `crates/ml/src/postprocess.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, Ollama/네트워크 호출 금지.
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다. 다른 워커가 `crates/llm`, `crates/render`, `crates/server`를 병렬 수정 중일 수 있으니 `pipeline.rs` 외 서버 파일/타 크레이트는 건드리지 말 것(단, pipeline.rs는 이 작업 전용).
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
