최신 `cargo check -p translate-jap-server --all-targets`에서 아래 오류가 남아 있습니다. 서버 소유 범위에서 수정해 주세요.

- `crates/server/src/api.rs:796`: `multipart_body_limit_configured`의 `crate::router(...)`와 `translate_jap_server::AppState::default()`는 존재하지 않습니다. 이 의미 없는 테스트를 삭제하고, 실제 `api::router` + 임시 `AppState`로 2MiB 초과 multipart를 검증하는 통합 테스트로 대체하거나, 기존 `crates/server/tests/api_integration.rs`에 검증을 추가하세요. `use std::io::Write`도 unused이므로 제거하세요.
- `crates/server/src/pipeline.rs:1391-1410`: crate 내부에서 `translate_jap_server::Store`, `translate_jap_server::ingest`, `translate_jap_server::Error`를 참조하고 있습니다. 각각 `Store`, `crate::ingest`, `crate::Error`로 바꾸세요. 현재 `#[tokio::test]`와 PNG 생성은 유지해도 됩니다.

수정 후 `cargo test -p translate-jap-server`와 `cargo test --workspace`를 실행해 실제 결과를 보고해 주세요.
