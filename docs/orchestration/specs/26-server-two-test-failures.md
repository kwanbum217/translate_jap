`cargo test -p translate-jap-server`는 이제 컴파일되지만 테스트 2개가 실패합니다.

1. `jobs::tests::cancel_all_cancels_live_jobs`: `cancel_all()`은 현재 live `CancellationToken`만 cancel하고 DB job status를 즉시 `Cancelled`로 바꾸지 않습니다. 테스트가 DB status를 즉시 기대한다면 `cancel_all()`이 등록된 live job들을 `JobStatus::Cancelled`, `finished_at`, `current_page=None`으로 업데이트하고 `JobCancelled` 이벤트를 보내도록 구현을 보강하거나, 실제 비동기 job을 시작해 취소 후 상태 전이를 검증하도록 테스트를 바꾸세요. 기존 `cancel()`/`cancel_all()`의 의미와 중복 업데이트를 확인해 주세요.
2. `pipeline::tests::retranslate_invalid_region_id_preserves_page_status`: `ingest_path`로 만든 페이지는 기본 `Pending`이므로 `Translated` 기대가 틀립니다. 테스트 시작 시 `store.update_page_status(&page_id, PageStatus::Translated, None)`로 명시적으로 상태를 설정한 뒤, 잘못된 region_id 호출 후에도 `Translated`가 유지되는지 검증하세요. `std::fs::create_dir_all(...)`의 unused Result와 `api.rs`의 unused `std::io::Write`도 정리하세요.

수정 후 `cargo test -p translate-jap-server`와 `cargo test --workspace`를 실행해 주세요.
