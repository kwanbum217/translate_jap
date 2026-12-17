//! REST client for the translate-jap server (CONTRACT 6.5).
//!
//! All helpers return `Result<T, String>` where the `String` is a
//! user-facing Korean error message (server `{"error": ...}` bodies are
//! surfaced verbatim when present).

use gloo_net::http::{Request, Response};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::types::*;

/// Extract a displayable message from a non-2xx response body.
fn error_message(status: u16, body: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<ApiErrorBody>(body) {
        return format!("{status}: {}", parsed.error);
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        format!("서버 오류 (HTTP {status})")
    } else {
        format!("서버 오류 (HTTP {status}): {}", trimmed.chars().take(300).collect::<String>())
    }
}

/// Await a gloo-net response and decode it as JSON `T`.
async fn finish<T>(resp: Result<Response, gloo_net::Error>) -> Result<T, String>
where
    T: DeserializeOwned,
{
    let resp = resp.map_err(|e| format!("서버에 연결하지 못했습니다: {e}"))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("응답을 읽지 못했습니다: {e}"))?;
    if !(200..300).contains(&status) {
        return Err(error_message(status, &text));
    }
    if text.trim().is_empty() {
        // Decode an empty body as JSON null (useful for `Value` callers).
        return serde_json::from_str::<T>("null")
            .map_err(|e| format!("빈 응답을 해석하지 못했습니다: {e}"));
    }
    serde_json::from_str::<T>(&text).map_err(|e| format!("응답 해석 실패: {e}"))
}

/// GET JSON.
pub async fn get_json<T>(url: &str) -> Result<T, String>
where
    T: DeserializeOwned,
{
    finish(Request::get(url).send().await).await
}

/// POST a JSON body.
pub async fn post_json<T, B>(url: &str, body: &B) -> Result<T, String>
where
    T: DeserializeOwned,
    B: Serialize + ?Sized,
{
    let req = Request::post(url)
        .json(body)
        .map_err(|e| format!("요청을 만들지 못했습니다: {e}"))?;
    finish(req.send().await).await
}

/// PATCH a JSON body.
pub async fn patch_json<T, B>(url: &str, body: &B) -> Result<T, String>
where
    T: DeserializeOwned,
    B: Serialize + ?Sized,
{
    let req = Request::patch(url)
        .json(body)
        .map_err(|e| format!("요청을 만들지 못했습니다: {e}"))?;
    finish(req.send().await).await
}

/// POST with no body.
pub async fn post_empty<T>(url: &str) -> Result<T, String>
where
    T: DeserializeOwned,
{
    finish(Request::post(url).send().await).await
}

/// DELETE request, discarding/returning the JSON body as `Value`.
pub async fn delete_json(url: &str) -> Result<Value, String> {
    finish(Request::delete(url).send().await).await
}

/// POST multipart/form-data. `form` is a `web_sys::FormData`.
pub async fn post_multipart<T>(url: &str, form: web_sys::FormData) -> Result<T, String>
where
    T: DeserializeOwned,
{
    let req = Request::post(url)
        .body(wasm_bindgen::JsValue::from(form))
        .map_err(|e| format!("업로드 요청을 만들지 못했습니다: {e}"))?;
    finish(req.send().await).await
}

// ---------- endpoints ----------

/// `GET /api/health` (loosely typed; only presence is used by the footer).
pub async fn health() -> Result<Value, String> {
    get_json("/api/health").await
}

/// `GET /api/books`
pub async fn list_books() -> Result<Vec<Book>, String> {
    get_json("/api/books").await
}

/// `GET /api/books/{id}`
pub async fn get_book(book_id: &str) -> Result<BookDetail, String> {
    get_json(&format!("/api/books/{book_id}")).await
}

/// `POST /api/books` with a server-side path.
pub async fn create_book_by_path(path: &str, title: Option<String>) -> Result<Book, String> {
    let body = CreateBookByPathRequest {
        path: path.to_string(),
        title,
    };
    post_json("/api/books", &body).await
}

/// `POST /api/books` multipart (fields `file` / `files` + optional `title`).
pub async fn create_book_multipart(form: web_sys::FormData) -> Result<Book, String> {
    post_multipart("/api/books", form).await
}

/// `POST /api/books/{id}/translate` → `{ job_id }`
pub async fn start_translate(
    book_id: &str,
    req: &TranslateRequest,
) -> Result<JobIdResponse, String> {
    post_json(&format!("/api/books/{book_id}/translate"), req).await
}

/// `GET /api/jobs/{id}`
pub async fn get_job(job_id: &str) -> Result<Job, String> {
    get_json(&format!("/api/jobs/{job_id}")).await
}

/// `POST /api/jobs/{id}/cancel`
pub async fn cancel_job(job_id: &str) -> Result<Value, String> {
    post_empty(&format!("/api/jobs/{job_id}/cancel")).await
}

/// `GET /api/pages/{id}` → PageDetail (page + regions).
pub async fn get_page_detail(page_id: &str) -> Result<PageDetail, String> {
    get_json(&format!("/api/pages/{page_id}")).await
}

/// `PATCH /api/regions/{id}`
pub async fn patch_region(
    region_id: &str,
    req: &PatchRegionRequest,
) -> Result<Region, String> {
    patch_json(&format!("/api/regions/{region_id}"), req).await
}

/// `POST /api/pages/{id}/rerender` → PageDetail.
pub async fn rerender_page(page_id: &str) -> Result<PageDetail, String> {
    post_empty(&format!("/api/pages/{page_id}/rerender")).await
}

/// `POST /api/pages/{id}/retranslate` → PageDetail.
pub async fn retranslate_page(
    page_id: &str,
    req: &RetranslateRequest,
) -> Result<PageDetail, String> {
    post_json(&format!("/api/pages/{page_id}/retranslate"), req).await
}

/// `POST /api/books/{id}/export` → `{ url, path }`
pub async fn export_book(book_id: &str, format: &str) -> Result<ExportResponse, String> {
    let body = ExportRequest {
        format: format.to_string(),
    };
    post_json(&format!("/api/books/{book_id}/export"), &body).await
}

/// `GET /api/glossary`
pub async fn list_glossary() -> Result<Vec<GlossaryEntry>, String> {
    get_json("/api/glossary").await
}

/// `POST /api/glossary`
pub async fn create_glossary(
    req: &CreateGlossaryRequest,
) -> Result<GlossaryEntry, String> {
    post_json("/api/glossary", req).await
}

/// `DELETE /api/glossary/{id}`
pub async fn delete_glossary(id: i64) -> Result<Value, String> {
    delete_json(&format!("/api/glossary/{id}")).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_message_extracts_server_error_field() {
        assert_eq!(
            error_message(404, r#"{"error":"책을 찾을 수 없습니다"}"#),
            "404: 책을 찾을 수 없습니다"
        );
    }

    #[test]
    fn error_message_empty_body_uses_status_only() {
        assert_eq!(error_message(500, ""), "서버 오류 (HTTP 500)");
        assert_eq!(error_message(500, "   "), "서버 오류 (HTTP 500)");
    }

    #[test]
    fn error_message_plain_body_is_truncated_to_300_chars() {
        let body = "x".repeat(400);
        let msg = error_message(502, &body);
        assert!(msg.starts_with("서버 오류 (HTTP 502): "), "got {msg}");
        assert_eq!(msg.matches('x').count(), 300);
    }
}
