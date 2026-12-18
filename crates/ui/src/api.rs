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

// ---------- endpoint descriptors (pure) ----------
//
// `ApiEndpoint` fixes the CONTRACT 6.5 method/path/request shape as a pure
// value so host unit tests can assert the contract without gloo-net.
// The API wrappers below derive their request URL/body from these
// descriptors, so paths and request bodies are defined in one place.

/// HTTP method + path + optional JSON request body for one API endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiEndpoint {
    method: &'static str,
    path: String,
    body: Option<serde_json::Value>,
}

impl ApiEndpoint {
    pub fn method(&self) -> &'static str {
        self.method
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn json_body(&self) -> Option<&serde_json::Value> {
        self.body.as_ref()
    }
}

fn endpoint(method: &'static str, path: String, body: Option<serde_json::Value>) -> ApiEndpoint {
    ApiEndpoint { method, path, body }
}

fn endpoint_json(
    method: &'static str,
    path: String,
    req: &impl Serialize,
) -> Result<ApiEndpoint, String> {
    let body = serde_json::to_value(req).map_err(|e| e.to_string())?;
    Ok(endpoint(method, path, Some(body)))
}

fn endpoint_json_body(ep: &ApiEndpoint) -> Result<serde_json::Value, String> {
    match ep.json_body() {
        Some(body) => Ok(body.clone()),
        None => Err("요청 본문을 만들 수 없습니다".to_string()),
    }
}

/// `GET /api/health` (loosely typed; only presence is used by the footer).
pub fn endpoint_health() -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", "/api/health".to_string(), None))
}

/// `GET /api/books`
pub fn endpoint_list_books() -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", "/api/books".to_string(), None))
}

/// `GET /api/books/{id}`
pub fn endpoint_get_book(book_id: &str) -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", format!("/api/books/{book_id}"), None))
}

/// `POST /api/books` with a server-side path.
pub fn endpoint_create_book_by_path(path: &str, title: Option<&str>) -> Result<ApiEndpoint, String> {
    endpoint_json(
        "POST",
        "/api/books".to_string(),
        &CreateBookByPathRequest {
            path: path.to_string(),
            title: title.map(|t| t.to_string()),
        },
    )
}

/// `POST /api/books` multipart (fields `file` / `files` + optional `title`).
pub fn endpoint_create_book_multipart() -> Result<ApiEndpoint, String> {
    Ok(endpoint("POST", "/api/books".to_string(), None))
}

/// `POST /api/books/{id}/translate` → `{ job_id }`
pub fn endpoint_start_translate(book_id: &str, req: &TranslateRequest) -> Result<ApiEndpoint, String> {
    endpoint_json("POST", format!("/api/books/{book_id}/translate"), req)
}

/// `GET /api/jobs/{id}`
pub fn endpoint_get_job(job_id: &str) -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", format!("/api/jobs/{job_id}"), None))
}

/// `POST /api/jobs/{id}/cancel`
pub fn endpoint_cancel_job(job_id: &str) -> Result<ApiEndpoint, String> {
    Ok(endpoint("POST", format!("/api/jobs/{job_id}/cancel"), None))
}

/// `GET /api/pages/{id}` → PageDetail (page + regions).
pub fn endpoint_get_page_detail(page_id: &str) -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", format!("/api/pages/{page_id}"), None))
}

/// `PATCH /api/regions/{id}`
pub fn endpoint_patch_region(region_id: &str, req: &PatchRegionRequest) -> Result<ApiEndpoint, String> {
    endpoint_json("PATCH", format!("/api/regions/{region_id}"), req)
}

/// `POST /api/pages/{id}/rerender` → PageDetail.
pub fn endpoint_rerender_page(page_id: &str) -> Result<ApiEndpoint, String> {
    Ok(endpoint("POST", format!("/api/pages/{page_id}/rerender"), None))
}

/// `POST /api/pages/{id}/retranslate` → PageDetail.
pub fn endpoint_retranslate_page(
    page_id: &str,
    req: &RetranslateRequest,
) -> Result<ApiEndpoint, String> {
    endpoint_json("POST", format!("/api/pages/{page_id}/retranslate"), req)
}

/// `POST /api/books/{id}/export` → `{ url, path }`
pub fn endpoint_export_book(book_id: &str, format: &str) -> Result<ApiEndpoint, String> {
    endpoint_json(
        "POST",
        format!("/api/books/{book_id}/export"),
        &ExportRequest {
            format: format.to_string(),
        },
    )
}

/// `GET /api/glossary`
pub fn endpoint_list_glossary() -> Result<ApiEndpoint, String> {
    Ok(endpoint("GET", "/api/glossary".to_string(), None))
}

/// `POST /api/glossary`
pub fn endpoint_create_glossary(req: &CreateGlossaryRequest) -> Result<ApiEndpoint, String> {
    endpoint_json("POST", "/api/glossary".to_string(), req)
}

/// `DELETE /api/glossary/{id}`
pub fn endpoint_delete_glossary(id: i64) -> Result<ApiEndpoint, String> {
    Ok(endpoint("DELETE", format!("/api/glossary/{id}"), None))
}

/// FormData field name for the book upload: `file` for a single image,
/// `files` for multiple (CONTRACT 6.5 multipart rules).
pub fn multipart_file_field(file_count: usize) -> &'static str {
    if file_count == 1 {
        "file"
    } else {
        "files"
    }
}

// ---------- endpoints (wrappers use the descriptors above) ----------

/// `GET /api/health` (loosely typed; only presence is used by the footer).
pub async fn health() -> Result<Value, String> {
    let ep = endpoint_health()?;
    get_json(ep.path()).await
}

/// `GET /api/books`
pub async fn list_books() -> Result<Vec<Book>, String> {
    let ep = endpoint_list_books()?;
    get_json(ep.path()).await
}

/// `GET /api/books/{id}`
pub async fn get_book(book_id: &str) -> Result<BookDetail, String> {
    let ep = endpoint_get_book(book_id)?;
    get_json(ep.path()).await
}

/// `POST /api/books` with a server-side path.
pub async fn create_book_by_path(path: &str, title: Option<String>) -> Result<Book, String> {
    let ep = endpoint_create_book_by_path(path, title.as_deref())?;
    let body = endpoint_json_body(&ep)?;
    post_json(ep.path(), &body).await
}

/// `POST /api/books` multipart (fields `file` / `files` + optional `title`).
pub async fn create_book_multipart(form: web_sys::FormData) -> Result<Book, String> {
    let ep = endpoint_create_book_multipart()?;
    post_multipart(ep.path(), form).await
}

/// `POST /api/books/{id}/translate` → `{ job_id }`
pub async fn start_translate(
    book_id: &str,
    req: &TranslateRequest,
) -> Result<JobIdResponse, String> {
    let ep = endpoint_start_translate(book_id, req)?;
    let body = endpoint_json_body(&ep)?;
    post_json(ep.path(), &body).await
}

/// `GET /api/jobs/{id}`
pub async fn get_job(job_id: &str) -> Result<Job, String> {
    let ep = endpoint_get_job(job_id)?;
    get_json(ep.path()).await
}

/// `POST /api/jobs/{id}/cancel`
pub async fn cancel_job(job_id: &str) -> Result<Value, String> {
    let ep = endpoint_cancel_job(job_id)?;
    post_empty(ep.path()).await
}

/// `GET /api/pages/{id}` → PageDetail (page + regions).
pub async fn get_page_detail(page_id: &str) -> Result<PageDetail, String> {
    let ep = endpoint_get_page_detail(page_id)?;
    get_json(ep.path()).await
}

/// `PATCH /api/regions/{id}`
pub async fn patch_region(
    region_id: &str,
    req: &PatchRegionRequest,
) -> Result<Region, String> {
    let ep = endpoint_patch_region(region_id, req)?;
    let body = endpoint_json_body(&ep)?;
    patch_json(ep.path(), &body).await
}

/// `POST /api/pages/{id}/rerender` → PageDetail.
pub async fn rerender_page(page_id: &str) -> Result<PageDetail, String> {
    let ep = endpoint_rerender_page(page_id)?;
    post_empty(ep.path()).await
}

/// `POST /api/pages/{id}/retranslate` → PageDetail.
pub async fn retranslate_page(
    page_id: &str,
    req: &RetranslateRequest,
) -> Result<PageDetail, String> {
    let ep = endpoint_retranslate_page(page_id, req)?;
    let body = endpoint_json_body(&ep)?;
    post_json(ep.path(), &body).await
}

/// `POST /api/books/{id}/export` → `{ url, path }`
pub async fn export_book(book_id: &str, format: &str) -> Result<ExportResponse, String> {
    let ep = endpoint_export_book(book_id, format)?;
    let body = endpoint_json_body(&ep)?;
    post_json(ep.path(), &body).await
}

/// `GET /api/glossary`
pub async fn list_glossary() -> Result<Vec<GlossaryEntry>, String> {
    let ep = endpoint_list_glossary()?;
    get_json(ep.path()).await
}

/// `POST /api/glossary`
pub async fn create_glossary(
    req: &CreateGlossaryRequest,
) -> Result<GlossaryEntry, String> {
    let ep = endpoint_create_glossary(req)?;
    let body = endpoint_json_body(&ep)?;
    post_json(ep.path(), &body).await
}

/// `DELETE /api/glossary/{id}`
pub async fn delete_glossary(id: i64) -> Result<Value, String> {
    let ep = endpoint_delete_glossary(id)?;
    delete_json(ep.path()).await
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

    // ---------- API endpoint contract (pure descriptors) ----------

    fn method_of(ep: &ApiEndpoint) -> &'static str {
        ep.method()
    }

    fn path_of(ep: &ApiEndpoint) -> &str {
        ep.path()
    }

    fn body_of(ep: &ApiEndpoint) -> Option<&serde_json::Value> {
        ep.json_body()
    }

    #[test]
    fn endpoint_health_is_get_without_body() {
        let ep = endpoint_health().expect("health endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/health");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_list_books_is_get() {
        let ep = endpoint_list_books().expect("list books endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/books");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_get_book_path_embeds_id() {
        let ep = endpoint_get_book("b9").expect("get book endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/books/b9");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_create_book_by_path_request_shape() {
        let ep = endpoint_create_book_by_path("books/x", None).expect("create by path");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/books");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"path": "books/x"})));
        let ep = endpoint_create_book_by_path("books/x", Some("제목")).expect("create by path");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"path": "books/x", "title": "제목"})));
    }

    #[test]
    fn endpoint_start_translate_serializes_request() {
        let req = TranslateRequest {
            from: Some(0),
            to: Some(2),
            force: None,
        };
        let ep = endpoint_start_translate("b1", &req).expect("start translate");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/books/b1/translate");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"from": 0, "to": 2})));
    }

    #[test]
    fn endpoint_get_job_path() {
        let ep = endpoint_get_job("j3").expect("get job endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/jobs/j3");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_cancel_job_path() {
        let ep = endpoint_cancel_job("j3").expect("cancel job endpoint");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/jobs/j3/cancel");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_get_page_detail_path() {
        let ep = endpoint_get_page_detail("p1").expect("get page detail endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/pages/p1");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_patch_region_request_shape() {
        let req = PatchRegionRequest {
            ko: Some("안녕".to_string()),
            font_size: None,
        };
        let ep = endpoint_patch_region("r1", &req).expect("patch region");
        assert_eq!(method_of(&ep), "PATCH");
        assert_eq!(path_of(&ep), "/api/regions/r1");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"ko": "안녕"})));

        let req = PatchRegionRequest {
            ko: Some("안녕".to_string()),
            font_size: Some(None),
        };
        let ep = endpoint_patch_region("r1", &req).expect("patch region");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"ko": "안녕", "font_size": null})));

        let req = PatchRegionRequest {
            ko: None,
            font_size: Some(Some(32.5)),
        };
        let ep = endpoint_patch_region("r1", &req).expect("patch region");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"font_size": 32.5})));
    }

    #[test]
    fn endpoint_rerender_page_path() {
        let ep = endpoint_rerender_page("p1").expect("rerender page endpoint");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/pages/p1/rerender");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_retranslate_page_serializes_region_id() {
        let req = RetranslateRequest {
            region_id: Some("r1".to_string()),
            force: None,
        };
        let ep = endpoint_retranslate_page("p1", &req).expect("retranslate page");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/pages/p1/retranslate");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"region_id": "r1"})));
    }

    #[test]
    fn endpoint_export_book_serializes_format() {
        let ep = endpoint_export_book("b1", "cbz").expect("export book");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/books/b1/export");
        assert_eq!(body_of(&ep), Some(&serde_json::json!({"format": "cbz"})));
    }

    #[test]
    fn endpoint_list_glossary_path() {
        let ep = endpoint_list_glossary().expect("list glossary endpoint");
        assert_eq!(method_of(&ep), "GET");
        assert_eq!(path_of(&ep), "/api/glossary");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_create_glossary_serializes_fields() {
        let req = CreateGlossaryRequest {
            src: "山姫".to_string(),
            dst: "산희".to_string(),
            scope: Some("global".to_string()),
            note: None,
        };
        let ep = endpoint_create_glossary(&req).expect("create glossary");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/glossary");
        assert_eq!(
            body_of(&ep),
            Some(&serde_json::json!({"src": "山姫", "dst": "산희", "scope": "global"}))
        );
    }

    #[test]
    fn endpoint_delete_glossary_path() {
        let ep = endpoint_delete_glossary(7).expect("delete glossary");
        assert_eq!(method_of(&ep), "DELETE");
        assert_eq!(path_of(&ep), "/api/glossary/7");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn endpoint_create_book_multipart_is_post_without_json_body() {
        let ep = endpoint_create_book_multipart().expect("create book multipart");
        assert_eq!(method_of(&ep), "POST");
        assert_eq!(path_of(&ep), "/api/books");
        assert!(body_of(&ep).is_none());
    }

    #[test]
    fn multipart_file_field_matches_contract() {
        assert_eq!(multipart_file_field(1), "file");
        assert_eq!(multipart_file_field(2), "files");
        assert_eq!(multipart_file_field(5), "files");
    }
}
