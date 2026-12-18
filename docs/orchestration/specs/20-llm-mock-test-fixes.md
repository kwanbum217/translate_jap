최신 `cargo test -p translate-jap-llm`에서 새 mock 테스트 2개가 실패합니다.

1. `translate_page_retry_success_uses_corrective_message_and_temperature_0_1`: `out.attempts`가 기대 2가 아니라 1입니다. mock의 `/api/chat` 응답 순서가 실제로 1차 invalid → 2차 valid가 되는지 확인해 주세요. 현재 `respond()`는 `chat_queue.pop()`을 사용하므로 Vec의 마지막 응답부터 반환합니다. 의도한 순서대로 `VecDeque::pop_front()` 또는 index 기반 큐로 수정하고, 응답 순서를 테스트로 고정해 주세요.
2. `translate_page_single_attempt_success`: f32 직렬화 값이 `0.20000000298023224`라서 `as_f64() == 0.2` 비교가 실패합니다. JSON 수치를 f32로 변환한 뒤 `to_bits()`가 `0.2f32.to_bits()`와 같은지 또는 오차 허용으로 검증해 주세요. 재시도 0.1도 같은 방식으로 맞춰 주세요.
3. `RawRequest.method` dead_code 경고가 남아 있으니 method도 실제 assertion에 사용하거나 제거해 주세요.

수정 후 `cargo test -p translate-jap-llm` 전체를 다시 실행하고, 실제 Red→Green 결과를 보고해 주세요.
