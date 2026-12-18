최신 `cargo test -p translate-jap-server`에서 남은 오류는 2개입니다.

1. `crates/server/src/api.rs:796`: `router(translate_jap_server::AppState::default())`는 여전히 존재하지 않는 외부 crate 경로입니다. 이 `multipart_body_limit_configured` 테스트를 삭제하고, 실제 `api::router` + 임시 `AppState`를 사용하는 multipart 통합 테스트로 대체하세요. `use std::io::Write`도 제거하세요.
2. `crates/server/src/pipeline.rs:1392`: `ingest::ingest_path`를 찾지 못합니다. 파일 상단의 tests 모듈에서 `use crate::ingest;`를 추가하거나 `crate::ingest::ingest_path(...)`로 호출하세요.

수정 후 `cargo test -p translate-jap-server`와 `cargo test --workspace`를 실행해 주세요.
