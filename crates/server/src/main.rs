//! `translate-jap` binary: `serve` (HTTP API/UI), `translate` (batch CLI),
//! `health` and `models` (status probes that never load ONNX models).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use translate_jap_core::{AppConfig, JobEvent};
use translate_jap_llm as llm;
use translate_jap_ml as ml;
use translate_jap_render as render;
use translate_jap_server::api::{self, AppState};
use translate_jap_server::ingest;
use translate_jap_server::jobs::JobManager;
use translate_jap_server::pipeline::{PageEngine, PageOptions};
use translate_jap_server::store::Store;

#[derive(Debug, Parser)]
#[command(
    name = "translate-jap",
    version,
    about = "Japanese manga translator (ONNX OCR + local Ollama LLM)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run the HTTP server + web UI.
    Serve {
        /// Bind host (overrides env/config).
        #[arg(long)]
        host: Option<String>,
        /// Bind port (overrides env/config).
        #[arg(long)]
        port: Option<u16>,
        /// Data directory (overrides env/config).
        #[arg(long)]
        data_dir: Option<PathBuf>,
        /// Built-UI directory (overrides env/config).
        #[arg(long)]
        ui_dir: Option<PathBuf>,
        /// Skip the background Ollama warmup.
        #[arg(long = "no-warmup")]
        no_warmup: bool,
        /// Open the UI in the default browser (macOS `open`).
        #[arg(long)]
        open: bool,
    },
    /// Translate one image, folder or zip/cbz (batch CLI).
    Translate {
        /// Input image file, directory, or zip/cbz archive.
        input: PathBuf,
        /// Output directory (default `data/outputs/{book_id}`).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Book title (default: file/folder stem).
        #[arg(long)]
        title: Option<String>,
        /// First page to translate, 1-based inclusive.
        #[arg(long = "from")]
        from_page: Option<i32>,
        /// Last page to translate, 1-based inclusive.
        #[arg(long = "to")]
        to_page: Option<i32>,
        /// Ignore translation/render caches.
        #[arg(long)]
        force: bool,
        /// Print the batch summary as a single JSON line on stdout.
        #[arg(long)]
        json: bool,
    },
    /// Print Ollama + model-file status (no ONNX loading).
    Health {
        /// Print JSON instead of human-readable lines.
        #[arg(long)]
        json: bool,
    },
    /// Print model paths, missing files and sizes (no ONNX loading).
    Models {
        /// Print JSON instead of human-readable lines.
        #[arg(long)]
        json: bool,
    },
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init();
}

fn config_with_overrides(data_dir: Option<&Path>, ui_dir: Option<&Path>) -> AppConfig {
    let mut cfg = AppConfig::from_env();
    if let Some(dir) = data_dir {
        cfg.data_dir = dir.to_path_buf();
        if std::env::var_os("TRANSLATE_JAP_MODELS_DIR").is_none() {
            cfg.models_dir = cfg.data_dir.join("models");
        }
    }
    if let Some(dir) = ui_dir {
        cfg.ui_dir = dir.to_path_buf();
    }
    cfg
}

fn ollama_client(cfg: &AppConfig) -> llm::OllamaClient {
    llm::OllamaClient::with_config(llm::LlmConfig {
        base_url: cfg.ollama_base_url.clone(),
        model: cfg.ollama_model.clone(),
        num_ctx: cfg.num_ctx,
        temperature: 0.2,
        num_predict: 1024,
        timeout_secs: 180,
    })
}

fn file_info(path: &Path) -> serde_json::Value {
    let exists = path.is_file();
    let size = if exists {
        std::fs::metadata(path).map(|m| m.len()).ok()
    } else {
        None
    };
    serde_json::json!({
        "path": path.display().to_string(),
        "exists": exists,
        "size": size,
    })
}

fn model_status(cfg: &AppConfig) -> (ml::ModelPaths, Vec<PathBuf>, serde_json::Value) {
    let paths = ml::ModelPaths::from_models_dir(&cfg.models_dir);
    let missing = paths.missing();
    let value = serde_json::json!({
        "models_dir": cfg.models_dir.display().to_string(),
        "detector": file_info(&paths.detector),
        "ocr": {
            "dir": paths.ocr_dir.display().to_string(),
            "encoder": file_info(&paths.ocr_dir.join("encoder_model.onnx")),
            "decoder": file_info(&paths.ocr_dir.join("decoder_model.onnx")),
            "vocab": file_info(&paths.ocr_dir.join("vocab.txt")),
        },
        "lama": file_info(&paths.lama),
        "missing": missing.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        "ready": missing.is_empty(),
    });
    (paths, missing, value)
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    init_tracing();
    match run(cli).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.command {
        Commands::Serve {
            host,
            port,
            data_dir,
            ui_dir,
            no_warmup,
            open,
        } => {
            serve(
                host,
                port,
                data_dir.as_deref(),
                ui_dir.as_deref(),
                no_warmup,
                open,
            )
            .await
        }
        Commands::Translate {
            input,
            out,
            title,
            from_page,
            to_page,
            force,
            json,
        } => translate(input, out, title, from_page, to_page, force, json).await,
        Commands::Health { json } => health(json).await,
        Commands::Models { json } => Ok(models(json)),
    }
}

async fn serve(
    host: Option<String>,
    port: Option<u16>,
    data_dir: Option<&Path>,
    ui_dir: Option<&Path>,
    no_warmup: bool,
    open_browser: bool,
) -> anyhow::Result<ExitCode> {
    let mut cfg = config_with_overrides(data_dir, ui_dir);
    if let Some(h) = host {
        cfg.host = h;
    }
    if let Some(p) = port {
        cfg.port = p;
    }
    cfg.ensure_dirs()?;
    let store = Store::open(&cfg.db_path())?;
    // Deferred: the server (health/library/glossary) stays usable even when
    // ONNX models are missing; page jobs then fail per-page with a clear
    // error instead of the whole server refusing to start.
    let engine = PageEngine::load_deferred(cfg.clone(), store.clone())?;
    if !engine.models_loaded() {
        tracing::warn!(
            "some ONNX models are not loaded; translation jobs will fail until models are installed (see `translate-jap models`)"
        );
    }
    let jobs = JobManager::new(store.clone(), engine.clone());
    let jobs_for_shutdown = jobs.clone();

    if !no_warmup {
        let ollama = engine.ollama().clone();
        tokio::spawn(async move {
            match ollama.warmup().await {
                Ok(()) => tracing::info!("ollama warmup complete"),
                Err(e) => tracing::warn!(error = %e, "ollama warmup failed (continuing)"),
            }
        });
    }

    let state = AppState {
        config: cfg.clone(),
        store,
        engine,
        jobs,
    };
    let app = api::router(state);

    let bind = format!("{}:{}", cfg.host, cfg.port);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    let url = format!("http://{bind}");
    tracing::info!(url = %url, data_dir = %cfg.data_dir.display(), "listening");

    if open_browser {
        #[cfg(target_os = "macos")]
        {
            match std::process::Command::new("open").arg(&url).spawn() {
                Ok(_) => tracing::info!(url = %url, "opened browser"),
                Err(e) => tracing::warn!(error = %e, "failed to open browser"),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            tracing::warn!("--open is only supported on macOS");
        }
    }

    let shutdown = async move {
        #[cfg(unix)]
        {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                res = async {
                    match sigterm.as_mut() {
                        Some(sig) => sig.recv().await,
                        None => std::future::pending::<Option<()>>().await,
                    }
                } => { let _ = res; }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        // Gracefully cancel all running translation jobs before shutdown.
        // This ensures each job receives the cancellation signal, DB status
        // is updated to `Cancelled`, and `JobCancelled` events are emitted
        // via SSE before the process exits.
        jobs_for_shutdown.cancel_all();
    };
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(ExitCode::SUCCESS)
}

fn format_event(event: &JobEvent) -> String {
    match event {
        JobEvent::JobStarted { total, .. } => format!("job started ({total} pages)"),
        JobEvent::PageStarted { page, .. } => format!("page {} started", page + 1),
        JobEvent::PageOcr {
            page, regions, ms, ..
        } => {
            format!("page {} ocr done ({regions} regions, {ms} ms)", page + 1)
        }
        JobEvent::PageTranslated {
            page,
            regions,
            cache_hit,
            ms,
            ..
        } => format!(
            "page {} translated ({regions} regions, cache_hit={cache_hit}, {ms} ms)",
            page + 1
        ),
        JobEvent::PageRendered { page, ms, .. } => {
            format!("page {} rendered ({ms} ms)", page + 1)
        }
        JobEvent::PageFailed { page, error, .. } => format!("page {} FAILED: {error}", page + 1),
        JobEvent::JobDone {
            done, failed, ms, ..
        } => {
            format!("job done ({done} ok, {failed} failed, {ms} ms)")
        }
        JobEvent::JobCancelled { .. } => "job cancelled".to_string(),
        JobEvent::JobFailed { error, .. } => format!("job FAILED: {error}"),
    }
}

async fn translate(
    input: PathBuf,
    out: Option<PathBuf>,
    title: Option<String>,
    from_page: Option<i32>,
    to_page: Option<i32>,
    force: bool,
    json: bool,
) -> anyhow::Result<ExitCode> {
    let cfg = AppConfig::from_env();
    cfg.ensure_dirs()?;
    let store = Store::open(&cfg.db_path())?;

    let book = ingest::ingest_path(&cfg, &store, &input, title)?;
    let page_count = book.page_count as i32;
    // CLI --from/--to are 1-based inclusive; engine uses 0-based idx.
    let (from_idx, to_idx) = page_range_1based(from_page, to_page, page_count);

    let engine = PageEngine::load(cfg.clone(), store.clone())?;
    let cancel = CancellationToken::new();

    let (sender, mut receiver) = broadcast::channel::<JobEvent>(256);
    let progress_task = tokio::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => eprintln!("[{}] {}", event.event_type(), format_event(&event)),
                Err(broadcast::error::RecvError::Closed) => break,
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    eprintln!("(progress lagged, skipped {n} events)");
                }
            }
        }
    });

    // Ctrl-C cancels the batch instead of killing the process outright.
    let cancel_for_signal = cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        cancel_for_signal.cancel();
    });

    let opts = PageOptions {
        force,
        skip_inpaint: false,
    };
    let summary = engine
        .translate_book(
            &book.id,
            from_idx,
            to_idx,
            &opts,
            &cancel,
            Some(sender.clone()),
        )
        .await;
    drop(sender);
    let _ = progress_task.await;
    let summary = summary?;

    // ---- Output artifacts ----
    let out_dir = out.unwrap_or_else(|| cfg.outputs_dir().join(&book.id));
    let pages_dir = out_dir.join("pages");
    std::fs::create_dir_all(&pages_dir)?;

    let detail = store.get_book_detail(&book.id)?;
    let range_pages: Vec<translate_jap_core::Page> = detail
        .pages
        .iter()
        .filter(|p| p.idx >= from_idx && p.idx <= to_idx)
        .cloned()
        .collect();
    let (page_docs, cbz_entries) = collect_output_pages(&cfg, &store, &range_pages, &pages_dir)?;

    let doc = render::TranslationDocument {
        title: book.title.clone(),
        generated_at: translate_jap_core::now_unix(),
        source: book.source_path.clone(),
        pages: page_docs,
    };
    let md = render::document_to_markdown(&doc);
    let html = render::document_to_html(&doc);
    let doc_json = serde_json::to_string_pretty(&doc)?;
    std::fs::write(out_dir.join("translation.json"), &doc_json)?;
    std::fs::write(out_dir.join("translation.md"), &md)?;
    std::fs::write(out_dir.join("translation.html"), &html)?;

    let mut entries = cbz_entries;
    entries.push(("translation.html".to_string(), html.clone().into_bytes()));
    entries.push(("translation.md".to_string(), md.clone().into_bytes()));
    entries.push((
        "translation.json".to_string(),
        doc_json.clone().into_bytes(),
    ));
    let cbz_path = out_dir.join("translated.cbz");
    render::export_cbz(&entries, &cbz_path)?;

    // ---- Summary / exit code ----
    let cache_hits = summary
        .timings
        .iter()
        .filter(|t| t.cache_hit_translate)
        .count();
    let total_ms: u64 = summary.timings.iter().map(|t| t.timings.total_ms).sum();

    if json {
        println!("{}", serde_json::to_string(&summary)?);
    } else {
        println!("book: {} ({})", book.title, book.id);
        println!(
            "pages: {} attempted, {} done, {} failed",
            summary.total, summary.done, summary.failed
        );
        println!("translation cache hits: {cache_hits}");
        println!("total page time: {total_ms} ms");
        println!("output: {}", out_dir.display());
        println!("cbz:    {}", cbz_path.display());
    }

    if summary.failed > 0 {
        Ok(ExitCode::from(2))
    } else if summary.cancelled {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

async fn health(json: bool) -> anyhow::Result<ExitCode> {
    let cfg = AppConfig::from_env();
    let client = ollama_client(&cfg);
    let h = client.health().await;
    let (_paths, missing, models_value) = model_status(&cfg);
    let ollama_value = serde_json::json!({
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
    });

    if json {
        let _ = missing;
        println!(
            "{}",
            serde_json::json!({
                "status": if h.ok { "ok" } else { "degraded" },
                "ollama": ollama_value,
                "models": models_value,
                "data_dir": cfg.data_dir.display().to_string(),
                "version": env!("CARGO_PKG_VERSION"),
            })
        );
    } else {
        println!("status:      {}", if h.ok { "ok" } else { "degraded" });
        println!("ollama:      {}", if h.ok { "ok" } else { "DOWN" });
        println!("base_url:    {}", h.base_url);
        println!("model:       {}", h.model);
        println!("loaded:      {}", if h.model_loaded { "yes" } else { "no" });
        if let Some(v) = &h.ollama_version {
            println!("ollama ver:  {v}");
        }
        if let Some(p) = &h.processor {
            println!("processor:   {p}");
        }
        if let Some(e) = &h.error {
            println!("ollama err:  {e}");
        }
        let ready = models_value["ready"].as_bool().unwrap_or(false);
        println!(
            "models:      {}",
            if ready {
                "ready".to_string()
            } else {
                format!("MISSING ({})", models_value["missing"])
            }
        );
        println!("data_dir:    {}", cfg.data_dir.display());
    }
    Ok(ExitCode::SUCCESS)
}

fn models(json: bool) -> ExitCode {
    let cfg = AppConfig::from_env();
    let (paths, missing, value) = model_status(&cfg);
    if json {
        println!("{value}");
    } else {
        println!("models_dir: {}", cfg.models_dir.display());
        print_file_line("detector", &paths.detector);
        print_file_line("ocr encoder", &paths.ocr_dir.join("encoder_model.onnx"));
        print_file_line("ocr decoder", &paths.ocr_dir.join("decoder_model.onnx"));
        print_file_line("ocr vocab", &paths.ocr_dir.join("vocab.txt"));
        print_file_line("lama", &paths.lama);
        if missing.is_empty() {
            println!("status: ready");
        } else {
            println!("status: MISSING {} file(s):", missing.len());
            for p in &missing {
                println!("  - {}", p.display());
            }
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn translate_cli_args_parse_from_to_force_json() {
        let cli = Cli::try_parse_from([
            "translate-jap",
            "translate",
            "in.cbz",
            "--from",
            "2",
            "--to",
            "3",
            "--force",
            "--json",
        ])
        .unwrap();
        match cli.command {
            Commands::Translate {
                from_page,
                to_page,
                force,
                json,
                ..
            } => {
                assert_eq!(from_page, Some(2));
                assert_eq!(to_page, Some(3));
                assert!(force && json);
            }
            other => panic!("expected Translate, got {other:?}"),
        }
    }

    #[test]
    fn page_range_1based_converts_and_clamps() {
        assert_eq!(page_range_1based(None, None, 3), (0, 2));
        assert_eq!(page_range_1based(Some(2), Some(3), 5), (1, 2));
        assert_eq!(
            page_range_1based(Some(9), None, 3),
            (2, 2),
            "from beyond last clamps"
        );
        assert_eq!(
            page_range_1based(Some(0), Some(0), 4),
            (0, 0),
            "1-based 0 clamps to first"
        );
        // Inverted range (from > to): swap rule makes (3, 1) become (0, 2)
        assert_eq!(
            page_range_1based(Some(3), Some(1), 5),
            (0, 2),
            "inverted range swaps to (0,2)"
        );
        assert_eq!(page_range_1based(None, None, 0), (0, 0), "empty book");
    }
}

/// Convert CLI 1-based inclusive `--from`/`--to` page numbers into the
/// engine's 0-based inclusive idx range, clamped to the book.
fn page_range_1based(from: Option<i32>, to: Option<i32>, page_count: i32) -> (i32, i32) {
    if page_count <= 0 {
        return (0, 0);
    }
    let max = page_count - 1;
    let mut from_idx = from.map(|n| (n - 1).clamp(0, max)).unwrap_or(0);
    let mut to_idx = to.map(|n| (n - 1).clamp(0, max)).unwrap_or(max);
    // Consistent clamp/swap rule: if from > to (inverted range), swap them.
    // This makes CLI and API behavior consistent: both swap when the range is reversed.
    if from_idx > to_idx {
        std::mem::swap(&mut from_idx, &mut to_idx);
    }
    (from_idx, to_idx)
}

/// Output image chosen for one page in the CLI artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PageOutputPlan {
    /// Rendered translation already on disk.
    Translated(PathBuf),
    /// No usable translation: the page's source image is used instead.
    OriginalFallback(PathBuf),
}

/// Choose a page's output image: the rendered translation when it exists,
/// otherwise the original source image, otherwise nothing.
fn plan_page_output(translated: Option<&Path>, original: &Path) -> Option<PageOutputPlan> {
    if let Some(t) = translated {
        if t.is_file() {
            return Some(PageOutputPlan::Translated(t.to_path_buf()));
        }
    }
    if original.is_file() {
        return Some(PageOutputPlan::OriginalFallback(original.to_path_buf()));
    }
    None
}

/// Encode a source page as WebP with the renderer's encoder, so fallback
/// pages match the quality of rendered pages.
fn original_fallback_webp(original: &Path) -> anyhow::Result<Vec<u8>> {
    let img = image::open(original)?.to_rgb8();
    Ok(render::encode_webp(&img)?)
}

/// Build the document pages and CBZ entries for `pages` (already filtered to
/// the requested range, in order) and write each page image to `pages_dir`.
///
/// Pages without a rendered translation fall back to their source image so no
/// page disappears from the deliverables; their regions keep the JP text with
/// an empty KO. Pages with neither image are skipped with a warning.
/// Rendered page documents plus the `(file name, bytes)` entries for the archive.
type OutputPages = (Vec<render::PageDocument>, Vec<(String, Vec<u8>)>);

fn collect_output_pages(
    cfg: &AppConfig,
    store: &Store,
    pages: &[translate_jap_core::Page],
    pages_dir: &Path,
) -> anyhow::Result<OutputPages> {
    let mut docs = Vec::new();
    let mut entries = Vec::new();
    for page in pages {
        let translated_abs = page
            .translated_path
            .as_deref()
            .map(|rel| cfg.resolve_data_path(rel));
        let original_abs = cfg.resolve_data_path(&page.image_path);
        let Some(plan) = plan_page_output(translated_abs.as_deref(), &original_abs) else {
            tracing::warn!(
                page_idx = page.idx,
                "no translated or source image; page omitted from outputs"
            );
            continue;
        };
        let bytes = match &plan {
            PageOutputPlan::Translated(src) => std::fs::read(src)?,
            PageOutputPlan::OriginalFallback(src) => {
                tracing::warn!(
                    page_idx = page.idx,
                    "page has no rendered translation; using source image"
                );
                original_fallback_webp(src)?
            }
        };
        let name = format!("{:03}.webp", page.idx + 1);
        std::fs::write(pages_dir.join(&name), &bytes)?;
        entries.push((name.clone(), bytes));

        let regions = store.list_regions(&page.id)?;
        docs.push(render::PageDocument {
            page_idx: page.idx,
            page_number: page.idx + 1,
            original_file: Some(
                Path::new(&page.image_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| page.image_path.clone()),
            ),
            translated_file: Some(format!("pages/{name}")),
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
    Ok((docs, entries))
}

fn print_file_line(label: &str, path: &Path) {
    if path.is_file() {
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        println!("{label:<12} {} ({size} bytes)", path.display());
    } else {
        println!("{label:<12} {} (missing)", path.display());
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use translate_jap_core::{BBox, PageStatus, RegionClass};
    use translate_jap_server::store::{NewRegion, RegionPatch, Store as ServerStore};

    fn unique_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tj-out-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_png(path: &Path, w: u32, h: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 40])
        });
        img.save_with_format(path, image::ImageFormat::Png).unwrap();
    }

    #[test]
    fn plan_page_output_prefers_translated_then_original_then_none() {
        let dir = unique_dir("plan");
        let translated = dir.join("t.webp");
        let original = dir.join("o.png");
        std::fs::write(&original, b"orig").unwrap();
        // Translated file absent -> original fallback.
        assert_eq!(
            plan_page_output(Some(&translated), &original),
            Some(PageOutputPlan::OriginalFallback(original.clone()))
        );
        // Translated file present -> translated wins.
        std::fs::write(&translated, b"tr").unwrap();
        assert_eq!(
            plan_page_output(Some(&translated), &original),
            Some(PageOutputPlan::Translated(translated.clone()))
        );
        // No translated path at all -> original fallback.
        assert_eq!(
            plan_page_output(None, &original),
            Some(PageOutputPlan::OriginalFallback(original.clone()))
        );
        // Nothing usable -> skipped.
        let missing = dir.join("missing.png");
        assert_eq!(plan_page_output(None, &missing), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn original_fallback_webp_keeps_dimensions_and_is_webp() {
        let dir = unique_dir("fallback");
        let src = dir.join("src.png");
        write_png(&src, 37, 23);
        let bytes = original_fallback_webp(&src).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF", "must be a RIFF/WebP container");
        assert_eq!(&bytes[8..12], b"WEBP");
        let decoded = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), (37, 23));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_output_includes_untranslated_page_with_original_fallback() {
        let root = unique_dir("collect");
        let cfg = AppConfig {
            data_dir: root.join("data"),
            ..AppConfig::default()
        };
        let store = ServerStore::open_in_memory().unwrap();
        let book = store.create_book("Fallback Book", None).unwrap();

        // Page 0: translated output exists.
        let rel0 = format!("books/{}/pages/000.png", book.id);
        write_png(&cfg.resolve_data_path(&rel0), 20, 30);
        let p0 = store.insert_page_parts(&book.id, 0, &rel0, 20, 30).unwrap();
        let tr_rel = format!("books/{}/translated/000.webp", book.id);
        let tr_abs = cfg.resolve_data_path(&tr_rel);
        std::fs::create_dir_all(tr_abs.parent().unwrap()).unwrap();
        std::fs::write(&tr_abs, b"RIFFtranslated").unwrap();
        store
            .update_page_rendered(
                &p0.id,
                &tr_rel,
                &format!("books/{}/thumbs/000.webp", book.id),
            )
            .unwrap();
        store
            .upsert_regions(
                &p0.id,
                &[NewRegion::new(
                    0,
                    BBox::new(0.0, 0.0, 5.0, 5.0),
                    RegionClass::Speech,
                )],
            )
            .unwrap();

        // Page 1: translation failed (no translated_path), source still on disk.
        let rel1 = format!("books/{}/pages/001.png", book.id);
        write_png(&cfg.resolve_data_path(&rel1), 37, 23);
        let p1 = store.insert_page_parts(&book.id, 1, &rel1, 37, 23).unwrap();
        store
            .update_page_status(
                &p1.id,
                PageStatus::Failed,
                Some("llm error: validation failed".to_string()),
            )
            .unwrap();
        let regions1 = store
            .upsert_regions(
                &p1.id,
                &[NewRegion::new(
                    0,
                    BBox::new(1.0, 1.0, 9.0, 9.0),
                    RegionClass::Narration,
                )],
            )
            .unwrap();
        store
            .update_region(
                &regions1[0].id,
                &RegionPatch {
                    jp: Some(Some("日本語".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();

        // Page 2: neither translated output nor source file -> skipped.
        let p2 = store
            .insert_page_parts(
                &book.id,
                2,
                &format!("books/{}/pages/002.png", book.id),
                10,
                10,
            )
            .unwrap();

        let pages = store.list_pages(&book.id).unwrap();
        let pages_dir = root.join("out").join("pages");
        std::fs::create_dir_all(&pages_dir).unwrap();
        let (docs, entries) = collect_output_pages(&cfg, &store, &pages, &pages_dir).unwrap();

        // Every page with a source image appears, in order, exactly once.
        let idxs: Vec<i32> = docs.iter().map(|d| d.page_idx).collect();
        assert_eq!(
            idxs,
            vec![0, 1],
            "failed page must not be dropped; page 2 has no image"
        );
        let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["001.webp", "002.webp"]);
        assert!(
            pages_dir.join("002.webp").is_file(),
            "fallback image written as pages/NNN.webp"
        );
        let fallback = image::load_from_memory(&entries[1].1).unwrap().to_rgb8();
        assert_eq!(fallback.dimensions(), (37, 23));

        // Document: fallback page keeps its jp text with empty ko.
        assert_eq!(docs[1].page_number, 2);
        assert_eq!(docs[1].regions.len(), 1);
        assert_eq!(docs[1].regions[0].jp, "日本語");
        assert_eq!(docs[1].regions[0].ko, "");
        assert_eq!(docs[1].translated_file.as_deref(), Some("pages/002.webp"));
        assert_eq!(docs[0].translated_file.as_deref(), Some("pages/001.webp"));

        assert_eq!(p2.idx, 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
