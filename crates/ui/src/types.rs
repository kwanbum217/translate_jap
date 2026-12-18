//! JSON types mirroring `translate-jap-core` (`crates/core/src/types.rs`).
//!
//! Field names are snake_case exactly as serialized by the server.
//! `BBox` is a nested object `{x1,y1,x2,y2}` in `Region`; PATCH accepts
//! `bbox: [x1,y1,x2,y2]` (see CONTRACT 6.5) — this UI never sends a bbox
//! patch, it only renders the nested object.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Axis-aligned bounding box in original page pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct BBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl BBox {
    pub fn width(&self) -> f32 {
        (self.x2 - self.x1).max(0.0)
    }
    pub fn height(&self) -> f32 {
        (self.y2 - self.y1).max(0.0)
    }
}

/// Optional per-region styling (font size lives on `Region::font_size`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RegionStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A detected/edited text region with OCR text and Korean translation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: String,
    pub page_id: String,
    pub idx: i32,
    pub bbox: BBox,
    pub class: String,
    #[serde(default)]
    pub jp: Option<String>,
    #[serde(default)]
    pub ko: Option<String>,
    #[serde(default)]
    pub font_size: Option<f32>,
    #[serde(default)]
    pub style: RegionStyle,
    #[serde(default)]
    pub confidence: Option<f32>,
}

/// A page row. `status` is one of
/// `"pending" | "ocr_done" | "translated" | "rendered" | "failed"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    pub book_id: String,
    pub idx: i32,
    pub image_path: String,
    pub width: u32,
    pub height: u32,
    pub status: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub translated_path: Option<String>,
    #[serde(default)]
    pub thumb_path: Option<String>,
    pub updated_at: i64,
}

impl Page {
    /// True when a translated image exists on the server.
    pub fn has_translated(&self) -> bool {
        self.translated_path.is_some() || self.status == "rendered"
    }
}

/// Page plus all its regions (Page fields flattened, per core).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageDetail {
    #[serde(flatten)]
    pub page: Page,
    pub regions: Vec<Region>,
}

/// A book row enriched with aggregate counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub source_path: Option<String>,
    pub created_at: i64,
    #[serde(default)]
    pub page_count: usize,
    #[serde(default)]
    pub translated_count: usize,
    #[serde(default)]
    pub cover_page_id: Option<String>,
}

impl Book {
    pub fn progress_percent(&self) -> u32 {
        if self.page_count == 0 {
            0
        } else {
            ((self.translated_count * 100) / self.page_count).min(100) as u32
        }
    }
}

/// Book plus its pages (Book fields flattened, per core).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookDetail {
    #[serde(flatten)]
    pub book: Book,
    pub pages: Vec<Page>,
}

/// Glossary entry (Japanese source -> Korean target).
/// `scope` is `"global"` or a book id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossaryEntry {
    pub id: i64,
    pub src: String,
    pub dst: String,
    pub scope: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// A translation job row. `status` is one of
/// `"queued" | "running" | "done" | "failed" | "cancelled"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub book_id: String,
    pub from_idx: i32,
    pub to_idx: i32,
    pub status: String,
    pub created_at: i64,
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub done: usize,
    #[serde(default)]
    pub failed: usize,
    #[serde(default)]
    pub current_page: Option<i32>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub finished_at: Option<i64>,
}

impl Job {
    /// Overall completion percent from done+failed over total.
    pub fn progress_percent(&self) -> u32 {
        if self.total == 0 {
            0
        } else {
            (((self.done + self.failed) * 100) / self.total).min(100) as u32
        }
    }

    /// True for terminal statuses.
    pub fn is_terminal(&self) -> bool {
        matches!(self.status.as_str(), "done" | "failed" | "cancelled")
    }
}

/// Progress events emitted by jobs (JSON tag = `type`), mirroring core.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum JobEvent {
    #[serde(rename = "job.started")]
    JobStarted { job_id: String, total: usize },
    #[serde(rename = "page.started")]
    PageStarted { page: i32, page_id: String },
    #[serde(rename = "page.ocr")]
    PageOcr {
        page: i32,
        page_id: String,
        regions: usize,
        ms: u64,
    },
    #[serde(rename = "page.translated")]
    PageTranslated {
        page: i32,
        page_id: String,
        regions: usize,
        cache_hit: bool,
        ms: u64,
    },
    #[serde(rename = "page.rendered")]
    PageRendered {
        page: i32,
        page_id: String,
        ms: u64,
    },
    #[serde(rename = "page.failed")]
    PageFailed {
        page: i32,
        page_id: String,
        error: String,
    },
    #[serde(rename = "job.done")]
    JobDone {
        job_id: String,
        done: usize,
        failed: usize,
        ms: u64,
    },
    #[serde(rename = "job.cancelled")]
    JobCancelled { job_id: String },
    #[serde(rename = "job.failed")]
    JobFailed { job_id: String, error: String },
}

impl JobEvent {
    /// True for terminal job events.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobEvent::JobDone { .. } | JobEvent::JobCancelled { .. } | JobEvent::JobFailed { .. }
        )
    }

    /// Short human-readable one-line summary for the progress log.
    pub fn describe(&self) -> String {
        match self {
            JobEvent::JobStarted { total, .. } => format!("번역 작업 시작 (전체 {total}페이지)"),
            JobEvent::PageStarted { page, .. } => format!("{}페이지 처리 시작", page + 1),
            JobEvent::PageOcr { page, regions, ms, .. } => {
                format!("{}페이지 OCR 완료 · 영역 {regions}개 · {ms}ms", page + 1)
            }
            JobEvent::PageTranslated {
                page,
                regions,
                cache_hit,
                ms,
                ..
            } => format!(
                "{}페이지 번역 완료 · 영역 {regions}개{} · {ms}ms",
                page + 1,
                if *cache_hit { " · 캐시 히트" } else { "" }
            ),
            JobEvent::PageRendered { page, ms, .. } => {
                format!("{}페이지 렌더 완료 · {ms}ms", page + 1)
            }
            JobEvent::PageFailed { page, error, .. } => {
                format!("{}페이지 실패: {error}", page + 1)
            }
            JobEvent::JobDone { done, failed, ms, .. } => {
                format!("작업 완료 · 성공 {done} · 실패 {failed} · {ms}ms")
            }
            JobEvent::JobCancelled { .. } => "작업이 취소되었습니다".to_string(),
            JobEvent::JobFailed { error, .. } => format!("작업 실패: {error}"),
        }
    }
}

/// A failed page recorded from `page.failed` events (for retry buttons).
#[derive(Debug, Clone, PartialEq)]
pub struct FailedPage {
    pub page: i32,
    pub page_id: String,
    pub error: String,
}

/// `POST /api/books/{id}/translate` response.
#[derive(Debug, Clone, Deserialize)]
pub struct JobIdResponse {
    pub job_id: String,
}

/// `POST /api/books/{id}/export` response.
#[derive(Debug, Clone, Deserialize)]
pub struct ExportResponse {
    pub url: String,
    #[serde(default)]
    pub path: Option<String>,
}

/// JSON error body `{ "error": "..." }` used by the API.
#[derive(Debug, Clone, Deserialize)]
pub struct ApiErrorBody {
    pub error: String,
}

// ---------- request bodies ----------

/// `POST /api/books` with a server-side path.
#[derive(Debug, Clone, Serialize)]
pub struct CreateBookByPathRequest {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// `POST /api/books/{id}/translate` body. `from`/`to` are 0-based page idx.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TranslateRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force: Option<bool>,
}

/// `PATCH /api/regions/{id}` body.
#[derive(Debug, Clone, Serialize)]
pub struct PatchRegionRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ko: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<Option<f32>>,
}

/// `POST /api/pages/{id}/retranslate` body.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RetranslateRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force: Option<bool>,
}

/// `POST /api/books/{id}/export` body.
#[derive(Debug, Clone, Serialize)]
pub struct ExportRequest {
    pub format: String,
}

/// `POST /api/glossary` body.
#[derive(Debug, Clone, Serialize)]
pub struct CreateGlossaryRequest {
    pub src: String,
    pub dst: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(pages: usize, translated: usize) -> Book {
        Book {
            id: "b1".to_string(),
            title: "책".to_string(),
            source_path: None,
            created_at: 0,
            page_count: pages,
            translated_count: translated,
            cover_page_id: None,
        }
    }

    fn job(total: usize, done: usize, failed: usize, status: &str) -> Job {
        Job {
            id: "j1".to_string(),
            book_id: "b1".to_string(),
            from_idx: 0,
            to_idx: 0,
            status: status.to_string(),
            created_at: 0,
            total,
            done,
            failed,
            current_page: None,
            error: None,
            finished_at: None,
        }
    }

    fn page(status: &str, translated_path: Option<&str>) -> Page {
        Page {
            id: "p1".to_string(),
            book_id: "b1".to_string(),
            idx: 0,
            image_path: "pages/000.webp".to_string(),
            width: 100,
            height: 200,
            status: status.to_string(),
            error: None,
            translated_path: translated_path.map(|s| s.to_string()),
            thumb_path: None,
            updated_at: 0,
        }
    }

    #[test]
    fn bbox_size_clamps_negative_extent_to_zero() {
        let b = BBox { x1: 10.0, y1: 10.0, x2: 5.0, y2: 30.0 };
        assert_eq!(b.width(), 0.0);
        assert_eq!(b.height(), 20.0);
    }

    #[test]
    fn book_progress_percent_edges() {
        assert_eq!(book(0, 0).progress_percent(), 0);
        assert_eq!(book(3, 1).progress_percent(), 33);
        assert_eq!(book(4, 5).progress_percent(), 100);
        assert_eq!(book(4, 4).progress_percent(), 100);
    }

    #[test]
    fn job_progress_and_terminal_edges() {
        assert_eq!(job(0, 0, 0, "running").progress_percent(), 0);
        assert_eq!(job(4, 2, 1, "running").progress_percent(), 75);
        assert_eq!(job(2, 2, 1, "done").progress_percent(), 100);
        assert!(job(1, 1, 0, "done").is_terminal());
        assert!(job(1, 0, 1, "failed").is_terminal());
        assert!(job(1, 0, 0, "cancelled").is_terminal());
        assert!(!job(1, 0, 0, "running").is_terminal());
        assert!(!job(1, 0, 0, "queued").is_terminal());
    }

    #[test]
    fn page_has_translated_variants() {
        assert!(!page("pending", None).has_translated());
        assert!(page("pending", Some("translated/000.webp")).has_translated());
        assert!(page("rendered", None).has_translated());
        assert!(!page("failed", None).has_translated());
    }

    #[test]
    fn page_detail_flatten_deserialize() {
        let json = r#"{
            "id":"p1","book_id":"b1","idx":2,"image_path":"pages/002.webp",
            "width":1000,"height":2000,"status":"rendered","error":null,
            "translated_path":"translated/002.webp","thumb_path":"thumbs/002.webp",
            "updated_at":42,
            "regions":[{
                "id":"r1","page_id":"p1","idx":0,
                "bbox":{"x1":10.0,"y1":20.0,"x2":110.0,"y2":220.0},
                "class":"speech","jp":"こんにちは","ko":"안녕","font_size":32.5,
                "style":{},"confidence":0.9
            }]
        }"#;
        let d: PageDetail = serde_json::from_str(json).expect("PageDetail must parse");
        assert_eq!(d.page.id, "p1");
        assert_eq!(d.page.idx, 2);
        assert_eq!(d.regions.len(), 1);
        assert_eq!(d.regions[0].bbox.x2, 110.0);
        assert_eq!(d.regions[0].bbox.width(), 100.0);
        assert_eq!(d.regions[0].jp.as_deref(), Some("こんにちは"));
        assert_eq!(d.regions[0].ko.as_deref(), Some("안녕"));
    }

    #[test]
    fn book_detail_flatten_deserialize() {
        let json = r#"{
            "id":"b1","title":"책","source_path":null,"created_at":7,
            "page_count":2,"translated_count":1,"cover_page_id":"p1",
            "pages":[]
        }"#;
        let d: BookDetail = serde_json::from_str(json).expect("BookDetail must parse");
        assert_eq!(d.book.title, "책");
        assert_eq!(d.book.cover_page_id.as_deref(), Some("p1"));
        assert!(d.pages.is_empty());
    }

    #[test]
    fn job_event_parses_all_type_tags() {
        let cases: Vec<(&str, bool)> = vec![
            (r#"{"type":"job.started","job_id":"j","total":3}"#, false),
            (r#"{"type":"page.started","page":0,"page_id":"p"}"#, false),
            (
                r#"{"type":"page.ocr","page":1,"page_id":"p","regions":2,"ms":5}"#,
                false,
            ),
            (
                r#"{"type":"page.translated","page":1,"page_id":"p","regions":2,"cache_hit":true,"ms":9}"#,
                false,
            ),
            (
                r#"{"type":"page.rendered","page":2,"page_id":"p","ms":7}"#,
                false,
            ),
            (
                r#"{"type":"page.failed","page":3,"page_id":"p","error":"boom"}"#,
                false,
            ),
            (
                r#"{"type":"job.done","job_id":"j","done":2,"failed":1,"ms":100}"#,
                true,
            ),
            (r#"{"type":"job.cancelled","job_id":"j"}"#, true),
            (r#"{"type":"job.failed","job_id":"j","error":"bad"}"#, true),
        ];
        for (json, terminal) in cases {
            let e: JobEvent = serde_json::from_str(json).expect("JobEvent must parse");
            assert_eq!(e.is_terminal(), terminal, "json={json}");
        }
    }

    #[test]
    fn job_event_serialize_uses_type_tag() {
        let e = JobEvent::PageRendered { page: 4, page_id: "p".to_string(), ms: 12 };
        let s = serde_json::to_string(&e).expect("serialize");
        assert!(s.contains(r#""type":"page.rendered""#), "got {s}");
        assert!(e.describe().contains("5페이지"), "got {}", e.describe());
    }

    #[test]
    fn patch_region_request_omits_unchanged_font_size() {
        let req = PatchRegionRequest { ko: None, font_size: None };
        let v = serde_json::to_value(&req).expect("serialize");
        assert_eq!(v, serde_json::json!({}));
    }

    #[test]
    fn patch_region_request_serializes_automatic_font_size_as_null() {
        let req = PatchRegionRequest { ko: Some("안녕".to_string()), font_size: Some(None) };
        let v = serde_json::to_value(&req).expect("serialize");
        assert_eq!(v, serde_json::json!({"ko": "안녕", "font_size": null}));
    }

    #[test]
    fn patch_region_request_serializes_numeric_font_size() {
        let req = PatchRegionRequest { ko: None, font_size: Some(Some(32.5)) };
        let v = serde_json::to_value(&req).expect("serialize");
        assert_eq!(v, serde_json::json!({"font_size": 32.5}));
    }

    #[test]
    fn translate_request_zero_based_and_empty() {
        let req = TranslateRequest { from: Some(0), to: Some(0), force: Some(true) };
        let v = serde_json::to_value(&req).expect("serialize");
        assert_eq!(v["from"], 0);
        assert_eq!(v["to"], 0);
        assert_eq!(v["force"], true);
        let empty = serde_json::to_value(TranslateRequest::default()).expect("serialize");
        assert_eq!(empty, serde_json::json!({}));
    }

    #[test]
    fn region_style_keeps_extra_keys() {
        let style: RegionStyle =
            serde_json::from_str(r##"{"bold":true,"color":"#000000","custom":1}"##)
                .expect("RegionStyle must parse");
        assert_eq!(style.bold, Some(true));
        assert_eq!(style.extra.get("custom"), Some(&serde_json::json!(1)));
    }
}
