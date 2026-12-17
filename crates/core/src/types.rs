//! Domain types shared across the workspace and the HTTP API.
//!
//! Coordinate convention: every [`BBox`] is in **pixels of the original page image**
//! (f32, top-left origin). `idx` fields are **0-based** for pages and regions.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::str::FromStr;

use crate::error::CoreError;

/// Identifier string (UUID v4 by convention).
pub type Id = String;

/// Axis-aligned bounding box in original page pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct BBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl BBox {
    /// Create a normalized box (x1 <= x2, y1 <= y2).
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self {
            x1: x1.min(x2),
            y1: y1.min(y2),
            x2: x1.max(x2),
            y2: y1.max(y2),
        }
    }

    /// Create from top-left origin plus width/height.
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(x, y, x + w, y + h)
    }

    pub fn width(&self) -> f32 {
        (self.x2 - self.x1).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.y2 - self.y1).max(0.0)
    }

    pub fn center(&self) -> (f32, f32) {
        ((self.x1 + self.x2) * 0.5, (self.y1 + self.y2) * 0.5)
    }

    pub fn area(&self) -> f32 {
        self.width() * self.height()
    }

    pub fn is_empty(&self) -> bool {
        self.width() <= 0.0 || self.height() <= 0.0
    }

    /// Clamp the box into `[0, width] x [0, height]`, keeping it normalized.
    pub fn clamp(&self, width: f32, height: f32) -> Self {
        Self::new(
            self.x1.clamp(0.0, width),
            self.y1.clamp(0.0, height),
            self.x2.clamp(0.0, width),
            self.y2.clamp(0.0, height),
        )
    }

    /// Expand the box by `px` on every side and clamp to the image bounds.
    pub fn pad(&self, px: f32, width: f32, height: f32) -> Self {
        let p = BBox {
            x1: self.x1 - px,
            y1: self.y1 - px,
            x2: self.x2 + px,
            y2: self.y2 + px,
        };
        p.clamp(width, height)
    }

    /// True when the two boxes overlap with positive area.
    pub fn intersects(&self, other: &Self) -> bool {
        self.x1 < other.x2 && other.x1 < self.x2 && self.y1 < other.y2 && other.y1 < self.y2
    }

    /// Area of the intersection (0 when disjoint).
    pub fn intersection_area(&self, other: &Self) -> f32 {
        let w = (self.x2.min(other.x2) - self.x1.max(other.x1)).max(0.0);
        let h = (self.y2.min(other.y2) - self.y1.max(other.y1)).max(0.0);
        w * h
    }

    /// Smallest box containing both boxes.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
            x2: self.x2.max(other.x2),
            y2: self.y2.max(other.y2),
        }
    }

    pub fn to_array(&self) -> [f32; 4] {
        [self.x1, self.y1, self.x2, self.y2]
    }

    pub fn from_array(a: [f32; 4]) -> Self {
        Self::new(a[0], a[1], a[2], a[3])
    }
}

/// Semantic class of a text region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RegionClass {
    #[default]
    Speech,
    Narration,
    Sfx,
    Other,
}

impl RegionClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            RegionClass::Speech => "speech",
            RegionClass::Narration => "narration",
            RegionClass::Sfx => "sfx",
            RegionClass::Other => "other",
        }
    }
}

impl FromStr for RegionClass {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "speech" => Ok(RegionClass::Speech),
            "narration" => Ok(RegionClass::Narration),
            "sfx" => Ok(RegionClass::Sfx),
            "other" => Ok(RegionClass::Other),
            other => Err(CoreError::InvalidEnum {
                kind: "region class",
                value: other.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for RegionClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Processing state of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    #[default]
    Pending,
    OcrDone,
    Translated,
    Rendered,
    Failed,
}

impl PageStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            PageStatus::Pending => "pending",
            PageStatus::OcrDone => "ocr_done",
            PageStatus::Translated => "translated",
            PageStatus::Rendered => "rendered",
            PageStatus::Failed => "failed",
        }
    }
}

impl FromStr for PageStatus {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "pending" => Ok(PageStatus::Pending),
            "ocr_done" => Ok(PageStatus::OcrDone),
            "translated" => Ok(PageStatus::Translated),
            "rendered" => Ok(PageStatus::Rendered),
            "failed" => Ok(PageStatus::Failed),
            other => Err(CoreError::InvalidEnum {
                kind: "page status",
                value: other.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for PageStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Processing state of a translation job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    #[default]
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Done => "done",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
        }
    }
}

impl FromStr for JobStatus {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "queued" => Ok(JobStatus::Queued),
            "running" => Ok(JobStatus::Running),
            "done" => Ok(JobStatus::Done),
            "failed" => Ok(JobStatus::Failed),
            "cancelled" => Ok(JobStatus::Cancelled),
            other => Err(CoreError::InvalidEnum {
                kind: "job status",
                value: other.to_string(),
            }),
        }
    }
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Optional per-region styling (font size lives on [`Region::font_size`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RegionStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// A detected/edited text region with OCR text and Korean translation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: Id,
    pub page_id: Id,
    pub idx: i32,
    pub bbox: BBox,
    pub class: RegionClass,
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

/// A page row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub id: Id,
    pub book_id: Id,
    pub idx: i32,
    pub image_path: String,
    pub width: u32,
    pub height: u32,
    pub status: PageStatus,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub translated_path: Option<String>,
    #[serde(default)]
    pub thumb_path: Option<String>,
    pub updated_at: i64,
}

/// Page plus all its regions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageDetail {
    #[serde(flatten)]
    pub page: Page,
    pub regions: Vec<Region>,
}

/// A book row enriched with aggregate counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub source_path: Option<String>,
    pub created_at: i64,
    #[serde(default)]
    pub page_count: usize,
    #[serde(default)]
    pub translated_count: usize,
    #[serde(default)]
    pub cover_page_id: Option<Id>,
}

/// Book plus its pages (without regions).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookDetail {
    #[serde(flatten)]
    pub book: Book,
    pub pages: Vec<Page>,
}

/// Glossary entry (Japanese source -> Korean target). `scope` is `"global"` or a book id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossaryEntry {
    pub id: i64,
    pub src: String,
    pub dst: String,
    pub scope: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// A translation job row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: Id,
    pub book_id: Id,
    pub from_idx: i32,
    pub to_idx: i32,
    pub status: JobStatus,
    pub created_at: i64,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    #[serde(default)]
    pub current_page: Option<i32>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub finished_at: Option<i64>,
}

/// Per-stage timings in milliseconds for a single page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Timings {
    pub decode_ms: u64,
    pub detect_ms: u64,
    pub ocr_ms: u64,
    pub translate_ms: u64,
    pub inpaint_ms: u64,
    pub typeset_ms: u64,
    pub total_ms: u64,
}

/// Progress events emitted by jobs (JSON tag = `type`).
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
    /// Event name used for SSE `event:` lines and for the `type` field.
    pub fn event_type(&self) -> &'static str {
        match self {
            JobEvent::JobStarted { .. } => "job.started",
            JobEvent::PageStarted { .. } => "page.started",
            JobEvent::PageOcr { .. } => "page.ocr",
            JobEvent::PageTranslated { .. } => "page.translated",
            JobEvent::PageRendered { .. } => "page.rendered",
            JobEvent::PageFailed { .. } => "page.failed",
            JobEvent::JobDone { .. } => "job.done",
            JobEvent::JobCancelled { .. } => "job.cancelled",
            JobEvent::JobFailed { .. } => "job.failed",
        }
    }

    /// True for terminal job events.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobEvent::JobDone { .. } | JobEvent::JobCancelled { .. } | JobEvent::JobFailed { .. }
        )
    }
}
