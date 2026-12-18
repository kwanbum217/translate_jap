# translate_jap 문서 인덱스

일본어 만화(이미지/ZIP/CBZ)를 로컬 ONNX 모델 + 로컬 Ollama LLM으로 페이지별 한국어 번역 문서/이미지로 출력하는 프로젝트의 문서 모음입니다.
모든 문서는 **기능/용도별 폴더**로 관리합니다. 새 문서를 추가할 때는 아래 표의 폴더 중 알맞은 곳에 넣고 이 인덱스에 등록하세요.

| 폴더 | 용도 | 주요 문서 |
|---|---|---|
| [`planning/`](planning/) | 기획·로드맵·실측 자료 | [`PLAN.md`](planning/PLAN.md) — 원본 구현 계획(조사·실측 기반) |
| [`architecture/`](architecture/) | 아키텍처 결정, 크레이트 계약, 데이터 모델 | [`CONTRACT.md`](architecture/CONTRACT.md) — 크레이트별 공개 API/소유권/규칙 |
| [`design/`](design/) | UI 디자인 시스템·비주얼 가이드 | [`DESIGN_SYSTEM.md`](design/DESIGN_SYSTEM.md) — Apple Inspired 디자인 룰(토큰/컴포넌트/체크리스트) |
| [`reference/`](reference/) | 외부 모델·API 레퍼런스 | [`MODELS.md`](reference/MODELS.md) — ONNX 모델 URL/입출력/전처리 |
| [`guides/TDD.md`](guides/TDD.md) | **TDD(테스트 우선) 개발 규칙** — Red→Green→Refactor, 테스트 계층, 완료 기준, 리뷰어 체크리스트, 코디네이터 운영 규칙(8장) |
| [`orchestration/TDD_DISPATCH.md`](orchestration/TDD_DISPATCH.md) | **코디네이터 TDD 작업 지시·검수 프로토콜** — 빌더/리뷰어용 표준 TDD 블록, `orca orchestration send` 예시, `worker_done` 검수 체크리스트 |
| [`orchestration/METRICS.md`](orchestration/METRICS.md) | **Orca 운영 지표** — 단계별 대기 시간(t0~t5)과 품질 지표(first-pass/rework/escaped defect) 쌍 기록, 기준선·병목 판정, `scripts/orca_metrics.py` 사용법 |
| [`orchestration/APPROVAL_TIERS.md`](orchestration/APPROVAL_TIERS.md) | **변경 등급별 승인 수준** — 탐색/일상/핵심 분류, 등급별 필수 산출물·사람 승인 규칙 |
| [`orchestration/REVIEW_SHADOW.md`](orchestration/REVIEW_SHADOW.md) | **리뷰 규칙 섀도 모드** — 실제 버그 eval 세트(E1~E7), 승격 기준(precision/recall), 현재 섀도 대상 |
| [`orchestration/shadow-log.md`](orchestration/shadow-log.md) | **섀도 실행 기록** — S1/S2/S3 실제 리포트 소급 평가, TP/FP 집계, 승격/롤백 결정 |
| [`../scripts/hooks/README.md`](../scripts/hooks/README.md) | **공용 정책 훅** — `orca-worker-mode.ts` 저장소 사본/동기화, 훅과 문서의 역할 분리 |
| [`qa/TEST_MATRIX.md`](qa/TEST_MATRIX.md) | 요구사항 → 테스트 추적 매트릭스 (빌더 보고 시 갱신) |
| [`guides/`](guides/) | 설치·빌드·사용·개발 가이드 | `DEVELOPMENT.md`, `USAGE.md` (구현 완료 후 작성) |
| [`orchestration/`](orchestration/) | Orca 오케스트레이션 운영 기록 | [`README.md`](orchestration/README.md) — 워커 로스터/진행 로그, `specs/` 워커 작업 명세, `receipts/` 시작 영수증 |
| [`reviews/`](reviews/) | 코드 리뷰·검증 리포트 | 리뷰어 산출물 (`review-*.md`) |
| [`qa/`](qa/) | E2E/성능/번역 품질 검증 결과 | 벤치마크, 샘플 검수 리포트 |

## 루트 파일

- [`PLAN.md`](../PLAN.md) — `docs/planning/PLAN.md` 로의 안내 포인터
- [`README.md`](../README.md) — 프로젝트 개요/빠른 시작 (구현 완료 후 작성)

## 문서 작성 규칙

1. 문서는 한국어로 작성하고, 파일명은 영문 kebab-case를 사용합니다.
2. 새 문서는 반드시 해당 용도 폴더에 두고 이 인덱스에 링크를 추가합니다.
3. 결정 사항 변경은 `architecture/CONTRACT.md`에 반영하고, 오케스트레이션 진행 상황은 `orchestration/README.md`에 기록합니다.
4. 리뷰 산출물은 `reviews/`, 실행 증빙(로그·스크린샷·벤치 결과)은 `qa/`에 둡니다.

> 에이전트 공통 지침은 저장소 루트 [`AGENTS.md`](../AGENTS.md) 를 먼저 읽으세요 (문서 인덱스·규칙 요약·명령·TDD·디자인·Orca 규칙).
