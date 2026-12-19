//! Book ingest from a local path (single image / folder / zip·cbz) or from
//! uploaded byte blobs (multipart).
//!
//! Originals are copied byte-for-byte to
//! `data/books/{book_id}/pages/{idx:03}.{ext}`; DB paths stay relative to
//! the configured `data_dir`.

use std::cmp::Ordering;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};

use translate_jap_core::hash::sha256_hex;
use translate_jap_core::{AppConfig, Book};

use crate::store::Store;
use crate::{Error, Result};

/// Image extensions accepted at ingest (lowercase, no dot).
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "avif", "bmp", "gif", "tif", "tiff",
];

/// True when `ext` (with or without a leading dot) is a supported image.
pub fn is_supported_extension(ext: &str) -> bool {
    let e = ext.strip_prefix('.').unwrap_or(ext).to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&e.as_str())
}

/// Extension of a file name, lowercased, without the dot.
fn ext_of(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
}

/// True for zip/cbz file names.
fn is_zip_name(name: &str) -> bool {
    matches!(ext_of(name).as_deref(), Some("zip") | Some("cbz"))
}

/// Compare two strings in numeric-aware ("natural") order: runs of digits
/// compare by numeric value (`2 < 10`), everything else lexicographically.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        let (ca, cb) = (a[i], b[j]);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let start_a = i;
            let start_b = j;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let na = trim_leading_zeros(&a[start_a..i]);
            let nb = trim_leading_zeros(&b[start_b..j]);
            match na.len().cmp(&nb.len()) {
                Ordering::Equal => {}
                ord => return ord,
            }
            match na.cmp(nb) {
                Ordering::Equal => {}
                ord => return ord,
            }
            // Numerically equal (e.g. "01" vs "1"): keep going, but remember
            // the shorter raw run sorts first as a final tiebreak only.
            continue;
        }
        // Case-insensitive primary comparison for letters.
        let la = ca.to_ascii_lowercase();
        let lb = cb.to_ascii_lowercase();
        if la != lb {
            return la.cmp(&lb);
        }
        i += 1;
        j += 1;
    }
    match (a.len() - i).cmp(&(b.len() - j)) {
        Ordering::Equal => a.cmp(b),
        ord => ord,
    }
}

fn trim_leading_zeros(digits: &[u8]) -> &[u8] {
    let mut s = digits;
    while s.len() > 1 && s[0] == b'0' {
        s = &s[1..];
    }
    s
}

/// One candidate page image before validation/writing.
struct Candidate {
    /// Display name used for sorting (file name or zip entry name).
    name: String,
    /// Lowercase extension without dot.
    ext: String,
    /// Raw file bytes (kept unchanged on disk).
    bytes: Vec<u8>,
}

/// Read image dimensions from in-memory bytes; `None` if undecodable.
fn dimensions_of(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.into_dimensions().ok()
}

fn is_hidden_or_macosx(path: &Path) -> bool {
    path.components().any(|c| match c {
        Component::Normal(name) => {
            let s = name.to_string_lossy();
            s == "__MACOSX" || s.starts_with('.')
        }
        _ => false,
    })
}

/// Collect image files under a directory (recursive), naturally sorted.
fn collect_directory(dir: &Path) -> Result<Vec<Candidate>> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let mut entries: Vec<PathBuf> = Vec::new();
        for entry in std::fs::read_dir(&current)? {
            entries.push(entry?.path());
        }
        for path in entries {
            // Only check the filename/dirname component, not the full ancestor path.
            // This ensures hidden/`__MACOSX` filtering applies only inside the input root,
            // not to ancestor path components (e.g. `~/.cache/manga/chapter/` should still work).
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if file_name == "__MACOSX" || file_name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                if let Some(ext) = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                {
                    if is_supported_extension(&ext) {
                        files.push(path);
                    }
                }
            }
        }
    }
    files.sort_by(|a, b| {
        natural_cmp(
            &a.file_name().unwrap_or_default().to_string_lossy(),
            &b.file_name().unwrap_or_default().to_string_lossy(),
        )
        .then_with(|| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()))
    });
    let mut out = Vec::new();
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let ext = ext_of(&name).unwrap_or_default();
        out.push(Candidate {
            name,
            ext,
            bytes: std::fs::read(&path)?,
        });
    }
    Ok(out)
}

/// Flatten image entries out of an in-memory zip/cbz archive.
fn collect_zip(bytes: &[u8]) -> Result<Vec<Candidate>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        // zip 9.x: `name()` returns a Result; `enclosed_name()` also rejects
        // absolute / parent-escaping entry paths.
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let raw_name = enclosed.to_string_lossy().to_string();
        let path = enclosed.as_path();
        if entry.is_dir() || is_hidden_or_macosx(path) {
            continue;
        }
        let Some(ext) = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
        else {
            continue;
        };
        if !is_supported_extension(&ext) {
            continue;
        }
        let flat = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(raw_name.clone());
        let mut buf = Vec::with_capacity(entry.size() as usize);
        std::io::Read::read_to_end(&mut entry, &mut buf)?;
        out.push(Candidate {
            name: flat,
            ext,
            bytes: buf,
        });
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(out)
}

fn default_title(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Untitled".to_string())
}

/// Identity of one page for reuse matching: content SHA-256 plus extension.
/// The extension is part of the key because it is part of the stored file name.
fn page_key(bytes: &[u8], ext: &str) -> String {
    format!("{}.{}", sha256_hex(bytes), ext)
}

/// True when the stored page files of `book_id` match `incoming` exactly
/// (same count, same order, same bytes and extension).
fn stored_pages_match(
    config: &AppConfig,
    store: &Store,
    book_id: &str,
    incoming: &[String],
) -> Result<bool> {
    let pages = store.list_pages(book_id)?;
    if pages.len() != incoming.len() {
        return Ok(false);
    }
    for (page, want) in pages.iter().zip(incoming) {
        let ext = Path::new(&page.image_path)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let Ok(bytes) = std::fs::read(config.resolve_data_path(&page.image_path)) else {
            return Ok(false);
        };
        if page_key(&bytes, &ext) != *want {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Find an existing book for the same `source_path` whose stored pages match
/// `incoming` exactly. When several match, the one with the most rendered
/// pages wins; ties keep the newest (list order).
fn find_reusable_book(
    config: &AppConfig,
    store: &Store,
    source_path: &str,
    incoming: &[String],
) -> Result<Option<Book>> {
    let mut best: Option<Book> = None;
    for book in store.list_books_by_source_path(source_path)? {
        if book.page_count != incoming.len() {
            continue;
        }
        if !stored_pages_match(config, store, &book.id, incoming)? {
            continue;
        }
        let better = match &best {
            None => true,
            Some(b) => book.translated_count > b.translated_count,
        };
        if better {
            best = Some(book);
        }
    }
    Ok(best)
}

/// Persist validated candidates as a new book. With `reuse_existing`, an
/// existing book with the same `source_path` and identical page bytes is
/// returned unchanged instead (its pages, regions and render state are kept).
fn persist(
    config: &AppConfig,
    store: &Store,
    mut candidates: Vec<Candidate>,
    title: Option<String>,
    source_path: Option<String>,
    reuse_existing: bool,
) -> Result<Book> {
    candidates.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    // Validate decodability up front so page indices have no holes.
    let mut valid: Vec<(Candidate, u32, u32)> = Vec::new();
    for cand in candidates {
        match dimensions_of(&cand.bytes) {
            Some((w, h)) if w > 0 && h > 0 => valid.push((cand, w, h)),
            _ => {
                tracing::warn!(file = %cand.name, "ingest: skipping undecodable image");
            }
        }
    }
    if valid.is_empty() {
        return Err(Error::invalid("no valid page images found"));
    }

    if reuse_existing {
        if let Some(src) = source_path.as_deref() {
            let keys: Vec<String> = valid
                .iter()
                .map(|(cand, _, _)| page_key(&cand.bytes, &cand.ext))
                .collect();
            if let Some(existing) = find_reusable_book(config, store, src, &keys)? {
                tracing::info!(book_id = %existing.id, "ingest: reusing book with identical input");
                return Ok(existing);
            }
        }
    }

    let title = match title {
        Some(t) if !t.trim().is_empty() => t,
        _ => source_path
            .as_deref()
            .map(|s| default_title(Path::new(s)))
            .unwrap_or_else(|| "Untitled".to_string()),
    };
    let book = store.create_book(&title, source_path)?;
    let book_dir = config.books_dir().join(&book.id);
    let pages_dir = book_dir.join("pages");

    let write_result = (|| -> Result<()> {
        std::fs::create_dir_all(&pages_dir)?;
        for (idx, (cand, w, h)) in valid.iter().enumerate() {
            let rel = format!("books/{}/pages/{:03}.{}", book.id, idx, cand.ext);
            let abs = config.data_dir.join(&rel);
            std::fs::write(&abs, &cand.bytes)?;
            store.insert_page_parts(&book.id, idx as i32, &rel, *w, *h)?;
        }
        Ok(())
    })();

    if let Err(e) = write_result {
        let _ = std::fs::remove_dir_all(&book_dir);
        let _ = store.delete_book(&book.id);
        return Err(e);
    }

    store.get_book(&book.id)
}

/// Ingest a local path: one image file, a folder of images, or a zip/cbz.
pub fn ingest_path(
    config: &AppConfig,
    store: &Store,
    path: &Path,
    title: Option<String>,
) -> Result<Book> {
    if !path.exists() {
        return Err(Error::not_found(format!("path {}", path.display())));
    }
    let source_path = Some(path.display().to_string());
    let candidates = if path.is_dir() {
        collect_directory(path)?
    } else if is_zip_name(&path.to_string_lossy()) {
        collect_zip(&std::fs::read(path)?)?
    } else if let Some(ext) = ext_of(&path.to_string_lossy()) {
        if !is_supported_extension(&ext) {
            return Err(Error::invalid(format!("unsupported file type: {ext}")));
        }
        vec![Candidate {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            ext,
            bytes: std::fs::read(path)?,
        }]
    } else {
        return Err(Error::invalid(format!(
            "unsupported input: {}",
            path.display()
        )));
    };
    persist(config, store, candidates, title, source_path, true)
}

/// Ingest uploaded files (`(file name, bytes)` pairs from multipart).
///
/// A single zip/cbz upload (by extension or `PK` magic) is expanded; mixed
/// uploads expand any embedded archives and take images directly.
pub fn ingest_upload(
    config: &AppConfig,
    store: &Store,
    uploads: &[(String, Vec<u8>)],
    title: Option<String>,
) -> Result<Book> {
    if uploads.is_empty() {
        return Err(Error::invalid("no files uploaded"));
    }
    let mut candidates = Vec::new();
    for (name, bytes) in uploads {
        let is_zip = is_zip_name(name) || (bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04");
        if is_zip {
            candidates.extend(collect_zip(bytes)?);
        } else if let Some(ext) = ext_of(name) {
            if is_supported_extension(&ext) {
                candidates.push(Candidate {
                    name: Path::new(name)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| name.clone()),
                    ext,
                    bytes: bytes.clone(),
                });
            } else {
                tracing::warn!(file = %name, "ingest upload: skipping unsupported file");
            }
        }
    }
    let source_path = if uploads.len() == 1 {
        Some(uploads[0].0.clone())
    } else {
        None
    };
    persist(config, store, candidates, title, source_path, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_config(dir: &Path) -> AppConfig {
        AppConfig {
            data_dir: dir.to_path_buf(),
            models_dir: dir.join("models"),
            ..AppConfig::default()
        }
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30]));
        let mut buf = Vec::new();
        img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tj-ingest-{tag}-{}-{}",
            std::process::id(),
            now_tag()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn now_tag() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn natural_order_numeric_aware() {
        assert_eq!(natural_cmp("2.png", "10.png"), Ordering::Less);
        assert_eq!(natural_cmp("page10.png", "page2.png"), Ordering::Greater);
        assert_eq!(natural_cmp("01.png", "1.png"), Ordering::Less);
        // Case-insensitive primary order; ASCII uppercase wins the tiebreak.
        assert_eq!(natural_cmp("a.png", "A.png"), Ordering::Greater);
        let mut names = vec!["10.png", "2.png", "1.png", "20.png"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, vec!["1.png", "2.png", "10.png", "20.png"]);
    }

    #[test]
    fn ingest_directory_natural_sort_and_hidden_skip() {
        let base = temp_dir("dir");
        let src = base.join("book");
        std::fs::create_dir_all(src.join("__MACOSX")).unwrap();
        std::fs::write(src.join("10.png"), png_bytes(4, 5)).unwrap();
        std::fs::write(src.join("2.png"), png_bytes(6, 7)).unwrap();
        std::fs::write(src.join("1.png"), png_bytes(8, 9)).unwrap();
        std::fs::write(src.join(".hidden.png"), png_bytes(1, 1)).unwrap();
        std::fs::write(src.join("__MACOSX").join("3.png"), png_bytes(1, 1)).unwrap();
        std::fs::write(src.join("notes.txt"), b"ignore me").unwrap();

        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let book = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(book.title, "book");
        assert_eq!(book.page_count, 3);
        let pages = store.list_pages(&book.id).unwrap();
        // Natural order 1, 2, 10 -> dimensions follow that order.
        assert_eq!((pages[0].width, pages[0].height), (8, 9));
        assert_eq!((pages[1].width, pages[1].height), (6, 7));
        assert_eq!((pages[2].width, pages[2].height), (4, 5));
        assert!(pages[0].image_path.ends_with("000.png"));
        assert!(pages[2].image_path.ends_with("002.png"));
        let on_disk = config.resolve_data_path(&pages[1].image_path);
        assert_eq!(
            std::fs::read(&on_disk).unwrap(),
            png_bytes(6, 7),
            "bytes unchanged"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_zip_flattens_and_sorts() {
        let base = temp_dir("zip");
        let zip_path = base.join("chapter.cbz");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("sub/10.png", opts).unwrap();
            writer.write_all(&png_bytes(3, 3)).unwrap();
            writer.start_file("2.png", opts).unwrap();
            writer.write_all(&png_bytes(5, 5)).unwrap();
            writer.start_file("__MACOSX/1.png", opts).unwrap();
            writer.write_all(&png_bytes(9, 9)).unwrap();
            writer.start_file("readme.txt", opts).unwrap();
            writer.write_all(b"text").unwrap();
            writer.finish().unwrap();
        }
        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let book = ingest_path(&config, &store, &zip_path, Some("My Title".into())).unwrap();
        assert_eq!(book.title, "My Title");
        assert_eq!(book.page_count, 2);
        let pages = store.list_pages(&book.id).unwrap();
        assert_eq!(pages[0].width, 5, "2.png first after natural sort");
        assert_eq!(pages[1].width, 3);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_missing_and_unsupported_inputs_are_errors() {
        let base = temp_dir("errors");
        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();

        assert!(matches!(
            ingest_path(&config, &store, &base.join("does-not-exist"), None),
            Err(Error::NotFound(_))
        ));

        let txt = base.join("notes.txt");
        std::fs::write(&txt, b"hello").unwrap();
        assert!(ingest_path(&config, &store, &txt, None).is_err());

        assert!(ingest_upload(&config, &store, &[], None).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_skips_corrupt_images_but_keeps_valid_pages() {
        let base = temp_dir("corrupt");
        let src = base.join("book");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("1.png"), b"not a png").unwrap();
        std::fs::write(src.join("2.png"), png_bytes(9, 9)).unwrap();

        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let book = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(book.page_count, 1, "corrupt page skipped without idx hole");

        let only_bad = base.join("bad");
        std::fs::create_dir_all(&only_bad).unwrap();
        std::fs::write(only_bad.join("x.png"), b"junk").unwrap();
        assert!(ingest_path(&config, &store, &only_bad, None).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_recurses_into_subdirectories() {
        let base = temp_dir("nested");
        let src = base.join("book");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub").join("2.png"), png_bytes(2, 2)).unwrap();
        std::fs::write(src.join("1.png"), png_bytes(1, 1)).unwrap();

        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        let book = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(book.page_count, 2);
        let pages = store.list_pages(&book.id).unwrap();
        assert_eq!(pages[0].width, 1);
        assert_eq!(pages[1].width, 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_upload_single_zip_bytes_expands() {
        let base = temp_dir("uploadzip");
        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();

        let mut zip_bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut zip_bytes));
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("10.png", opts).unwrap();
            writer.write_all(&png_bytes(4, 4)).unwrap();
            writer.start_file("2.png", opts).unwrap();
            writer.write_all(&png_bytes(6, 6)).unwrap();
            writer.finish().unwrap();
        }
        let uploads = vec![("chapter.cbz".to_string(), zip_bytes)];
        let book = ingest_upload(&config, &store, &uploads, None).unwrap();
        assert_eq!(book.title, "chapter");
        assert_eq!(book.page_count, 2);
        let pages = store.list_pages(&book.id).unwrap();
        assert_eq!(pages[0].width, 6, "natural order inside zip upload");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_hidden_ancestor_directory_ignores_hidden_names_in_root() {
        // Test that hidden/`__MACOSX` filtering applies only to entries
        // inside the input root, not to hidden names in ancestor paths.
        // A directory at ~/cache/chapter/ with a .hidden parent should
        // still find valid images inside.
        let base = temp_dir("hidden-ancestor");
        // Create an ancestor directory with a dot-prefixed name
        let ancestor = base.join(".cache");
        std::fs::create_dir_all(ancestor.join("chapter")).unwrap();
        // Inside the chapter directory, place valid images and a .hidden file
        std::fs::write(ancestor.join("chapter").join("10.png"), png_bytes(10, 10)).unwrap();
        std::fs::write(ancestor.join("chapter").join("2.png"), png_bytes(6, 6)).unwrap();
        std::fs::write(
            ancestor.join("chapter").join(".hidden.png"),
            png_bytes(1, 1),
        )
        .unwrap();
        std::fs::write(ancestor.join("chapter").join("notes.txt"), b"ignore me").unwrap();

        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        // ingest_path with the chapter dir directly (not via ancestor)
        let book = ingest_path(&config, &store, &ancestor.join("chapter"), None).unwrap();
        // Should find 2 valid images (10.png and 2.png), .hidden.png should be skipped
        assert_eq!(
            book.page_count, 2,
            "hidden file in chapter dir should be skipped"
        );
        let pages = store.list_pages(&book.id).unwrap();
        // Natural order: 2.png (width 6) then 10.png (width 10)
        assert_eq!(
            (pages[0].width, pages[0].height),
            (6, 6),
            "first page is 2.png"
        );
        assert_eq!(
            (pages[1].width, pages[1].height),
            (10, 10),
            "second page is 10.png"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    fn reuse_env(tag: &str) -> (PathBuf, AppConfig, Store) {
        let base = temp_dir(tag);
        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();
        (base, config, store)
    }

    fn png_rgb(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
        let mut buf = Vec::new();
        img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    }

    fn write_two_page_folder(src: &Path) {
        std::fs::create_dir_all(src).unwrap();
        std::fs::write(src.join("1.png"), png_rgb(8, 9, [10, 20, 30])).unwrap();
        std::fs::write(src.join("2.png"), png_rgb(6, 7, [40, 50, 60])).unwrap();
    }

    #[test]
    fn reingest_same_folder_reuses_book_without_duplicating_pages() {
        let (base, config, store) = reuse_env("reuse-same");
        let src = base.join("book");
        write_two_page_folder(&src);
        let first = ingest_path(&config, &store, &src, None).unwrap();
        let second = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(second.id, first.id, "same input reuses the existing book");
        assert_eq!(store.list_books().unwrap().len(), 1, "no second book row");
        assert_eq!(second.page_count, 2);
        let pages_dir = config.books_dir().join(&first.id).join("pages");
        assert_eq!(
            std::fs::read_dir(&pages_dir).unwrap().count(),
            2,
            "no duplicate page files"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn changed_page_bytes_create_new_book() {
        let (base, config, store) = reuse_env("reuse-changed");
        let src = base.join("book");
        write_two_page_folder(&src);
        let first = ingest_path(&config, &store, &src, None).unwrap();
        // Same dimensions, different pixels: content change must be detected.
        std::fs::write(src.join("1.png"), png_rgb(8, 9, [200, 0, 0])).unwrap();
        let second = ingest_path(&config, &store, &src, None).unwrap();
        assert_ne!(second.id, first.id, "changed page bytes -> new book");
        assert_eq!(store.list_books().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn page_count_change_creates_new_book() {
        let (base, config, store) = reuse_env("reuse-count");
        let src = base.join("book");
        write_two_page_folder(&src);
        let first = ingest_path(&config, &store, &src, None).unwrap();
        std::fs::write(src.join("3.png"), png_rgb(4, 4, [1, 1, 1])).unwrap();
        let second = ingest_path(&config, &store, &src, None).unwrap();
        assert_ne!(second.id, first.id);
        assert_eq!(second.page_count, 3);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn different_source_path_with_same_content_creates_new_book() {
        let (base, config, store) = reuse_env("reuse-path");
        let src = base.join("book");
        let copy = base.join("book-copy");
        write_two_page_folder(&src);
        write_two_page_folder(&copy);
        let first = ingest_path(&config, &store, &src, None).unwrap();
        let second = ingest_path(&config, &store, &copy, None).unwrap();
        assert_ne!(second.id, first.id, "reuse is keyed on source_path");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reuse_preserves_existing_page_status_and_regions() {
        use crate::store::NewRegion;
        use translate_jap_core::{BBox, PageStatus, RegionClass};

        let (base, config, store) = reuse_env("reuse-state");
        let src = base.join("book");
        write_two_page_folder(&src);
        let first = ingest_path(&config, &store, &src, None).unwrap();
        let pages = store.list_pages(&first.id).unwrap();
        let page = &pages[0];
        store
            .update_page_status(&page.id, PageStatus::Rendered, None)
            .unwrap();
        let bbox = BBox {
            x1: 1.0,
            y1: 1.0,
            x2: 5.0,
            y2: 5.0,
        };
        store
            .upsert_regions(&page.id, &[NewRegion::new(0, bbox, RegionClass::Speech)])
            .unwrap();

        let second = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(second.id, first.id);
        let after = store.get_page(&page.id).unwrap();
        assert_eq!(after.status, PageStatus::Rendered, "status kept");
        assert_eq!(
            store.list_regions(&page.id).unwrap().len(),
            1,
            "regions kept"
        );
        assert_eq!(
            store.list_pages(&first.id).unwrap().len(),
            2,
            "no page rows added"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reingest_zip_reuses_book() {
        let (base, config, store) = reuse_env("reuse-zip");
        let zip_path = base.join("chapter.cbz");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("1.png", opts).unwrap();
            writer.write_all(&png_rgb(3, 3, [9, 9, 9])).unwrap();
            writer.start_file("2.png", opts).unwrap();
            writer.write_all(&png_rgb(5, 5, [8, 8, 8])).unwrap();
            writer.finish().unwrap();
        }
        let first = ingest_path(&config, &store, &zip_path, None).unwrap();
        let second = ingest_path(&config, &store, &zip_path, None).unwrap();
        assert_eq!(second.id, first.id, "same zip bytes reuse the book");
        assert_eq!(store.list_books().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reverting_content_reuses_the_matching_earlier_book() {
        let (base, config, store) = reuse_env("reuse-revert");
        let src = base.join("book");
        write_two_page_folder(&src);
        let original = ingest_path(&config, &store, &src, None).unwrap();
        let original_page = store.list_pages(&original.id).unwrap()[0].id.clone();
        std::fs::write(src.join("1.png"), png_rgb(8, 9, [200, 0, 0])).unwrap();
        let changed = ingest_path(&config, &store, &src, None).unwrap();
        assert_ne!(changed.id, original.id);
        std::fs::write(src.join("1.png"), png_rgb(8, 9, [10, 20, 30])).unwrap();
        let reverted = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(reverted.id, original.id, "matching earlier book is reused");
        assert_eq!(store.list_pages(&original.id).unwrap()[0].id, original_page);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn duplicate_matching_books_prefer_most_rendered_over_newest() {
        use translate_jap_core::PageStatus;

        let (base, config, store) = reuse_env("reuse-prefer");
        let src = base.join("book");
        write_two_page_folder(&src);
        let older = ingest_path(&config, &store, &src, None).unwrap();
        store
            .update_page_status(
                &store.list_pages(&older.id).unwrap()[0].id,
                PageStatus::Rendered,
                None,
            )
            .unwrap();
        // A newer book with the same source_path and identical page files
        // (no rendered pages yet): it must not win over the rendered one.
        let newer = store
            .create_book("newer", Some(src.display().to_string()))
            .unwrap();
        for (idx, page) in store.list_pages(&older.id).unwrap().iter().enumerate() {
            store
                .insert_page_parts(
                    &newer.id,
                    idx as i32,
                    &page.image_path,
                    page.width,
                    page.height,
                )
                .unwrap();
        }
        let picked = ingest_path(&config, &store, &src, None).unwrap();
        assert_eq!(
            picked.id, older.id,
            "rendered book beats newer pending duplicate"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ingest_upload_and_single_file() {
        let base = temp_dir("upload");
        let config = test_config(&base.join("data"));
        config.ensure_dirs().unwrap();
        let store = Store::open(&config.db_path()).unwrap();

        let uploads = vec![
            ("b10.jpg".to_string(), png_bytes(2, 2)),
            ("b2.jpg".to_string(), png_bytes(7, 7)),
        ];
        // Note: PNG bytes with a .jpg name still decode via guessed format,
        // and are stored with the uploaded extension.
        let book = ingest_upload(&config, &store, &uploads, None).unwrap();
        assert_eq!(book.page_count, 2);
        let pages = store.list_pages(&book.id).unwrap();
        assert_eq!(pages[0].width, 7);
        assert!(pages[0].image_path.ends_with(".jpg"));

        let single = base.join("one.png");
        std::fs::write(&single, png_bytes(11, 12)).unwrap();
        let book2 = ingest_path(&config, &store, &single, None).unwrap();
        assert_eq!(book2.title, "one");
        assert_eq!(book2.page_count, 1);

        let empty_dir = base.join("empty");
        std::fs::create_dir_all(&empty_dir).unwrap();
        assert!(ingest_path(&config, &store, &empty_dir, None).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
