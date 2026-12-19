//! SQLite persistence (`data/app.db`) for books, pages, regions, glossary,
//! jobs and the key/value cache.
//!
//! [`Store`] wraps `Arc<std::sync::Mutex<rusqlite::Connection>>` and is cheap
//! to clone. Every method takes the lock only for the duration of one query
//! (never across an `.await`), and a poisoned lock is recovered rather than
//! propagated so one panicking caller cannot wedge the whole server.

use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension, Row};
use translate_jap_core::{
    new_id, now_unix, BBox, Book, BookDetail, GlossaryEntry, Job, JobStatus, Page, PageDetail,
    PageStatus, Region, RegionClass, RegionStyle,
};

use crate::{Error, Result};

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS books(
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    source_path TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS pages(
    id TEXT PRIMARY KEY,
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    image_path TEXT NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    error TEXT,
    translated_path TEXT,
    thumb_path TEXT,
    updated_at INTEGER NOT NULL,
    UNIQUE(book_id, idx)
);
CREATE TABLE IF NOT EXISTS regions(
    id TEXT PRIMARY KEY,
    page_id TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    x1 REAL NOT NULL,
    y1 REAL NOT NULL,
    x2 REAL NOT NULL,
    y2 REAL NOT NULL,
    class TEXT NOT NULL DEFAULT 'speech',
    jp TEXT,
    ko TEXT,
    font_size REAL,
    style_json TEXT,
    confidence REAL,
    UNIQUE(page_id, idx)
);
CREATE TABLE IF NOT EXISTS glossary(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    src TEXT NOT NULL,
    dst TEXT NOT NULL,
    scope TEXT NOT NULL DEFAULT 'global',
    note TEXT
);
CREATE TABLE IF NOT EXISTS jobs(
    id TEXT PRIMARY KEY,
    book_id TEXT NOT NULL,
    from_idx INTEGER NOT NULL,
    to_idx INTEGER NOT NULL,
    status TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    total INTEGER NOT NULL DEFAULT 0,
    done INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    current_page INTEGER,
    error TEXT,
    finished_at INTEGER
);
CREATE TABLE IF NOT EXISTS cache(
    k TEXT PRIMARY KEY,
    v TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
";

/// Page columns in canonical order.
const PAGE_COLS: &str =
    "id, book_id, idx, image_path, width, height, status, error, translated_path, thumb_path, updated_at";
/// Book columns plus aggregate counts appended in queries.
const BOOK_COLS: &str = "id, title, source_path, created_at";
const REGION_COLS: &str =
    "id, page_id, idx, x1, y1, x2, y2, class, jp, ko, font_size, style_json, confidence";
const JOB_COLS: &str =
    "id, book_id, from_idx, to_idx, status, created_at, total, done, failed, current_page, error, finished_at";

/// SQLite-backed store. Clone is cheap (`Arc` inside).
#[derive(Debug, Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

/// A new page row to insert.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPage {
    /// Owning book id.
    pub book_id: String,
    /// 0-based page index within the book.
    pub idx: i32,
    /// Page image path relative to `data_dir`.
    pub image_path: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
}

impl NewPage {
    /// Build a new page row.
    pub fn new(
        book_id: impl Into<String>,
        idx: i32,
        image_path: impl Into<String>,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            book_id: book_id.into(),
            idx,
            image_path: image_path.into(),
            width,
            height,
        }
    }
}

/// A region supplied to [`Store::upsert_regions`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewRegion {
    /// 0-based region index within the page.
    pub idx: i32,
    /// Bounding box in original page pixels.
    pub bbox: BBox,
    /// Semantic class.
    pub class: RegionClass,
    /// OCR text, when already known.
    pub jp: Option<String>,
    /// Korean translation, when already known.
    pub ko: Option<String>,
    /// Explicit font size override.
    pub font_size: Option<f32>,
    /// Style overrides (empty means "keep existing on update").
    pub style: RegionStyle,
    /// Detector confidence.
    pub confidence: Option<f32>,
}

impl NewRegion {
    /// Build a detection-only region (no jp/ko yet).
    pub fn new(idx: i32, bbox: BBox, class: RegionClass) -> Self {
        Self {
            idx,
            bbox,
            class,
            jp: None,
            ko: None,
            font_size: None,
            style: RegionStyle::default(),
            confidence: None,
        }
    }

    /// Build a detection region with confidence.
    pub fn with_confidence(idx: i32, bbox: BBox, class: RegionClass, confidence: f32) -> Self {
        Self {
            confidence: Some(confidence),
            ..Self::new(idx, bbox, class)
        }
    }
}

/// Partial patch for [`Store::update_region`].
///
/// `ko`/`font_size`/`jp` are double options: outer `None` leaves the column
/// unchanged, `Some(None)` clears it, `Some(Some(v))` sets it. `bbox`,
/// `style` and `class` are only replaced when `Some`. `confidence` follows
/// the double-option convention as well.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RegionPatch {
    /// New Korean translation (double option).
    pub ko: Option<Option<String>>,
    /// New font size override (double option).
    pub font_size: Option<Option<f32>>,
    /// New Japanese OCR text (double option).
    pub jp: Option<Option<String>>,
    /// New bounding box, when provided.
    pub bbox: Option<BBox>,
    /// New style, when provided.
    pub style: Option<RegionStyle>,
    /// New class, when provided.
    pub class: Option<RegionClass>,
    /// New detector confidence (double option).
    pub confidence: Option<Option<f32>>,
}

/// Partial patch for [`Store::update_job`]; see [`RegionPatch`] for the
/// double-option convention.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JobUpdate {
    /// New status.
    pub status: Option<JobStatus>,
    /// New total page count.
    pub total: Option<usize>,
    /// New completed page count.
    pub done: Option<usize>,
    /// New failed page count.
    pub failed: Option<usize>,
    /// New current page index (double option).
    pub current_page: Option<Option<i32>>,
    /// New error message (double option).
    pub error: Option<Option<String>>,
    /// New finish timestamp (double option).
    pub finished_at: Option<Option<i64>>,
}

fn page_from_row(row: &Row<'_>) -> rusqlite::Result<Page> {
    let status_s: String = row.get(6)?;
    Ok(Page {
        id: row.get(0)?,
        book_id: row.get(1)?,
        idx: row.get(2)?,
        image_path: row.get(3)?,
        width: row.get::<_, i64>(4)? as u32,
        height: row.get::<_, i64>(5)? as u32,
        status: PageStatus::from_str(&status_s).unwrap_or_default(),
        error: row.get(7)?,
        translated_path: row.get(8)?,
        thumb_path: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

/// Book row where columns 4..7 are (page_count, translated_count, cover_page_id).
fn book_from_row(row: &Row<'_>) -> rusqlite::Result<Book> {
    Ok(Book {
        id: row.get(0)?,
        title: row.get(1)?,
        source_path: row.get(2)?,
        created_at: row.get(3)?,
        page_count: row.get::<_, i64>(4).unwrap_or(0) as usize,
        translated_count: row.get::<_, i64>(5).unwrap_or(0) as usize,
        cover_page_id: row.get(6).unwrap_or(None),
    })
}

fn region_from_row(row: &Row<'_>) -> rusqlite::Result<Region> {
    let class_s: String = row.get(7)?;
    let style_json: Option<String> = row.get(11)?;
    let style = match &style_json {
        Some(s) if !s.trim().is_empty() => {
            serde_json::from_str::<RegionStyle>(s).unwrap_or_default()
        }
        _ => RegionStyle::default(),
    };
    Ok(Region {
        id: row.get(0)?,
        page_id: row.get(1)?,
        idx: row.get(2)?,
        bbox: BBox::new(
            row.get::<_, f64>(3)? as f32,
            row.get::<_, f64>(4)? as f32,
            row.get::<_, f64>(5)? as f32,
            row.get::<_, f64>(6)? as f32,
        ),
        class: RegionClass::from_str(&class_s).unwrap_or_default(),
        jp: row.get(8)?,
        ko: row.get(9)?,
        font_size: row.get::<_, Option<f64>>(10)?.map(|v| v as f32),
        style,
        confidence: row.get::<_, Option<f64>>(12)?.map(|v| v as f32),
    })
}

fn job_from_row(row: &Row<'_>) -> rusqlite::Result<Job> {
    let status_s: String = row.get(4)?;
    Ok(Job {
        id: row.get(0)?,
        book_id: row.get(1)?,
        from_idx: row.get(2)?,
        to_idx: row.get(3)?,
        status: JobStatus::from_str(&status_s).unwrap_or_default(),
        created_at: row.get(5)?,
        total: row.get::<_, i64>(6).unwrap_or(0) as usize,
        done: row.get::<_, i64>(7).unwrap_or(0) as usize,
        failed: row.get::<_, i64>(8).unwrap_or(0) as usize,
        current_page: row.get(9)?,
        error: row.get(10)?,
        finished_at: row.get(11)?,
    })
}

fn glossary_from_row(row: &Row<'_>) -> rusqlite::Result<GlossaryEntry> {
    Ok(GlossaryEntry {
        id: row.get(0)?,
        src: row.get(1)?,
        dst: row.get(2)?,
        scope: row.get(3)?,
        note: row.get(4)?,
    })
}

fn book_select() -> String {
    format!(
        "SELECT {BOOK_COLS}, \
         (SELECT COUNT(*) FROM pages WHERE pages.book_id = books.id), \
         (SELECT COUNT(*) FROM pages WHERE pages.book_id = books.id AND pages.status IN ('rendered','translated')), \
         (SELECT id FROM pages WHERE pages.book_id = books.id ORDER BY idx ASC LIMIT 1) \
         FROM books"
    )
}

impl Store {
    /// Open (and create/migrate) the database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(db_path)?;
        Self::init(conn)
    }

    /// Open an isolated in-memory database (used by tests).
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // Recover from poisoning: the connection itself stays usable.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // -- Books ------------------------------------------------------------

    /// Create a book and return it (aggregates zeroed).
    pub fn create_book(&self, title: &str, source_path: Option<String>) -> Result<Book> {
        let title = if title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            title.to_string()
        };
        let id = new_id();
        let created_at = now_unix();
        self.lock().execute(
            "INSERT INTO books(id, title, source_path, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, source_path, created_at],
        )?;
        Ok(Book {
            id,
            title,
            source_path,
            created_at,
            page_count: 0,
            translated_count: 0,
            cover_page_id: None,
        })
    }

    /// List all books (newest first) with aggregate counts.
    pub fn list_books(&self) -> Result<Vec<Book>> {
        let sql = format!("{} ORDER BY created_at DESC, id ASC", book_select());
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], book_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch one book with aggregate counts.
    pub fn get_book(&self, id: &str) -> Result<Book> {
        let sql = format!("{} WHERE books.id = ?1", book_select());
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row(params![id], book_from_row)
            .optional()?
            .ok_or_else(|| Error::not_found(format!("book {id}")))
    }

    /// Books created from exactly `source_path` (newest first, same order as
    /// [`Store::list_books`]), with aggregate counts.
    pub fn list_books_by_source_path(&self, source_path: &str) -> Result<Vec<Book>> {
        let sql = format!(
            "{} WHERE books.source_path = ?1 ORDER BY created_at DESC, id ASC",
            book_select()
        );
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![source_path], book_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch a book together with its pages (ordered by idx).
    pub fn get_book_detail(&self, id: &str) -> Result<BookDetail> {
        let book = self.get_book(id)?;
        let pages = self.list_pages(id)?;
        Ok(BookDetail { book, pages })
    }

    /// Delete a book (pages/regions cascade). Returns whether a row existed.
    pub fn delete_book(&self, id: &str) -> Result<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM books WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // -- Pages ------------------------------------------------------------

    /// Insert a page from a [`NewPage`] row.
    pub fn insert_page(&self, new_page: &NewPage) -> Result<Page> {
        let id = new_id();
        let now = now_unix();
        self.lock().execute(
            "INSERT INTO pages(id, book_id, idx, image_path, width, height, status, error, translated_path, thumb_path, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', NULL, NULL, NULL, ?7)",
            params![
                id,
                new_page.book_id,
                new_page.idx,
                new_page.image_path,
                new_page.width as i64,
                new_page.height as i64,
                now
            ],
        )?;
        self.get_page(&id)
    }

    /// Convenience: insert a page from loose parts.
    pub fn insert_page_parts(
        &self,
        book_id: &str,
        idx: i32,
        image_path: &str,
        width: u32,
        height: u32,
    ) -> Result<Page> {
        self.insert_page(&NewPage::new(book_id, idx, image_path, width, height))
    }

    /// Fetch one page by id.
    pub fn get_page(&self, id: &str) -> Result<Page> {
        let sql = format!("SELECT {PAGE_COLS} FROM pages WHERE id = ?1");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row(params![id], page_from_row)
            .optional()?
            .ok_or_else(|| Error::not_found(format!("page {id}")))
    }

    /// Fetch the page of `book_id` at `idx`, if any.
    pub fn get_page_by_idx(&self, book_id: &str, idx: i32) -> Result<Option<Page>> {
        let sql = format!("SELECT {PAGE_COLS} FROM pages WHERE book_id = ?1 AND idx = ?2");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        Ok(stmt
            .query_row(params![book_id, idx], page_from_row)
            .optional()?)
    }

    /// List a book's pages ordered by idx.
    pub fn list_pages(&self, book_id: &str) -> Result<Vec<Page>> {
        let sql = format!("SELECT {PAGE_COLS} FROM pages WHERE book_id = ?1 ORDER BY idx ASC");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![book_id], page_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch a page together with its regions (ordered by region idx).
    pub fn get_page_detail(&self, page_id: &str) -> Result<PageDetail> {
        let page = self.get_page(page_id)?;
        let regions = self.list_regions(page_id)?;
        Ok(PageDetail { page, regions })
    }

    /// Set a page's status (and clear its error unless `error` is `Some`).
    pub fn update_page_status(
        &self,
        page_id: &str,
        status: PageStatus,
        error: Option<String>,
    ) -> Result<Page> {
        self.lock().execute(
            "UPDATE pages SET status = ?1, error = ?2, updated_at = ?3 WHERE id = ?4",
            params![status.as_str(), error, now_unix(), page_id],
        )?;
        self.get_page(page_id)
    }

    /// Mark a page failed with an error message.
    pub fn set_page_failed(&self, page_id: &str, error: &str) -> Result<Page> {
        self.update_page_status(page_id, PageStatus::Failed, Some(error.to_string()))
    }

    /// Mark a page rendered and record its translated/thumbnail paths.
    pub fn update_page_rendered(
        &self,
        page_id: &str,
        translated_path: &str,
        thumb_path: &str,
    ) -> Result<Page> {
        self.lock().execute(
            "UPDATE pages SET status = 'rendered', error = NULL, translated_path = ?1, thumb_path = ?2, updated_at = ?3 WHERE id = ?4",
            params![translated_path, thumb_path, now_unix(), page_id],
        )?;
        self.get_page(page_id)
    }

    /// Clear rendered outputs (after a region edit): paths nulled and status
    /// reset to `translated`.
    pub fn clear_page_rendered(&self, page_id: &str) -> Result<Page> {
        self.lock().execute(
            "UPDATE pages SET status = 'translated', error = NULL, translated_path = NULL, thumb_path = NULL, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), page_id],
        )?;
        self.get_page(page_id)
    }

    // -- Regions ----------------------------------------------------------

    /// List a page's regions ordered by idx.
    pub fn list_regions(&self, page_id: &str) -> Result<Vec<Region>> {
        let sql = format!("SELECT {REGION_COLS} FROM regions WHERE page_id = ?1 ORDER BY idx ASC");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![page_id], region_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch one region by id.
    pub fn get_region(&self, id: &str) -> Result<Region> {
        let sql = format!("SELECT {REGION_COLS} FROM regions WHERE id = ?1");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row(params![id], region_from_row)
            .optional()?
            .ok_or_else(|| Error::not_found(format!("region {id}")))
    }

    /// Upsert `new_regions` for a page by idx.
    ///
    /// Existing rows at the same idx keep their id (and their `jp`/`ko`/
    /// `font_size`/`style` when the incoming value is `None`/default), so
    /// re-detection never loses manual edits. Rows whose idx is absent from
    /// `new_regions` are deleted. Returns the full ordered region list.
    pub fn upsert_regions(&self, page_id: &str, new_regions: &[NewRegion]) -> Result<Vec<Region>> {
        // Verify the page exists first (clear NotFound vs FK error).
        let _ = self.get_page(page_id)?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for nr in new_regions {
            let existing: Option<Region> = {
                let mut stmt = tx.prepare(&format!(
                    "SELECT {REGION_COLS} FROM regions WHERE page_id = ?1 AND idx = ?2"
                ))?;
                stmt.query_row(params![page_id, nr.idx], region_from_row)
                    .optional()?
            };
            let style_json = serde_json::to_string(&nr.style).unwrap_or_else(|_| "{}".to_string());
            match existing {
                Some(old) => {
                    let jp = nr.jp.clone().or(old.jp);
                    let ko = nr.ko.clone().or(old.ko);
                    let font_size = nr.font_size.or(old.font_size);
                    let confidence = nr.confidence.or(old.confidence);
                    let style = if nr.style == RegionStyle::default() {
                        old.style.clone()
                    } else {
                        nr.style.clone()
                    };
                    let style_json =
                        serde_json::to_string(&style).unwrap_or_else(|_| "{}".to_string());
                    tx.execute(
                        "UPDATE regions SET x1=?1, y1=?2, x2=?3, y2=?4, class=?5, jp=?6, ko=?7, font_size=?8, style_json=?9, confidence=?10 WHERE id=?11",
                        params![
                            nr.bbox.x1 as f64,
                            nr.bbox.y1 as f64,
                            nr.bbox.x2 as f64,
                            nr.bbox.y2 as f64,
                            nr.class.as_str(),
                            jp,
                            ko,
                            font_size.map(|v| v as f64),
                            style_json,
                            confidence.map(|v| v as f64),
                            old.id,
                        ],
                    )?;
                }
                None => {
                    tx.execute(
                        "INSERT INTO regions(id, page_id, idx, x1, y1, x2, y2, class, jp, ko, font_size, style_json, confidence) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                        params![
                            new_id(),
                            page_id,
                            nr.idx,
                            nr.bbox.x1 as f64,
                            nr.bbox.y1 as f64,
                            nr.bbox.x2 as f64,
                            nr.bbox.y2 as f64,
                            nr.class.as_str(),
                            nr.jp,
                            nr.ko,
                            nr.font_size.map(|v| v as f64),
                            style_json,
                            nr.confidence.map(|v| v as f64),
                        ],
                    )?;
                }
            }
        }
        if !new_regions.is_empty() {
            let keep: Vec<i32> = new_regions.iter().map(|r| r.idx).collect();
            let placeholders = keep.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            let mut sql_params: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(page_id.to_string())];
            for k in &keep {
                sql_params.push((*k).into());
            }
            tx.execute(
                &format!("DELETE FROM regions WHERE page_id = ? AND idx NOT IN ({placeholders})"),
                rusqlite::params_from_iter(sql_params),
            )?;
        } else {
            tx.execute("DELETE FROM regions WHERE page_id = ?1", params![page_id])?;
        }
        tx.commit()?;
        drop(conn);
        self.list_regions(page_id)
    }

    /// Apply a partial patch to one region and return the result.
    pub fn update_region(&self, id: &str, patch: &RegionPatch) -> Result<Region> {
        let old = self.get_region(id)?;
        let ko = match &patch.ko {
            Some(v) => v.clone(),
            None => old.ko.clone(),
        };
        let font_size = match patch.font_size {
            Some(v) => v,
            None => old.font_size,
        };
        let jp = match &patch.jp {
            Some(v) => v.clone(),
            None => old.jp.clone(),
        };
        let bbox = patch.bbox.unwrap_or(old.bbox);
        let style = patch.style.clone().unwrap_or_else(|| old.style.clone());
        let class = patch.class.unwrap_or(old.class);
        let confidence = match patch.confidence {
            Some(v) => v,
            None => old.confidence,
        };
        let style_json = serde_json::to_string(&style).unwrap_or_else(|_| "{}".to_string());
        self.lock().execute(
            "UPDATE regions SET x1=?1, y1=?2, x2=?3, y2=?4, class=?5, jp=?6, ko=?7, font_size=?8, style_json=?9, confidence=?10 WHERE id=?11",
            params![
                bbox.x1 as f64,
                bbox.y1 as f64,
                bbox.x2 as f64,
                bbox.y2 as f64,
                class.as_str(),
                jp,
                ko,
                font_size.map(|v| v as f64),
                style_json,
                confidence.map(|v| v as f64),
                id,
            ],
        )?;
        self.get_region(id)
    }

    /// Delete one region. Returns whether a row existed.
    pub fn delete_region(&self, id: &str) -> Result<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM regions WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // -- Glossary ---------------------------------------------------------

    /// List glossary entries, optionally filtered to one `scope`
    /// (`None` returns every entry).
    pub fn list_glossary(&self, scope: Option<&str>) -> Result<Vec<GlossaryEntry>> {
        let conn = self.lock();
        let mut out = Vec::new();
        if let Some(scope) = scope {
            let mut stmt = conn.prepare(
                "SELECT id, src, dst, scope, note FROM glossary WHERE scope = ?1 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map(params![scope], glossary_from_row)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt =
                conn.prepare("SELECT id, src, dst, scope, note FROM glossary ORDER BY id ASC")?;
            let rows = stmt.query_map([], glossary_from_row)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// List glossary entries visible to a book (global scope + its own scope).
    pub fn list_glossary_for_book(&self, book_id: &str) -> Result<Vec<GlossaryEntry>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, src, dst, scope, note FROM glossary WHERE scope = 'global' OR scope = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![book_id], glossary_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Add a glossary entry; empty `scope` defaults to `"global"`.
    pub fn add_glossary(
        &self,
        src: &str,
        dst: &str,
        scope: Option<&str>,
        note: Option<String>,
    ) -> Result<GlossaryEntry> {
        if src.trim().is_empty() || dst.trim().is_empty() {
            return Err(Error::invalid("glossary src and dst are required"));
        }
        let scope = match scope {
            Some(s) if !s.trim().is_empty() => s.to_string(),
            _ => "global".to_string(),
        };
        let conn = self.lock();
        conn.execute(
            "INSERT INTO glossary(src, dst, scope, note) VALUES (?1, ?2, ?3, ?4)",
            params![src, dst, scope, note],
        )?;
        let id = conn.last_insert_rowid();
        drop(conn);
        // Re-read through a fresh query for exactness.
        let conn = self.lock();
        let mut stmt =
            conn.prepare("SELECT id, src, dst, scope, note FROM glossary WHERE id = ?1")?;
        let entry = stmt.query_row(params![id], glossary_from_row)?;
        Ok(entry)
    }

    /// Delete a glossary entry. Returns whether a row existed.
    pub fn delete_glossary(&self, id: i64) -> Result<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM glossary WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // -- Cache ------------------------------------------------------------

    /// Fetch a cache value by key.
    pub fn cache_get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT v FROM cache WHERE k = ?1")?;
        Ok(stmt
            .query_row(params![key], |r| r.get::<_, String>(0))
            .optional()?)
    }

    /// Store (or overwrite) a cache value.
    pub fn cache_put(&self, key: &str, value: &str) -> Result<()> {
        self.lock().execute(
            "INSERT INTO cache(k, v, created_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(k) DO UPDATE SET v = excluded.v, created_at = excluded.created_at",
            params![key, value, now_unix()],
        )?;
        Ok(())
    }

    /// Delete one cache key. Returns whether a row existed.
    pub fn cache_delete(&self, key: &str) -> Result<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM cache WHERE k = ?1", params![key])?;
        Ok(n > 0)
    }

    /// Delete every cache key starting with `prefix`. Returns the count.
    pub fn cache_delete_prefix(&self, prefix: &str) -> Result<usize> {
        let pattern = format!(
            "{}%",
            prefix
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let n = self.lock().execute(
            "DELETE FROM cache WHERE k LIKE ?1 ESCAPE '\\'",
            params![pattern],
        )?;
        Ok(n)
    }

    // -- Jobs -------------------------------------------------------------

    /// Create a queued job row.
    pub fn create_job(
        &self,
        book_id: &str,
        from_idx: i32,
        to_idx: i32,
        total: usize,
    ) -> Result<Job> {
        let id = new_id();
        let created_at = now_unix();
        self.lock().execute(
            "INSERT INTO jobs(id, book_id, from_idx, to_idx, status, created_at, total, done, failed, current_page, error, finished_at) \
             VALUES (?1, ?2, ?3, ?4, 'queued', ?5, ?6, 0, 0, NULL, NULL, NULL)",
            params![id, book_id, from_idx, to_idx, created_at, total as i64],
        )?;
        Ok(Job {
            id,
            book_id: book_id.to_string(),
            from_idx,
            to_idx,
            status: JobStatus::Queued,
            created_at,
            total,
            done: 0,
            failed: 0,
            current_page: None,
            error: None,
            finished_at: None,
        })
    }

    /// Fetch one job by id.
    pub fn get_job(&self, id: &str) -> Result<Job> {
        let sql = format!("SELECT {JOB_COLS} FROM jobs WHERE id = ?1");
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row(params![id], job_from_row)
            .optional()?
            .ok_or_else(|| Error::not_found(format!("job {id}")))
    }

    /// List jobs for a book (newest first).
    pub fn list_jobs(&self, book_id: &str) -> Result<Vec<Job>> {
        let sql = format!(
            "SELECT {JOB_COLS} FROM jobs WHERE book_id = ?1 ORDER BY created_at DESC, id ASC"
        );
        let conn = self.lock();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![book_id], job_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Apply a partial update to a job row and return the result.
    pub fn update_job(&self, id: &str, update: &JobUpdate) -> Result<Job> {
        let old = self.get_job(id)?;
        let status = update.status.unwrap_or(old.status);
        let total = update.total.unwrap_or(old.total);
        let done = update.done.unwrap_or(old.done);
        let failed = update.failed.unwrap_or(old.failed);
        let current_page = match update.current_page {
            Some(v) => v,
            None => old.current_page,
        };
        let error = match &update.error {
            Some(v) => v.clone(),
            None => old.error.clone(),
        };
        let finished_at = match update.finished_at {
            Some(v) => v,
            None => old.finished_at,
        };
        self.lock().execute(
            "UPDATE jobs SET status=?1, total=?2, done=?3, failed=?4, current_page=?5, error=?6, finished_at=?7 WHERE id=?8",
            params![
                status.as_str(),
                total as i64,
                done as i64,
                failed as i64,
                current_page,
                error,
                finished_at,
                id,
            ],
        )?;
        self.get_job(id)
    }

    /// Update only progress counters (done/failed/current page).
    pub fn update_job_progress(
        &self,
        id: &str,
        done: usize,
        failed: usize,
        current_page: Option<i32>,
    ) -> Result<Job> {
        self.update_job(
            id,
            &JobUpdate {
                done: Some(done),
                failed: Some(failed),
                current_page: Some(current_page),
                ..Default::default()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(x1: f32, y1: f32, x2: f32, y2: f32) -> BBox {
        BBox::new(x1, y1, x2, y2)
    }

    fn store_with_book() -> (Store, Book) {
        let store = Store::open_in_memory().unwrap();
        let book = store.create_book("Test", Some("src".into())).unwrap();
        (store, book)
    }

    #[test]
    fn book_aggregates_count_rendered_pages_and_cover() {
        let (store, book) = store_with_book();
        let p0 = store
            .insert_page_parts(&book.id, 0, "books/x/pages/000.png", 10, 20)
            .unwrap();
        let p1 = store
            .insert_page_parts(&book.id, 1, "books/x/pages/001.png", 10, 20)
            .unwrap();
        store
            .update_page_rendered(
                &p1.id,
                "books/x/translated/001.webp",
                "books/x/thumbs/001.webp",
            )
            .unwrap();
        store
            .update_page_status(&p0.id, PageStatus::Translated, None)
            .unwrap();
        let got = store.get_book(&book.id).unwrap();
        assert_eq!(got.page_count, 2);
        assert_eq!(got.translated_count, 2, "rendered + translated both count");
        assert_eq!(got.cover_page_id.as_deref(), Some(p0.id.as_str()));
        let detail = store.get_book_detail(&book.id).unwrap();
        assert_eq!(detail.pages.len(), 2);
        assert_eq!(detail.pages[0].idx, 0);
    }

    #[test]
    fn upsert_regions_preserves_ids_and_ko() {
        let (store, book) = store_with_book();
        let page = store
            .insert_page_parts(&book.id, 0, "p.png", 100, 100)
            .unwrap();
        let first = store
            .upsert_regions(
                &page.id,
                &[NewRegion::with_confidence(
                    0,
                    bbox(0.0, 0.0, 10.0, 10.0),
                    RegionClass::Speech,
                    0.9,
                )],
            )
            .unwrap();
        let id0 = first[0].id.clone();
        store
            .update_region(
                &id0,
                &RegionPatch {
                    ko: Some(Some("번역".into())),
                    jp: Some(Some("こんにちは".into())),
                    ..Default::default()
                },
            )
            .unwrap();
        // Re-detect with a moved box but no jp/ko: id and texts survive.
        let second = store
            .upsert_regions(
                &page.id,
                &[NewRegion::new(
                    0,
                    bbox(5.0, 5.0, 20.0, 20.0),
                    RegionClass::Speech,
                )],
            )
            .unwrap();
        assert_eq!(second[0].id, id0);
        assert_eq!(second[0].ko.as_deref(), Some("번역"));
        assert_eq!(second[0].jp.as_deref(), Some("こんにちは"));
        assert_eq!(second[0].bbox.x1, 5.0);
        // Shrinking the set deletes stale idx rows.
        let third = store.upsert_regions(&page.id, &[]).unwrap();
        assert!(third.is_empty());
    }

    #[test]
    fn region_patch_can_clear_font_size() {
        let (store, book) = store_with_book();
        let page = store
            .insert_page_parts(&book.id, 0, "p.png", 100, 100)
            .unwrap();
        let mut nr = NewRegion::new(0, bbox(0.0, 0.0, 10.0, 10.0), RegionClass::Speech);
        nr.font_size = Some(42.0);
        let regions = store.upsert_regions(&page.id, &[nr]).unwrap();
        let id = regions[0].id.clone();
        let patched = store
            .update_region(
                &id,
                &RegionPatch {
                    font_size: Some(Some(30.0)),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(patched.font_size, Some(30.0));
        let cleared = store
            .update_region(
                &id,
                &RegionPatch {
                    font_size: Some(None),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(cleared.font_size, None);
    }

    #[test]
    fn glossary_and_cache_roundtrip() {
        let (store, book) = store_with_book();
        let g = store.add_glossary("太郎", "타로", None, None).unwrap();
        assert_eq!(g.scope, "global");
        store
            .add_glossary("花", "꽃", Some(&book.id), Some("note".into()))
            .unwrap();
        assert_eq!(store.list_glossary(None).unwrap().len(), 2);
        assert_eq!(store.list_glossary(Some("global")).unwrap().len(), 1);
        assert_eq!(store.list_glossary_for_book(&book.id).unwrap().len(), 2);
        assert!(store.delete_glossary(g.id).unwrap());
        assert!(!store.delete_glossary(g.id).unwrap());

        store.cache_put("k1", "v1").unwrap();
        store.cache_put("prefix:a", "1").unwrap();
        store.cache_put("prefix:b", "2").unwrap();
        assert_eq!(store.cache_get("k1").unwrap().as_deref(), Some("v1"));
        assert_eq!(store.cache_delete_prefix("prefix:").unwrap(), 2);
        assert_eq!(store.cache_get("prefix:a").unwrap(), None);
    }

    #[test]
    fn job_lifecycle() {
        let (store, book) = store_with_book();
        let job = store.create_job(&book.id, 0, 3, 4).unwrap();
        assert_eq!(job.status, JobStatus::Queued);
        let running = store
            .update_job(
                &job.id,
                &JobUpdate {
                    status: Some(JobStatus::Running),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(running.status, JobStatus::Running);
        let progressed = store.update_job_progress(&job.id, 2, 1, Some(3)).unwrap();
        assert_eq!(
            (progressed.done, progressed.failed, progressed.current_page),
            (2, 1, Some(3))
        );
        let done = store
            .update_job(
                &job.id,
                &JobUpdate {
                    status: Some(JobStatus::Done),
                    current_page: Some(None),
                    finished_at: Some(Some(now_unix())),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(done.status, JobStatus::Done);
        assert!(done.finished_at.is_some());
        assert!(store.get_job("missing").is_err());
    }

    #[test]
    fn list_pages_orders_by_idx_regardless_of_insert_order() {
        let (store, book) = store_with_book();
        store
            .insert_page_parts(&book.id, 2, "2.png", 10, 10)
            .unwrap();
        store
            .insert_page_parts(&book.id, 0, "0.png", 10, 10)
            .unwrap();
        store
            .insert_page_parts(&book.id, 1, "1.png", 10, 10)
            .unwrap();
        let idxs: Vec<i32> = store
            .list_pages(&book.id)
            .unwrap()
            .iter()
            .map(|p| p.idx)
            .collect();
        assert_eq!(idxs, vec![0, 1, 2]);
    }

    #[test]
    fn updates_on_missing_rows_are_not_found() {
        let (store, _book) = store_with_book();
        assert!(matches!(
            store.update_region("nope", &RegionPatch::default()),
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            store.update_job("nope", &JobUpdate::default()),
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            store.get_book_detail("nope"),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn add_glossary_rejects_empty_src_or_dst() {
        let (store, _book) = store_with_book();
        assert!(store.add_glossary("", "x", None, None).is_err());
        assert!(store.add_glossary("x", "  ", None, None).is_err());
        assert!(store.list_glossary(None).unwrap().is_empty());
    }

    #[test]
    fn cache_delete_prefix_escapes_like_wildcards() {
        let (store, _book) = store_with_book();
        store.cache_put("a_b:1", "1").unwrap();
        store.cache_put("aXb:2", "2").unwrap();
        // '_' in the prefix is literal, not a single-char wildcard.
        assert_eq!(store.cache_delete_prefix("a_b").unwrap(), 1);
        assert_eq!(store.cache_get("aXb:2").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn delete_book_cascades_pages_and_regions() {
        let (store, book) = store_with_book();
        let page = store
            .insert_page_parts(&book.id, 0, "p.png", 10, 10)
            .unwrap();
        store
            .upsert_regions(
                &page.id,
                &[NewRegion::new(
                    0,
                    bbox(0.0, 0.0, 5.0, 5.0),
                    RegionClass::Speech,
                )],
            )
            .unwrap();
        assert!(store.delete_book(&book.id).unwrap());
        assert!(matches!(store.get_page(&page.id), Err(Error::NotFound(_))));
        assert!(
            !store.delete_book(&book.id).unwrap(),
            "second delete is a no-op"
        );
    }

    #[test]
    fn missing_entities_are_not_found() {
        let store = Store::open_in_memory().unwrap();
        assert!(matches!(store.get_book("nope"), Err(Error::NotFound(_))));
        assert!(matches!(store.get_page("nope"), Err(Error::NotFound(_))));
        assert!(matches!(store.get_region("nope"), Err(Error::NotFound(_))));
    }
}
