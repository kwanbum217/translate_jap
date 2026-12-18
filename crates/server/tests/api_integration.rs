//! HTTP API integration tests (CONTRACT 6.5) driving the real router via
//! `tower::ServiceExt::oneshot` against a temporary data dir + in-temp
//! SQLite. No ONNX models and no network: the engine is built with
//! `PageEngine::load_deferred` and Ollama points at a closed local port.

use std::io::Cursor;
use std::path::PathBuf;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;
use translate_jap_core::{AppConfig, BBox, Job, JobStatus, PageStatus, RegionClass};
use translate_jap_server::api::{self, AppState};
use translate_jap_server::ingest;
use translate_jap_server::jobs::JobManager;
use translate_jap_server::pipeline::PageEngine;
use translate_jap_server::store::{JobUpdate, NewRegion, Store};

fn unique_temp(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("tj-api-{tag}-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_config(root: &std::path::Path) -> AppConfig {
    let cfg = AppConfig {
        data_dir: root.join("data"),
        models_dir: root.join("data/models"),
        // Closed discarded port: Ollama health fails fast, deterministically.
        ollama_base_url: "http://127.0.0.1:1".to_string(),
        ..AppConfig::default()
    };
    cfg.ensure_dirs().unwrap();
    cfg
}

fn make_app(cfg: &AppConfig) -> (Router, Store) {
    let store = Store::open(&cfg.db_path()).unwrap();
    let engine = PageEngine::load_deferred(cfg.clone(), store.clone()).unwrap();
    let jobs = JobManager::new(store.clone(), engine.clone());
    let state = AppState {
        config: cfg.clone(),
        store: store.clone(),
        engine,
        jobs,
    };
    (api::router(state), store)
}

fn make_app_full(cfg: &AppConfig) -> (Router, Store, JobManager) {
    let store = Store::open(&cfg.db_path()).unwrap();
    let engine = PageEngine::load_deferred(cfg.clone(), store.clone()).unwrap();
    let jobs = JobManager::new(store.clone(), engine.clone());
    let state = AppState {
        config: cfg.clone(),
        store: store.clone(),
        engine,
        jobs: jobs.clone(),
    };
    (api::router(state), store, jobs)
}

async fn request(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Vec<u8>>,
) -> (StatusCode, axum::http::HeaderMap, axum::body::Bytes) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let req = builder.body(Body::from(body.unwrap_or_default())).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, headers, bytes)
}

async fn request_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let raw = body.map(|v| serde_json::to_vec(&v).unwrap());
    let (status, _headers, bytes) = request(app, method, uri, raw).await;
    let value: Value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([40, 90, 200]));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

/// Pseudo-random PNG (1024x1024) whose encoded size exceeds 2 MiB, so a
/// single-upload ingest can be proven to pass a >2 MiB request body.
fn noise_png_bytes() -> Vec<u8> {
    let mut img = image::RgbImage::new(1024, 1024);
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for y in 0..1024u32 {
        for x in 0..1024u32 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let v = ((state >> 33) & 0xFF) as u8;
            img.put_pixel(x, y, image::Rgb([v, v, v]));
        }
    }
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    assert!(buf.len() > 2 * 1024 * 1024, "noise png must exceed 2 MiB");
    buf
}

/// Minimal multipart/form-data body with the given fields:
/// `(name, filename, bytes)`. `filename == None` emits a plain form field.
fn build_multipart(fields: &[(&str, Option<&str>, Vec<u8>)]) -> Vec<u8> {
    let boundary = "translate-jap-test-boundary";
    let mut out = Vec::new();
    for (name, filename, bytes) in fields {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match filename {
            Some(f) => {
                out.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{f}\"\r\n\r\n"
                    )
                    .as_bytes(),
                );
            }
            None => {
                out.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                );
            }
        }
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// Same as [`request`] but with extra request headers and a raw body
/// (used to send `Accept-Encoding` or multipart content types).
async fn request_extra(
    app: &Router,
    method: Method,
    uri: &str,
    extra_headers: &[(&'static str, &'static str)],
    body: Vec<u8>,
) -> (StatusCode, axum::http::HeaderMap, axum::body::Bytes) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req = builder.body(Body::from(body)).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (status, headers, bytes)
}

#[tokio::test]
async fn glossary_http_roundtrip_and_error_shapes() {
    let root = unique_temp("glossary");
    let cfg = test_config(&root);
    let (app, _store) = make_app(&cfg);

    let (status, body) = request_json(&app, Method::GET, "/api/books", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));

    let (status, created) = request_json(
        &app,
        Method::POST,
        "/api/glossary",
        Some(json!({"src": "太郎", "dst": "타로"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body: {created}");
    assert_eq!(created["scope"], "global");
    let id = created["id"].as_i64().expect("glossary id");

    let (status, list) = request_json(&app, Method::GET, "/api/glossary?scope=global", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Missing-required-field validation -> 400 with {"error": ...}
    let (status, err) = request_json(
        &app,
        Method::POST,
        "/api/glossary",
        Some(json!({"src": "", "dst": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().is_some(), "error shape: {err}");

    let (status, deleted) =
        request_json(&app, Method::DELETE, &format!("/api/glossary/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["ok"], true);

    let (status, err) =
        request_json(&app, Method::DELETE, &format!("/api/glossary/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(err["error"].as_str().is_some());

    // Unknown job / unknown api route -> JSON 404, never the SPA.
    let (status, err) = request_json(&app, Method::GET, "/api/jobs/no-such-job", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(err["error"].as_str().is_some(), "error shape: {err}");

    let (status, err) = request_json(&app, Method::GET, "/api/definitely-not-a-route", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(err["error"].as_str().is_some(), "error shape: {err}");

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn create_book_by_path_and_page_image_kinds() {
    let root = unique_temp("create");
    let cfg = test_config(&root);
    let (app, _store) = make_app(&cfg);

    let src_dir = root.join("chapter");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(src_dir.join("10.png"), png_bytes(30, 40)).unwrap();
    std::fs::write(src_dir.join("2.png"), png_bytes(10, 20)).unwrap();

    let (status, book) = request_json(
        &app,
        Method::POST,
        "/api/books",
        Some(json!({"path": src_dir.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body: {book}");
    assert_eq!(book["page_count"], 2);
    let book_id = book["id"].as_str().unwrap().to_string();

    let (status, detail) =
        request_json(&app, Method::GET, &format!("/api/books/{book_id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let pages = detail["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 2);
    // Natural sort: 2.png (10x20) before 10.png (30x40).
    assert_eq!(pages[0]["width"], 10);
    assert_eq!(pages[1]["width"], 30);
    let first_page = pages[0]["id"].as_str().unwrap().to_string();

    let (status, headers, bytes) = request(
        &app,
        Method::GET,
        &format!("/api/pages/{first_page}/image/original"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE].to_str().unwrap(), "image/png");
    assert_eq!(
        bytes.len(),
        png_bytes(10, 20).len(),
        "original bytes unchanged"
    );

    let (status, _) = request_json(
        &app,
        Method::GET,
        &format!("/api/pages/{first_page}/image/translated"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no translated image yet");

    let (status, err) = request_json(
        &app,
        Method::GET,
        &format!("/api/pages/{first_page}/image/bogus"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().is_some());

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn patch_region_invalidates_rendered_outputs() {
    let root = unique_temp("patch");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    let book = store.create_book("Seed", None).unwrap();
    let page = store
        .insert_page_parts(&book.id, 0, "books/seed/pages/000.png", 100, 100)
        .unwrap();
    let regions = store
        .upsert_regions(
            &page.id,
            &[NewRegion::new(
                0,
                BBox::new(1.0, 2.0, 50.0, 60.0),
                RegionClass::Speech,
            )],
        )
        .unwrap();
    store
        .update_region(
            &regions[0].id,
            &translate_jap_server::store::RegionPatch {
                ko: Some(Some("기존 번역".into())),
                ..Default::default()
            },
        )
        .unwrap();
    // Pretend a render exists on disk.
    let translated_abs = cfg.resolve_data_path("books/seed/translated/000.webp");
    let thumb_abs = cfg.resolve_data_path("books/seed/thumbs/000.webp");
    std::fs::create_dir_all(translated_abs.parent().unwrap()).unwrap();
    std::fs::create_dir_all(thumb_abs.parent().unwrap()).unwrap();
    std::fs::write(&translated_abs, b"webp").unwrap();
    std::fs::write(&thumb_abs, b"thumb").unwrap();
    store
        .update_page_rendered(
            &page.id,
            "books/seed/translated/000.webp",
            "books/seed/thumbs/000.webp",
        )
        .unwrap();

    let (status, patched) = request_json(
        &app,
        Method::PATCH,
        &format!("/api/regions/{}", regions[0].id),
        Some(json!({"ko": "새 번역", "font_size": 24.0})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {patched}");
    assert_eq!(patched["ko"], "새 번역");
    assert_eq!(patched["font_size"], 24.0);

    let (status, detail) =
        request_json(&app, Method::GET, &format!("/api/pages/{}", page.id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["status"], PageStatus::Translated.as_str());
    assert!(
        detail["translated_path"].is_null(),
        "render invalidated: {detail}"
    );
    assert!(detail["thumb_path"].is_null());
    assert!(!translated_abs.exists(), "translated file deleted");
    assert!(!thumb_abs.exists(), "thumb file deleted");

    let (status, _) = request_json(
        &app,
        Method::PATCH,
        "/api/regions/no-such-region",
        Some(json!({"ko": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn export_json_document_and_download() {
    let root = unique_temp("export");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    let book = store.create_book("Export Me", None).unwrap();
    let page = store
        .insert_page_parts(&book.id, 0, "books/x/pages/000.png", 50, 50)
        .unwrap();
    let regions = store
        .upsert_regions(
            &page.id,
            &[NewRegion::new(
                0,
                BBox::new(0.0, 0.0, 10.0, 10.0),
                RegionClass::Speech,
            )],
        )
        .unwrap();
    store
        .update_region(
            &regions[0].id,
            &translate_jap_server::store::RegionPatch {
                jp: Some(Some("こんにちは".into())),
                ko: Some(Some("안녕하세요".into())),
                ..Default::default()
            },
        )
        .unwrap();

    let (status, err) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/export", book.id),
        Some(json!({"format": "bogus"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(err["error"].as_str().is_some());

    let (status, exported) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/export", book.id),
        Some(json!({"format": "json"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {exported}");
    let url = exported["url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("/api/exports/{}/translation.json", book.id));
    assert!(exported["path"].as_str().unwrap().starts_with('/'));

    let (status, _headers, bytes) = request(&app, Method::GET, &url, None).await;
    assert_eq!(status, StatusCode::OK);
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["title"], "Export Me");
    assert_eq!(doc["pages"][0]["page_number"], 1);
    assert_eq!(doc["pages"][0]["regions"][0]["jp"], "こんにちは");
    assert_eq!(doc["pages"][0]["regions"][0]["ko"], "안녕하세요");

    let (status, _) = request_json(
        &app,
        Method::GET,
        &format!("/api/exports/{}/../translation.json", book.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "path traversal rejected");

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn health_reports_missing_models() {
    let root = unique_temp("health");
    let cfg = test_config(&root);
    let (app, _store) = make_app(&cfg);

    let (status, body) = request_json(&app, Method::GET, "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["models"]["detector"], false);
    assert_eq!(body["models"]["ocr"], false);
    assert_eq!(body["models"]["lama"], false);
    assert_eq!(
        body["data_dir"].as_str().unwrap(),
        cfg.data_dir.display().to_string()
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn translate_job_with_deferred_engine_fails_pages_then_sse_terminal() {
    let root = unique_temp("job");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    // Missing book -> 404 before any job is created.
    let (status, _) = request_json(
        &app,
        Method::POST,
        "/api/books/no-such-book/translate",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // One real page on disk (via ingest); deferred engine has no detector,
    // so the page must fail (not hang) and the job must terminate.
    let src = root.join("one.png");
    std::fs::write(&src, png_bytes(8, 8)).unwrap();
    let book = ingest::ingest_path(&cfg, &store, &src, None).unwrap();

    let (status, started) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/translate", book.id),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "body: {started}");
    let job_id = started["job_id"].as_str().unwrap().to_string();

    // Poll until terminal (bounded).
    let mut job = Value::Null;
    for _ in 0..100 {
        let (status, body) =
            request_json(&app, Method::GET, &format!("/api/jobs/{job_id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        job = body;
        if ["done", "failed", "cancelled"].contains(&job["status"].as_str().unwrap_or("")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(job["status"], "done", "batch completes: {job}");
    assert_eq!(job["failed"], 1, "page without detector fails: {job}");
    assert_eq!(job["done"], 0);
    let page = store.list_pages(&book.id).unwrap();
    assert_eq!(page[0].status, PageStatus::Failed);

    // SSE for a finished job: one terminal event, then the stream ends.
    let collected = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        request(
            &app,
            Method::GET,
            &format!("/api/jobs/{job_id}/events"),
            None,
        ),
    )
    .await
    .expect("sse stream terminates");
    let (status, headers, bytes) = collected;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("text/event-stream"),
        "sse content type: {headers:?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("job.done"),
        "terminal event in sse body: {text}"
    );

    // Cancelling a finished job is a no-op success.
    let (status, body) = request_json(
        &app,
        Method::POST,
        &format!("/api/jobs/{job_id}/cancel"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], true);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn sse_not_compressed_even_with_accept_encoding_gzip() {
    let root = unique_temp("sse-comp");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);
    let book = store.create_book("Sse Book", None).unwrap();
    let job = store.create_job(&book.id, 0, 0, 0).unwrap();
    store
        .update_job(
            &job.id,
            &JobUpdate {
                status: Some(JobStatus::Cancelled),
                finished_at: Some(Some(1)),
                ..Default::default()
            },
        )
        .unwrap();

    // SSE request that advertises gzip support: the SSE response must not
    // be content-encoded (tower-http's default predicate excludes
    // `text/event-stream`) and must keep the streaming content type.
    let uri = format!("/api/jobs/{}/events", job.id);
    let (status, headers, bytes) = request_extra(
        &app,
        Method::GET,
        &uri,
        &[("accept-encoding", "gzip")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "sse status: {status}");
    let content_type = headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap();
    assert!(
        content_type.contains("text/event-stream"),
        "sse content type: {content_type}"
    );
    assert!(
        !headers.contains_key(&header::CONTENT_ENCODING),
        "SSE must not be content-encoded: {headers:?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("job.cancelled"), "sse body: {text}");

    // Contrast: a normal JSON response is gzipped when the client asks for
    // gzip, so the compression layer is active for non-SSE responses.
    let (status, headers, _bytes) = request_extra(
        &app,
        Method::GET,
        "/api/health",
        &[("accept-encoding", "gzip")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_ENCODING).unwrap(),
        "gzip",
        "health must be gzipped: {headers:?}"
    );

    // Without the accept-encoding header there is no compression.
    let (status, headers, _bytes) =
        request_extra(&app, Method::GET, "/api/health", &[], Vec::new()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !headers.contains_key(&header::CONTENT_ENCODING),
        "no accept-encoding: {headers:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn create_book_multipart_with_large_png_over_2mib() {
    let root = unique_temp("multipart-large");
    let cfg = test_config(&root);
    let (app, _store) = make_app(&cfg);

    let png = noise_png_bytes();
    let body = build_multipart(&[
        ("title", None, b"Large Upload".to_vec()),
        ("files", Some("big.png"), png.clone()),
    ]);
    let (status, _headers, bytes) = request_extra(
        &app,
        Method::POST,
        "/api/books",
        &[(
            "content-type",
            "multipart/form-data; boundary=translate-jap-test-boundary",
        )],
        body,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "multipart status: {status} body: {}",
        String::from_utf8_lossy(&bytes)
    );
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["title"], "Large Upload");
    assert_eq!(value["page_count"], 1);
    let book_id = value["id"].as_str().unwrap().to_string();

    // The uploaded (>2 MiB) PNG was stored byte-for-byte.
    let (status, _headers, detail_bytes) =
        request(&app, Method::GET, &format!("/api/books/{book_id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&detail_bytes).unwrap();
    let pages = detail["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 1);
    let page_id = pages[0]["id"].as_str().unwrap().to_string();
    let (status, headers, image_bytes) = request(
        &app,
        Method::GET,
        &format!("/api/pages/{page_id}/image/original"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE].to_str().unwrap(), "image/png");
    assert_eq!(image_bytes, png, "original bytes must be unchanged");

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn rerender_and_retranslate_http_boundaries() {
    let root = unique_temp("rerender");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    // Book + page whose image file does not exist on disk.
    let book = store.create_book("R", None).unwrap();
    let page = store
        .insert_page_parts(&book.id, 0, "books/r/pages/000.png", 10, 10)
        .unwrap();

    // rerender on an unknown page -> 404.
    let (status, err) = request_json(
        &app,
        Method::POST,
        "/api/pages/no-such/rerender",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "err: {err}");
    assert!(err["error"].as_str().is_some());

    // retranslate on an unknown page -> 404.
    let (status, err) = request_json(
        &app,
        Method::POST,
        "/api/pages/no-such/retranslate",
        Some(json!({"region_id": "x"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "err: {err}");

    // retranslate with a region_id that does not belong to the page ->
    // 400 {"error": ...} and the page status stays unchanged.
    let (status, err) = request_json(
        &app,
        Method::POST,
        &format!("/api/pages/{}/retranslate", page.id),
        Some(json!({"region_id": "bogus"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "err: {err}");
    assert!(err["error"].as_str().is_some(), "error shape: {err}");
    let detail = store.get_page_detail(&page.id).unwrap();
    assert_eq!(
        detail.page.status,
        PageStatus::Pending,
        "invalid region must not fail the page"
    );

    // retranslate with a real region that has no OCR text yet ->
    // 400 {"error": ...} and the page status stays unchanged.
    let regions = store
        .upsert_regions(
            &page.id,
            &[NewRegion::new(
                0,
                BBox::new(0.0, 0.0, 5.0, 5.0),
                RegionClass::Speech,
            )],
        )
        .unwrap();
    let region_id = regions[0].id.clone();
    let (status, err) = request_json(
        &app,
        Method::POST,
        &format!("/api/pages/{}/retranslate", page.id),
        Some(json!({"region_id": region_id})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "err: {err}");
    assert!(err["error"].as_str().is_some(), "error shape: {err}");
    let detail = store.get_page_detail(&page.id).unwrap();
    assert_eq!(
        detail.page.status,
        PageStatus::Pending,
        "no OCR text yet must not fail the page"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn export_cbz_markdown_html_and_download_paths() {
    let root = unique_temp("export-formats");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    let book = store.create_book("Export Formats", None).unwrap();
    let page = store
        .insert_page_parts(&book.id, 0, "books/x/pages/000.png", 50, 50)
        .unwrap();
    let regions = store
        .upsert_regions(
            &page.id,
            &[NewRegion::new(
                0,
                BBox::new(0.0, 0.0, 10.0, 10.0),
                RegionClass::Speech,
            )],
        )
        .unwrap();
    store
        .update_region(
            &regions[0].id,
            &translate_jap_server::store::RegionPatch {
                jp: Some(Some("こんにちは".into())),
                ko: Some(Some("안녕하세요".into())),
                ..Default::default()
            },
        )
        .unwrap();
    // Pretend a rendered (translated + thumb) output exists for the page.
    let translated_abs = cfg.resolve_data_path("books/x/translated/000.webp");
    let thumb_abs = cfg.resolve_data_path("books/x/thumbs/000.webp");
    std::fs::create_dir_all(translated_abs.parent().unwrap()).unwrap();
    std::fs::create_dir_all(thumb_abs.parent().unwrap()).unwrap();
    std::fs::write(&translated_abs, b"webp-bytes").unwrap();
    std::fs::write(&thumb_abs, b"thumb-bytes").unwrap();
    store
        .update_page_rendered(
            &page.id,
            "books/x/translated/000.webp",
            "books/x/thumbs/000.webp",
        )
        .unwrap();

    // cbz
    let (status, exported) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/export", book.id),
        Some(json!({"format": "cbz"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {exported}");
    let url = exported["url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("/api/exports/{}/translated.cbz", book.id));
    let (status, headers, bytes) = request(&app, Method::GET, &url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .contains("zip"));
    assert_eq!(&bytes[..4], b"PK\x03\x04", "cbz must be a zip archive");
    // Path traversal is rejected for exports.
    let (status, _headers, _bytes) = request(
        &app,
        Method::GET,
        &format!("/api/exports/{}/../translation.md", book.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "traversal must be rejected");

    // markdown
    let (status, exported) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/export", book.id),
        Some(json!({"format": "markdown"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {exported}");
    let url = exported["url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("/api/exports/{}/translation.md", book.id));
    let (status, headers, bytes) = request(&app, Method::GET, &url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("markdown"),
        "markdown content type: {headers:?}"
    );
    let md = String::from_utf8_lossy(&bytes);
    assert!(md.contains("Export Formats"), "md: {md}");
    assert!(md.contains("안녕하세요"), "md: {md}");

    // html
    let (status, exported) = request_json(
        &app,
        Method::POST,
        &format!("/api/books/{}/export", book.id),
        Some(json!({"format": "html"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body: {exported}");
    let url = exported["url"].as_str().unwrap().to_string();
    assert_eq!(url, format!("/api/exports/{}/translation.html", book.id));
    let (status, headers, bytes) = request(&app, Method::GET, &url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .contains("html"));
    let html = String::from_utf8_lossy(&bytes);
    assert!(html.contains("안녕하세요"), "html: {html}");

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn page_image_kinds_content_types() {
    let root = unique_temp("image-kinds");
    let cfg = test_config(&root);
    let (app, store) = make_app(&cfg);

    let book = store.create_book("Kinds", None).unwrap();
    let page = store
        .insert_page_parts(&book.id, 0, "books/k/pages/000.png", 10, 10)
        .unwrap();
    let orig_abs = cfg.resolve_data_path("books/k/pages/000.png");
    std::fs::create_dir_all(orig_abs.parent().unwrap()).unwrap();
    let png = png_bytes(10, 10);
    std::fs::write(&orig_abs, &png).unwrap();
    let translated_abs = cfg.resolve_data_path("books/k/translated/000.webp");
    let thumb_abs = cfg.resolve_data_path("books/k/thumbs/000.webp");
    std::fs::create_dir_all(translated_abs.parent().unwrap()).unwrap();
    std::fs::create_dir_all(thumb_abs.parent().unwrap()).unwrap();
    std::fs::write(&translated_abs, b"webp").unwrap();
    std::fs::write(&thumb_abs, b"thumb").unwrap();
    store
        .update_page_rendered(
            &page.id,
            "books/k/translated/000.webp",
            "books/k/thumbs/000.webp",
        )
        .unwrap();

    // original -> image/png, byte-identical.
    let (status, headers, bytes) = request(
        &app,
        Method::GET,
        &format!("/api/pages/{}/image/original", page.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE].to_str().unwrap(), "image/png");
    assert_eq!(bytes, png);

    // translated -> image/webp.
    let (status, headers, _bytes) = request(
        &app,
        Method::GET,
        &format!("/api/pages/{}/image/translated", page.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_TYPE].to_str().unwrap(),
        "image/webp"
    );

    // thumb -> image/webp.
    let (status, headers, _bytes) = request(
        &app,
        Method::GET,
        &format!("/api/pages/{}/image/thumb", page.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_TYPE].to_str().unwrap(),
        "image/webp"
    );

    // Unknown page -> 404.
    let (status, _headers, _bytes) = request(
        &app,
        Method::GET,
        "/api/pages/no-such-page/image/original",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn live_job_cancel_emits_job_cancelled_status_and_sse_event() {
    let root = unique_temp("job-cancel");
    let cfg = test_config(&root);
    let (app, store, jobs) = make_app_full(&cfg);

    let book = store.create_book("Cancel Me", None).unwrap();
    // One page; the job is cancelled before any page work starts.
    store
        .insert_page_parts(&book.id, 0, "books/c/pages/000.png", 10, 10)
        .unwrap();

    // Start a live job and cancel it before the spawned task can run.
    let job = jobs.start_translate(&book.id, 0, 0, false).unwrap();
    assert!(
        jobs.cancel(&job.id).unwrap(),
        "live job cancel must signal the task"
    );

    // Wait for the task to mirror the cancellation into the DB row.
    let mut cancelled_job: Option<Job> = None;
    for _ in 0..200 {
        let j = jobs.get(&job.id).unwrap();
        if matches!(j.status, JobStatus::Cancelled) {
            cancelled_job = Some(j);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let j = cancelled_job.expect("job reaches cancelled status");
    assert!(
        matches!(j.status, JobStatus::Cancelled),
        "job status: {:?}",
        j.status
    );

    // HTTP view of the cancelled job.
    let (status, body) =
        request_json(&app, Method::GET, &format!("/api/jobs/{}", job.id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "cancelled", "http job body: {body}");

    // SSE for the cancelled job exposes the terminal JobCancelled event.
    let collected = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        request(
            &app,
            Method::GET,
            &format!("/api/jobs/{}/events", job.id),
            None,
        ),
    )
    .await
    .expect("sse stream terminates");
    let (status, headers, bytes) = collected;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("text/event-stream"),
        "sse content type: {headers:?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("job.cancelled"), "sse terminal event: {text}");

    // cancel on the finished job is a no-op.
    let (status, body) = request_json(
        &app,
        Method::POST,
        &format!("/api/jobs/{}/cancel", job.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], true);

    let _ = std::fs::remove_dir_all(&root);
}
