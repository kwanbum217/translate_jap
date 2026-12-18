`cargo check -p translate-jap-server --all-targets`에서 아직 두 오류가 남아 있습니다.

1. `crates/server/src/api.rs:796`: `AppState`에는 `Default` 구현이 없으므로 `router(AppState::default())`는 컴파일되지 않습니다. 이 테스트를 삭제하고, `crates/server/tests/api_integration.rs`의 `make_app` 패턴으로 실제 `AppState`를 만들어 multipart 본문 제한을 검증하세요. `use std::io::Write`도 제거하세요.
2. `crates/server/src/pipeline.rs:1392`: `ingest` 모듈이 tests 스코프에 import되어 있지 않습니다. `use crate::ingest;`를 tests 모듈에 추가하거나 `crate::ingest::ingest_path(...)`로 호출하세요.

수정 후 `cargo test -p translate-jap-server`와 `cargo test --workspace`를 실행해 주세요.
