`cargo test --workspace`에서 서버 쪽 추가 컴파일 오류가 확인됐습니다. 현재 작업 중인 파일을 기준으로 모두 정리해 주세요.

1. `crates/server/src/ingest.rs`: `ingest_upload_single_zip_bytes_expands` 테스트가 532행과 588행에 중복 정의(E0428), 592행의 `config.db.path()`는 `config.db_path()`여야 함.
2. `crates/server/src/pipeline.rs`: `retranslate_invalid_region_id_preserves_page_status`의 format 인자 수 불일치, `#[test]` 내 `.await`, 존재하지 않는 `create_page`/`insert_region`, `translate_jap_server::Error` 참조. 앞서 보낸 지시대로 `#[tokio::test]`, `insert_page_parts`/`upsert_regions`, `crate::Error`로 수정.
3. `crates/server/src/main.rs`: `state`를 `api::router(state)`로 move한 뒤 shutdown에서 `state.jobs`를 다시 사용(E0382). router 생성 전에 `let jobs_for_shutdown = state.jobs.clone()` 등으로 clone해 shutdown에서 사용.
4. `crates/server/src/api.rs`: 앞서 보고한 `multipart_body_limit_configured`의 잘못된 `crate::router`/`AppState::default()` 및 unused import 정리.

이 항목들을 수정한 뒤 `cargo test -p translate-jap-server`와 `cargo test --workspace`를 실제로 실행해 컴파일·테스트 결과를 보고해 주세요. 서버 소유 범위 밖 파일은 수정하지 마세요.
