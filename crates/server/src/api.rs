//! HTTP API (axum 0.8): REST endpoints from CONTRACT 6.5 plus the built-web
//! UI served from `ui_dir` with an SPA fallback.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::extract::DefaultBodyLimit;
use axum::extract::{FromRequest, Multipart, Path as AxumPath, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::response::sse::{Event, KeepAlive};
use axum::response::{IntoResponse, Response, Sse};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures::StreamExt;
use serde::Deserialize;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use translate_jap_core::{now_unix, AppConfig, BBox, PageStatus, RegionStyle};
use translate_jap_ml as ml;
use translate_jap_render as render;

use crate::ingest;
use crate::jobs::{clamp_range, JobManager};
use crate::pipeline::PageEngine;
use crate::store::{RegionPatch, Store};
use crate::Error;

/// Shared application state for all handlers.
#[derive(Clone)]
pub struct AppState {
    /// Runtime configuration.
    pub config: AppConfig,
    /// SQLite store.
    pub store: Store,
    /// Page translation engine.
    pub engine: PageEngine,
    /// Background job manager.
    pub jobs: JobManager,
}

/// Handler result type.
type ApiResult<T> = std::result::Result<T, ApiError>;

/// JSON error body `{ "error": ... }` with a status code.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
    fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }
    fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError::from(Error::from(e))
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        ApiError::from(Error::from(e))
    }
}

impl From<render::RenderError> for ApiError {
    fn from(e: render::RenderError) -> Self {
        ApiError::from(Error::from(e))
    }
}

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        let status = match &e {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Error::Cancelled => StatusCode::BAD_REQUEST,
            Error::Io(io) if io.kind() == std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, e.to_string())
    }
}

/// Resolve which directory holds the built UI.
pub fn resolve_ui_dir(config: &AppConfig) -> PathBuf {
    let fallback = PathBuf::from("crates/ui/dist");
    if config.ui_dir.join("index.html").is_file() {
        config.ui_dir.clone()
    } else if fallback.join("index.html").is_file() {
        fallback
    } else {
        config.ui_dir.clone()
    }
}

/// Build the full application router (API + UI fallback).
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/health", get(health))
        .route(
            "/api/books",
            // The `Multipart` extractor applies axum's default 2 MiB
            // request body limit; raise it to match the router-wide
            // 512 MiB limit so >2 MiB uploads are accepted.
            post(create_book)
                .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
                .get(list_books),
        )
        .route("/api/books/{id}", get(get_book))
        .route("/api/books/{id}/translate", post(start_translate))
        .route("/api/books/{id}/export", post(export_book))
        .route("/api/jobs/{id}", get(get_job))
        .route("/api/jobs/{id}/events", get(job_events))
        .route("/api/jobs/{id}/cancel", post(cancel_job))
        .route("/api/pages/{id}", get(get_page))
        .route("/api/pages/{id}/image/{kind}", get(page_image))
        .route("/api/pages/{id}/rerender", post(rerender_page))
        .route("/api/pages/{id}/retranslate", post(retranslate_page))
        .route("/api/regions/{id}", patch(patch_region))
        .route("/api/glossary", get(list_glossary).post(create_glossary))
        .route("/api/glossary/{id}", delete(delete_glossary))
        .route("/api/exports/{*path}", get(get_export))
        .route(
            "/api/{*rest}",
            get(not_found_api)
                .post(not_found_api)
                .delete(not_found_api)
                .patch(not_found_api)
                .put(not_found_api),
        );

    let ui_dir = resolve_ui_dir(&state.config);
    let index = ui_dir.join("index.html");
    let ui = Router::new()
        .fallback_service(ServeDir::new(ui_dir).not_found_service(ServeFile::new(index)));

    api.with_state(state)
        .merge(ui)
        // tower-http's default compression predicate excludes
        // `text/event-stream` responses, so SSE (job event streams) is
        // never content-encoded or buffered; only other responses are
        // compressed when the client sends `Accept-Encoding: gzip`.
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .layer(RequestBodyLimitLayer::new(512 * 1024 * 1024)) // 512 MiB for CBZ/multi-image uploads
        .layer(TraceLayer::new_for_http())
}

async fn not_found_api() -> ApiError {
    ApiError::not_found("api route not found")
}

// -- health ---------------------------------------------------------------

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    let paths = ml::ModelPaths::from_models_dir(&state.config.models_dir);
    let ocr_ok = paths.ocr_dir.join("encoder_model.onnx").is_file()
        && paths.ocr_dir.join("decoder_model.onnx").is_file()
        && paths.ocr_dir.join("vocab.txt").is_file();
    let h = state.engine.ollama().health().await;
    Json(serde_json::json!({
        "status": "ok",
        "ollama": {
            "ok": h.ok,
            "error": h.error,
            "base_url": h.base_url,
            "model": h.model,
            "ollama_version": h.ollama_version,
            "model_loaded": h.model_loaded,
            "processor": h.processor,
            "size_vram": h.size_vram,
            "size_total": h.size_total,
            "context_length": h.context_length,
        },
        "models": {
            "detector": paths.detector.is_file(),
            "ocr": ocr_ok,
            "lama": paths.lama.is_file(),
        },
        "data_dir": state.config.data_dir.display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

// -- books ----------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
struct CreateBookRequest {
    path: Option<String>,
    title: Option<String>,
}

async fn create_book(State(state): State<AppState>, req: Request) -> ApiResult<Response> {
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let book = if content_type.contains("multipart/form-data") {
        let mut multipart = Multipart::from_request(req, &state)
            .await
            .map_err(|e| ApiError::bad_request(format!("invalid multipart body: {e}")))?;
        let mut uploads: Vec<(String, Vec<u8>)> = Vec::new();
        let mut title: Option<String> = None;
        while let Some(field) = multipart
            .next_field()
            .await
            .map_err(|e| ApiError::bad_request(format!("multipart error: {e}")))?
        {
            let name = field.name().unwrap_or("").to_string();
            match name.as_str() {
                "title" => {
                    title = Some(
                        field
                            .text()
                            .await
                            .map_err(|e| ApiError::bad_request(format!("multipart error: {e}")))?,
                    );
                }
                "file" | "files" => {
                    let filename = field
                        .file_name()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "upload".to_string());
                    let bytes = field
                        .bytes()
                        .await
                        .map_err(|e| ApiError::bad_request(format!("multipart error: {e}")))?;
                    uploads.push((filename, bytes.to_vec()));
                }
                _ => {
                    let _ = field.bytes().await;
                }
            }
        }
        if uploads.is_empty() {
            return Err(ApiError::bad_request(
                "multipart upload requires a `file` or `files` field",
            ));
        }
        let config = state.config.clone();
        let store = state.store.clone();
        tokio::task::spawn_blocking(move || ingest::ingest_upload(&config, &store, &uploads, title))
            .await
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??
    } else {
        let bytes = axum::body::to_bytes(req.into_body(), usize::MAX)
            .await
            .map_err(|e| ApiError::bad_request(format!("failed to read body: {e}")))?;
        let body: CreateBookRequest = if bytes.iter().all(|b| b.is_ascii_whitespace()) {
            CreateBookRequest::default()
        } else {
            serde_json::from_slice(&bytes)
                .map_err(|e| ApiError::bad_request(format!("invalid JSON body: {e}")))?
        };
        let path = body
            .path
            .filter(|p| !p.trim().is_empty())
            .ok_or_else(|| ApiError::bad_request("`path` is required"))?;
        let config = state.config.clone();
        let store = state.store.clone();
        let title = body.title;
        tokio::task::spawn_blocking(move || {
            ingest::ingest_path(&config, &store, Path::new(&path), title)
        })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??
    };

    Ok((StatusCode::CREATED, Json(book)).into_response())
}

async fn list_books(
    State(state): State<AppState>,
) -> ApiResult<Json<Vec<translate_jap_core::Book>>> {
    Ok(Json(state.store.list_books()?))
}

async fn get_book(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<translate_jap_core::BookDetail>> {
    Ok(Json(state.store.get_book_detail(&id)?))
}

// -- translate jobs ---------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
struct TranslateRequest {
    from: Option<i32>,
    to: Option<i32>,
    force: Option<bool>,
}

fn parse_optional_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> ApiResult<T> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(T::default());
    }
    serde_json::from_slice(bytes)
        .map_err(|e| ApiError::bad_request(format!("invalid JSON body: {e}")))
}

async fn start_translate(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    body: axum::body::Bytes,
) -> ApiResult<Response> {
    let req: TranslateRequest = parse_optional_json(&body)?;
    let book = state.store.get_book(&id)?;
    let page_count = state.store.list_pages(&id)?.len();
    let _ = book;
    let (from, to) = clamp_range(page_count, req.from, req.to);
    let job = state
        .jobs
        .start_translate(&id, from, to, req.force.unwrap_or(false))?;
    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "job_id": job.id })),
    )
        .into_response())
}

async fn get_job(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<translate_jap_core::Job>> {
    Ok(Json(state.jobs.get(&id)?))
}

async fn job_events(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Sse<impl futures::Stream<Item = std::result::Result<Event, std::convert::Infallible>>>>
{
    let _ = state.jobs.get(&id)?;
    let stream = state.jobs.subscribe(&id)?;
    let mapped = stream.map(|event| {
        let data = serde_json::to_string(&event).unwrap_or_default();
        Ok::<_, std::convert::Infallible>(Event::default().event(event.event_type()).data(data))
    });
    Ok(Sse::new(mapped).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    ))
}

async fn cancel_job(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let _ = state.jobs.cancel(&id)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// -- pages & regions --------------------------------------------------------

async fn get_page(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<translate_jap_core::PageDetail>> {
    Ok(Json(state.store.get_page_detail(&id)?))
}

#[derive(Debug, Default, Deserialize)]
struct PatchRegionRequest {
    ko: Option<Option<String>>,
    font_size: Option<Option<f32>>,
    bbox: Option<serde_json::Value>,
    style: Option<RegionStyle>,
    jp: Option<Option<String>>,
}

fn parse_bbox_value(value: &serde_json::Value) -> std::result::Result<BBox, ApiError> {
    if let Some(arr) = value.as_array() {
        if arr.len() == 4 {
            let nums: Option<Vec<f32>> = arr.iter().map(|v| v.as_f64().map(|f| f as f32)).collect();
            if let Some(n) = nums {
                return Ok(BBox::from_array([n[0], n[1], n[2], n[3]]));
            }
        }
        return Err(ApiError::bad_request("bbox array must have 4 numbers"));
    }
    serde_json::from_value::<BBox>(value.clone())
        .map_err(|e| ApiError::bad_request(format!("invalid bbox: {e}")))
}

async fn patch_region(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PatchRegionRequest>,
) -> ApiResult<Json<translate_jap_core::Region>> {
    let old_region = state.store.get_region(&id)?;
    let page_id = old_region.page_id.clone();
    let page = state.store.get_page(&page_id)?;
    // Compute the page's current render cache key so it can be deleted.
    let old_regions = state.store.list_regions(&page_id)?;
    let old_key =
        crate::pipeline::render_cache_key_for(&page.id, &old_regions, &state.config.font_path);

    let bbox = match &req.bbox {
        Some(v) => Some(parse_bbox_value(v)?),
        None => None,
    };
    let patch = RegionPatch {
        ko: req.ko,
        font_size: req.font_size,
        jp: req.jp,
        bbox,
        style: req.style,
        class: None,
        confidence: None,
    };
    let updated = state.store.update_region(&id, &patch)?;

    // Invalidate rendered outputs for the page.
    if let Some(rel) = &page.translated_path {
        let _ = tokio::fs::remove_file(state.config.resolve_data_path(rel)).await;
    }
    if let Some(rel) = &page.thumb_path {
        let _ = tokio::fs::remove_file(state.config.resolve_data_path(rel)).await;
    }
    let _ = state.store.cache_delete(&old_key);
    let _ = state
        .store
        .update_page_status(&page_id, PageStatus::Translated, None);
    state.store.clear_page_rendered(&page_id)?;

    Ok(Json(updated))
}

async fn rerender_page(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Json<translate_jap_core::PageDetail>> {
    Ok(Json(state.engine.rerender_page(&id).await?))
}

#[derive(Debug, Default, Deserialize)]
struct RetranslateRequest {
    region_id: Option<String>,
    force: Option<bool>,
}

async fn retranslate_page(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    body: axum::body::Bytes,
) -> ApiResult<Json<translate_jap_core::PageDetail>> {
    let req: RetranslateRequest = parse_optional_json(&body)?;
    Ok(Json(
        state
            .engine
            .retranslate_page(&id, req.region_id.as_deref(), req.force.unwrap_or(false))
            .await?,
    ))
}

/// Content type for a stored/served path, by extension.
pub fn content_type_for_path(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "tif" | "tiff" => "image/tiff",
        "html" | "htm" => "text/html; charset=utf-8",
        "md" | "markdown" => "text/markdown; charset=utf-8",
        "json" => "application/json",
        "cbz" => "application/vnd.comicbook+zip",
        "zip" => "application/zip",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn page_image(
    State(state): State<AppState>,
    AxumPath((id, kind)): AxumPath<(String, String)>,
) -> ApiResult<Response> {
    let page = state.store.get_page(&id)?;
    let rel = match kind.as_str() {
        "original" => page.image_path.clone(),
        "translated" => page
            .translated_path
            .clone()
            .ok_or_else(|| ApiError::not_found("page has no translated image"))?,
        "thumb" => page
            .thumb_path
            .clone()
            .ok_or_else(|| ApiError::not_found("page has no thumbnail"))?,
        other => {
            return Err(ApiError::bad_request(format!(
                "unknown image kind: {other}"
            )))
        }
    };
    let path = state.config.resolve_data_path(&rel);
    let bytes = tokio::fs::read(&path).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ApiError::not_found("image file missing")
        } else {
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
        }
    })?;
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(content_type_for_path(&rel)),
    );
    Ok(response)
}

// -- glossary ---------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
struct GlossaryQuery {
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateGlossaryRequest {
    src: String,
    dst: String,
    scope: Option<String>,
    note: Option<String>,
}

async fn list_glossary(
    State(state): State<AppState>,
    Query(q): Query<GlossaryQuery>,
) -> ApiResult<Json<Vec<translate_jap_core::GlossaryEntry>>> {
    Ok(Json(state.store.list_glossary(q.scope.as_deref())?))
}

async fn create_glossary(
    State(state): State<AppState>,
    Json(req): Json<CreateGlossaryRequest>,
) -> ApiResult<Response> {
    let entry = state
        .store
        .add_glossary(&req.src, &req.dst, req.scope.as_deref(), req.note)?;
    Ok((StatusCode::CREATED, Json(entry)).into_response())
}

async fn delete_glossary(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
) -> ApiResult<Json<serde_json::Value>> {
    if !state.store.delete_glossary(id)? {
        return Err(ApiError::not_found(format!("glossary entry {id}")));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

// -- export -----------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
struct ExportRequest {
    format: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Cbz,
    Markdown,
    Html,
    Json,
}

fn build_document(
    state: &AppState,
    book_id: &str,
    standalone: bool,
) -> ApiResult<render::TranslationDocument> {
    let detail = state.store.get_book_detail(book_id)?;
    let mut pages = Vec::new();
    for page in &detail.pages {
        let translated_file = if page.translated_path.is_some() {
            let p = state
                .config
                .resolve_data_path(page.translated_path.as_deref().unwrap_or(""));
            if p.is_file() {
                if standalone {
                    Some(format!("pages/{:03}.webp", page.idx + 1))
                } else {
                    Some(format!("{:03}.webp", page.idx + 1))
                }
            } else {
                None
            }
        } else {
            None
        };
        let regions = state.store.list_regions(&page.id)?;
        pages.push(render::PageDocument {
            page_idx: page.idx,
            page_number: page.idx + 1,
            original_file: Some(
                Path::new(&page.image_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| page.image_path.clone()),
            ),
            translated_file,
            regions: regions
                .into_iter()
                .map(|r| render::RegionDocument {
                    idx: r.idx,
                    class: r.class.as_str().to_string(),
                    jp: r.jp.unwrap_or_default(),
                    ko: r.ko.unwrap_or_default(),
                })
                .collect(),
        });
    }
    Ok(render::TranslationDocument {
        title: detail.book.title.clone(),
        generated_at: now_unix(),
        source: detail.book.source_path.clone(),
        pages,
    })
}

async fn export_book(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    body: axum::body::Bytes,
) -> ApiResult<Json<serde_json::Value>> {
    let req: ExportRequest = parse_optional_json(&body)?;
    let format_raw = req
        .format
        .unwrap_or_else(|| "cbz".to_string())
        .to_ascii_lowercase();
    let format = match format_raw.as_str() {
        "cbz" | "zip" => ExportFormat::Cbz,
        "markdown" | "md" => ExportFormat::Markdown,
        "html" | "htm" => ExportFormat::Html,
        "json" => ExportFormat::Json,
        other => {
            return Err(ApiError::bad_request(format!(
                "unsupported export format: {other}"
            )))
        }
    };

    let detail = state.store.get_book_detail(&id)?;
    let export_dir = state.config.exports_dir().join(&id);
    tokio::fs::create_dir_all(&export_dir).await?;

    let (filename, out_path) = match format {
        ExportFormat::Cbz => {
            let doc = build_document(&state, &id, false)?;
            let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
            for page in &detail.pages {
                if let Some(rel) = &page.translated_path {
                    let p = state.config.resolve_data_path(rel);
                    if p.is_file() {
                        let bytes = tokio::fs::read(&p).await?;
                        entries.push((format!("{:03}.webp", page.idx + 1), bytes));
                    }
                }
            }
            entries.push((
                "translation.html".to_string(),
                render::document_to_html(&doc).into_bytes(),
            ));
            entries.push((
                "translation.md".to_string(),
                render::document_to_markdown(&doc).into_bytes(),
            ));
            entries.push((
                "translation.json".to_string(),
                serde_json::to_string_pretty(&doc)?.into_bytes(),
            ));
            let out = export_dir.join("translated.cbz");
            let out_clone = out.clone();
            tokio::task::spawn_blocking(move || render::export_cbz(&entries, &out_clone))
                .await
                .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
            ("translated.cbz".to_string(), out)
        }
        ExportFormat::Markdown | ExportFormat::Html | ExportFormat::Json => {
            // Copy translated pages next to the document so relative
            // `pages/NNN.webp` links in md/html resolve.
            let pages_dir = export_dir.join("pages");
            tokio::fs::create_dir_all(&pages_dir).await?;
            for page in &detail.pages {
                if let Some(rel) = &page.translated_path {
                    let src = state.config.resolve_data_path(rel);
                    if src.is_file() {
                        let dst = pages_dir.join(format!("{:03}.webp", page.idx + 1));
                        tokio::fs::copy(&src, &dst).await?;
                    }
                }
            }
            let doc = build_document(&state, &id, true)?;
            let (content, filename) = match format {
                ExportFormat::Markdown => (render::document_to_markdown(&doc), "translation.md"),
                ExportFormat::Html => (render::document_to_html(&doc), "translation.html"),
                _ => (serde_json::to_string_pretty(&doc)?, "translation.json"),
            };
            let out = export_dir.join(filename);
            tokio::fs::write(&out, content).await?;
            (filename.to_string(), out)
        }
    };

    let abs_path = tokio::fs::canonicalize(&out_path)
        .await
        .unwrap_or(out_path.clone());
    Ok(Json(serde_json::json!({
        "url": format!("/api/exports/{id}/{filename}"),
        "path": abs_path.display().to_string(),
    })))
}

async fn get_export(
    State(state): State<AppState>,
    AxumPath(path): AxumPath<String>,
) -> ApiResult<Response> {
    if path.trim().is_empty() {
        return Err(ApiError::not_found("export file not found"));
    }
    let rel = Path::new(&path);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return Err(ApiError::not_found("export file not found")),
        }
    }
    let full = state.config.exports_dir().join(rel);
    if !full.is_file() {
        return Err(ApiError::not_found("export file not found"));
    }
    let bytes = tokio::fs::read(&full).await?;
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(content_type_for_path(&path)),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types_by_extension() {
        assert_eq!(content_type_for_path("a/b.webp"), "image/webp");
        assert_eq!(content_type_for_path("x.JPG"), "image/jpeg");
        assert_eq!(
            content_type_for_path("x.cbz"),
            "application/vnd.comicbook+zip"
        );
        assert_eq!(
            content_type_for_path("x.unknown"),
            "application/octet-stream"
        );
    }

    #[test]
    fn parse_bbox_accepts_array_and_object_rejects_garbage() {
        let arr = parse_bbox_value(&serde_json::json!([1.0, 2.0, 30.0, 40.0])).unwrap();
        assert_eq!((arr.x1, arr.y1, arr.x2, arr.y2), (1.0, 2.0, 30.0, 40.0));
        let obj =
            parse_bbox_value(&serde_json::json!({"x1": 5.0, "y1": 6.0, "x2": 50.0, "y2": 60.0}))
                .unwrap();
        assert_eq!((obj.x1, obj.y1, obj.x2, obj.y2), (5.0, 6.0, 50.0, 60.0));
        assert!(parse_bbox_value(&serde_json::json!([1.0, 2.0])).is_err());
        assert!(parse_bbox_value(&serde_json::json!("nope")).is_err());
        assert!(parse_bbox_value(&serde_json::json!({"x1": 1.0})).is_err());
    }

    #[test]
    fn api_error_json_shape() {
        let err = ApiError::not_found("missing thing");
        let resp = err.into_response();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }
}
