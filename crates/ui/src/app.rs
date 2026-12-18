//! Leptos CSR views: Library, Viewer/Editor (with SSE progress panel),
//! and Glossary. Routing is hash-based (`#/`, `#/books/{id}?job={id}`,
//! `#/glossary`) so it works with the server's static SPA fallback.

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{EventSource, File, MessageEvent};

use crate::api;
use crate::types::*;

/// Global error toast/banner signal.
type Toast = RwSignal<Option<String>>;

// ---------------------------------------------------------------------------
// routing helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Route {
    Library,
    Book(String, Option<String>),
    Glossary,
}

fn parse_hash(hash: &str) -> Route {
    let h = hash.strip_prefix('#').unwrap_or(hash);
    let (path, query) = match h.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (h, None),
    };
    if path == "/glossary" {
        return Route::Glossary;
    }
    if let Some(rest) = path.strip_prefix("/books/") {
        let id = rest.trim_end_matches('/').to_string();
        if !id.is_empty() && !id.contains('/') {
            let job = query.and_then(|q| {
                q.split('&').find_map(|pair| {
                    pair.strip_prefix("job=").map(|v| v.to_string())
                })
            });
            return Route::Book(id, job);
        }
    }
    Route::Library
}

fn parse_route() -> Route {
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default();
    parse_hash(&hash)
}

fn navigate(hash: &str) {
    if let Some(w) = web_sys::window() {
        let target = hash.strip_prefix('#').unwrap_or(hash);
        let _ = w.location().set_hash(target);
    }
}

// ---------------------------------------------------------------------------
// small helpers
// ---------------------------------------------------------------------------

fn set_error(toast: Toast, msg: impl Into<String>) {
    toast.set(Some(msg.into()));
}

fn now_ms() -> u64 {
    (js_sys::Date::now() as u64).max(1)
}

fn bump(sig: RwSignal<u64>) {
    sig.update(|v| *v += 1);
}

fn bump_buster(sig: RwSignal<u64>) {
    sig.set(now_ms());
}

/// Map the viewer editor font-size field to PATCH `font_size`.
///
/// Save always edits this field: blank/whitespace → explicit JSON `null`
/// (`Some(None)`), a valid number → that value, anything else → validation error.
/// Outer `None` (omit the key) is for call sites that leave font_size unchanged.
fn edit_font_size_for_patch(raw: &str) -> Result<Option<Option<f32>>, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(Some(None));
    }
    let v: f32 = t
        .parse()
        .map_err(|_| "폰트 크기가 숫자가 아닙니다".to_string())?;
    Ok(Some(Some(v)))
}

/// Parse a 1-based page input into a 0-based idx (`None` when empty).
fn parse_page_input(s: &str, label: &str) -> Result<Option<i32>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let n: i32 = t
        .parse()
        .map_err(|_| format!("{label} 페이지 번호가 숫자가 아닙니다"))?;
    if n < 1 {
        return Err(format!("{label} 페이지 번호는 1 이상이어야 합니다"));
    }
    Ok(Some(n - 1))
}

fn parse_page_range(from_s: &str, to_s: &str) -> Result<(Option<i32>, Option<i32>), String> {
    let from = parse_page_input(from_s, "시작")?;
    let to = parse_page_input(to_s, "끝")?;
    if let (Some(f), Some(t)) = (from, to) {
        if f > t {
            return Err("시작 페이지가 끝 페이지보다 큽니다".to_string());
        }
    }
    Ok((from, to))
}

/// Start a translate job and publish its id to `job_sig` (progress panel).
fn start_translate_job(
    book_id: String,
    req: TranslateRequest,
    job_sig: RwSignal<Option<String>>,
    toast: Toast,
) {
    leptos::task::spawn_local(async move {
        match api::start_translate(&book_id, &req).await {
            Ok(resp) => job_sig.set(Some(resp.job_id)),
            Err(e) => set_error(toast, format!("번역 시작 실패: {e}")),
        }
    });
}

fn push_log(lines: &mut Vec<String>, line: String) {
    lines.push(line);
    let excess = lines.len().saturating_sub(200);
    if excess > 0 {
        lines.drain(0..excess);
    }
}

fn file_list_files(list: &web_sys::FileList) -> Vec<File> {
    let mut out = Vec::new();
    let len = list.length();
    for i in 0..len {
        if let Some(f) = list.item(i) {
            out.push(f);
        }
    }
    out
}

fn job_status_label(status: &str) -> &'static str {
    match status {
        "queued" => "대기 중",
        "running" => "진행 중",
        "done" => "완료",
        "failed" => "실패",
        "cancelled" => "취소됨",
        _ => "알 수 없음",
    }
}

/// Minimum touch target size (px) for region overlay hit areas.
/// `region_hit_box` expands the hit box to at least 44x44 in the same
/// pixel units as the bbox mapping (original page pixels). The CSS
/// `.region-hit` rule additionally enforces a 44x44 CSS-pixel floor in
/// the rendered page frame.
pub const MIN_REGION_TOUCH_TARGET: f32 = 44.0;

/// CSS `left/top/width/height` (in %) for a pixel box
/// (x1, y1, x2, y2).
fn pixel_box_style(x1: f32, y1: f32, x2: f32, y2: f32, page_width: u32, page_height: u32) -> String {
    let w = page_width.max(1) as f32;
    let h = page_height.max(1) as f32;
    let width = (x2 - x1).max(0.0);
    let height = (y2 - y1).max(0.0);
    format!(
        "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%",
        x1 / w * 100.0,
        y1 / h * 100.0,
        width / w * 100.0,
        height / h * 100.0,
    )
}

/// CSS `left/top/width/height` (in %) for a region overlay box.
/// Pixel coordinates come from the original page image; a zero page size
/// is clamped to 1px so the result is always finite.
fn region_box_style(bbox: &BBox, page_width: u32, page_height: u32) -> String {
    pixel_box_style(bbox.x1, bbox.y1, bbox.x2, bbox.y2, page_width, page_height)
}

/// Compute the touch hit box for a region overlay in original page
/// pixel coordinates. The visual box is preserved; when either dimension
/// is smaller than [`MIN_REGION_TOUCH_TARGET`], the hit box is expanded
/// by the shortfall split evenly around the visual box, so both
/// dimensions are at least [`MIN_REGION_TOUCH_TARGET`].
fn region_hit_box(bbox: &BBox) -> (f32, f32, f32, f32) {
    let x1 = bbox.x1;
    let y1 = bbox.y1;
    let x2 = if bbox.x2 > x1 { bbox.x2 } else { x1 };
    let y2 = if bbox.y2 > y1 { bbox.y2 } else { y1 };
    let width = x2 - x1;
    let height = y2 - y1;
    if width >= MIN_REGION_TOUCH_TARGET && height >= MIN_REGION_TOUCH_TARGET {
        return (x1, y1, x2, y2);
    }
    let dx = ((MIN_REGION_TOUCH_TARGET - width) / 2.0).max(0.0);
    let dy = ((MIN_REGION_TOUCH_TARGET - height) / 2.0).max(0.0);
    (x1 - dx, y1 - dy, x2 + dx, y2 + dy)
}

/// CSS `left/top/width/height` (in %) for a region overlay's touch hit
/// area. The visual box (see [`region_box_style`]) is unchanged; the hit
/// area is the visual box expanded to at least
/// [`MIN_REGION_TOUCH_TARGET`] in both dimensions.
fn region_hit_box_style(bbox: &BBox, page_width: u32, page_height: u32) -> String {
    let (x1, y1, x2, y2) = region_hit_box(bbox);
    pixel_box_style(x1, y1, x2, y2, page_width, page_height)
}

/// `aria-valuenow` for a progress bar: the percent, clamped to 0..=100.
fn progress_aria_valuenow(percent: u32) -> u32 {
    percent.min(100)
}

/// Current progress percent for a progress bar backed by an optional
/// job snapshot (0 when no job is loaded).
fn progress_percent_or_zero(job: Option<&Job>) -> u32 {
    match job {
        Some(j) => j.progress_percent(),
        None => 0,
    }
}

/// Case-insensitive glossary filter match. An empty/whitespace query
/// matches every entry.
fn glossary_matches(entry: &GlossaryEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    entry.src.to_lowercase().contains(&q)
        || entry.dst.to_lowercase().contains(&q)
        || entry.scope.to_lowercase().contains(&q)
        || entry
            .note
            .as_deref()
            .map(|n| n.to_lowercase().contains(&q))
            .unwrap_or(false)
}

fn page_status_label(status: &str) -> &'static str {
    match status {
        "pending" => "대기",
        "ocr_done" => "OCR 완료",
        "translated" => "번역 완료",
        "rendered" => "렌더 완료",
        "failed" => "실패",
        _ => "알 수 없음",
    }
}

// ---------------------------------------------------------------------------
// App shell
// ---------------------------------------------------------------------------

#[component]
pub fn App() -> impl IntoView {
    let route = RwSignal::new(parse_route());
    let toast: Toast = RwSignal::new(None);
    let health = RwSignal::new(None::<String>);

    // Re-parse the hash route whenever the hash changes. The app root lives
    // for the whole page lifetime, so the closure is intentionally leaked.
    if let Some(win) = web_sys::window() {
        let cb: Closure<dyn FnMut(web_sys::Event)> =
            Closure::new(move |_: web_sys::Event| {
                route.set(parse_route());
            });
        let _ = win.add_event_listener_with_callback("hashchange", cb.as_ref().unchecked_ref());
        std::mem::forget(cb);
    }

    // One-shot server health probe for the nav/footer status line.
    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            match api::health().await {
                Ok(v) => {
                    let status = v
                        .get("status")
                        .and_then(|s| s.as_str())
                        .unwrap_or("ok")
                        .to_string();
                    let ollama_ok = v
                        .get("ollama")
                        .and_then(|o| o.get("ok"))
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    health.set(Some(format!(
                        "서버 {status} · Ollama {}",
                        if ollama_ok { "연결됨" } else { "미연결" }
                    )));
                }
                Err(e) => health.set(Some(format!("서버 미연결 ({e})"))),
            }
        });
    });

    view! {
        <header class="global-nav">
            <a class="brand" href="#/">"translate-jap"</a>
            <a class="nav-link" href="#/">"서재"</a>
            <a class="nav-link" href="#/glossary">"용어집"</a>
            <span class="spacer"></span>
            <span class="nav-status">
                {move || health.get().unwrap_or_else(|| "연결 확인 중…".to_string())}
            </span>
        </header>

        <Show when=move || toast.get().is_some()>
            <div class="banner-error">
                <span>{move || toast.get().unwrap_or_default()}</span>
                <button
                    type="button"
                    class="btn btn-pearl btn-small"
                    on:click=move |_| toast.set(None)
                >
                    "닫기"
                </button>
            </div>
        </Show>

        {move || match route.get() {
            Route::Library => view! { <LibraryPage toast=toast /> }.into_any(),
            Route::Book(id, job) => {
                view! { <ViewerPage book_id=id initial_job=job toast=toast /> }.into_any()
            }
            Route::Glossary => view! { <GlossaryPage toast=toast /> }.into_any(),
        }}

        <footer class="footer">
            <div class="container-narrow">
                <p class="body-strong">"translate-jap"</p>
                <p class="caption">"일본 만화 OCR · 번역 · 인페인팅 · 조판 파이프라인"</p>
                <p class="fine-print">
                    {move || {
                        health.get().unwrap_or_else(|| "연결 확인 중…".to_string())
                    }}
                    " · Leptos CSR"
                </p>
            </div>
        </footer>
    }
}

// ---------------------------------------------------------------------------
// Book card
// ---------------------------------------------------------------------------

#[component]
fn BookCard(book: Book, toast: Toast) -> impl IntoView {
    let from_input = RwSignal::new(String::new());
    let to_input = RwSignal::new(String::new());
    let force = RwSignal::new(false);
    let busy = RwSignal::new(false);

    let book_id = book.id.clone();
    let href = format!("#/books/{}", book.id);
    let title = book.title.clone();
    let cover_url = book
        .cover_page_id
        .clone()
        .map(|cid| format!("/api/pages/{cid}/image/thumb"));
    let has_cover = cover_url.is_some();
    let cover_src = cover_url.unwrap_or_default();
    let cover_alt = title.clone();
    let pct = book.progress_percent();
    let bar_style = format!("width:{pct}%");
    let meta_line = format!(
        "{} / {}페이지 번역됨 · {}%",
        book.translated_count, book.page_count, pct
    );
    let page_meta = format!("{}페이지", book.page_count);

    let on_translate = {
        let book_id = book_id.clone();
        move |_| {
            let (f, t) = match parse_page_range(&from_input.get(), &to_input.get()) {
                Ok(v) => v,
                Err(e) => {
                    set_error(toast, e);
                    return;
                }
            };
            busy.set(true);
            let bid = book_id.clone();
            let force_val = force.get();
            leptos::task::spawn_local(async move {
                let req = TranslateRequest {
                    from: f,
                    to: t,
                    force: if force_val { Some(true) } else { None },
                };
                match api::start_translate(&bid, &req).await {
                    Ok(resp) => {
                        busy.set(false);
                        navigate(&format!("#/books/{bid}?job={}", resp.job_id));
                    }
                    Err(e) => {
                        busy.set(false);
                        set_error(toast, format!("번역 시작 실패: {e}"));
                    }
                }
            });
        }
    };

    view! {
        <article class="card book-card">
            <Show
                when=move || has_cover
                fallback=move || {
                    view! { <div class="cover-placeholder">"표지 없음"</div> }
                }
            >
                <img
                    class="cover-img"
                    src=cover_src.clone()
                    alt=cover_alt.clone()
                />
            </Show>
            <p class="book-title">{title}</p>
            <p class="caption num">{page_meta}</p>
            <div>
                <div class="row-between">
                    <span class="caption">"진행률"</span>
                    <span class="caption num">{meta_line}</span>
                </div>
                <div
                    class="progress-track"
                    role="progressbar"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=move || progress_aria_valuenow(pct)
                    aria-label="서재 진행률"
                >
                    <div class="progress-fill" style=bar_style></div>
                </div>
            </div>
            <div class="range-row">
                <input
                    class="input input-sm num"
                    type="text"
                    inputmode="numeric"
                    placeholder="시작"
                    aria-label="시작 페이지 (1부터)"
                    prop:value=move || from_input.get()
                    on:input=move |ev| from_input.set(event_target_value(&ev))
                />
                <span class="caption">"페이지부터"</span>
                <input
                    class="input input-sm num"
                    type="text"
                    inputmode="numeric"
                    placeholder="끝"
                    aria-label="끝 페이지 (1부터)"
                    prop:value=move || to_input.get()
                    on:input=move |ev| to_input.set(event_target_value(&ev))
                />
                <span class="caption">"까지"</span>
            </div>
            <label class="check-row">
                <input
                    type="checkbox"
                    prop:checked=move || force.get()
                    on:change=move |ev| force.set(event_target_checked(&ev))
                />
                "강제로 다시 번역"
            </label>
            <div class="row-between">
                <a class="text-link" href=href>"열기"</a>
                <button
                    type="button"
                    class="btn btn-primary btn-small"
                    disabled=move || busy.get()
                    on:click=on_translate
                >
                    "번역 시작"
                </button>
            </div>
        </article>
    }
}

// ---------------------------------------------------------------------------
// Library
// ---------------------------------------------------------------------------

#[component]
fn LibraryPage(toast: Toast) -> impl IntoView {
    let books = RwSignal::new(Vec::<Book>::new());
    let loading = RwSignal::new(true);
    let refresh_tick = RwSignal::new(0u64);
    let path_input = RwSignal::new(String::new());
    let title_input = RwSignal::new(String::new());
    let file_names = RwSignal::new(Vec::<String>::new());
    let dropped_files = RwSignal::new(Vec::<File>::new());
    let dropped_names = RwSignal::new(Vec::<String>::new());
    let drag_over = RwSignal::new(false);
    let busy = RwSignal::new(false);

    Effect::new(move |_| {
        let _ = refresh_tick.get();
        leptos::task::spawn_local(async move {
            match api::list_books().await {
                Ok(list) => {
                    books.set(list);
                    loading.set(false);
                }
                Err(e) => {
                    loading.set(false);
                    set_error(toast, format!("서재를 불러오지 못했습니다: {e}"));
                }
            }
        });
    });

    let on_register = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let title_opt = {
            let t = title_input.get();
            let t = t.trim().to_string();
            if t.is_empty() { None } else { Some(t) }
        };
        let path_val = path_input.get();
        if !path_val.trim().is_empty() {
            busy.set(true);
            leptos::task::spawn_local(async move {
                match api::create_book_by_path(path_val.trim(), title_opt).await {
                    Ok(book) => {
                        busy.set(false);
                        navigate(&format!("#/books/{}", book.id));
                    }
                    Err(e) => {
                        busy.set(false);
                        set_error(toast, format!("책 등록 실패: {e}"));
                    }
                }
            });
            return;
        }
        // Multipart upload: DOM file input + dropped files.
        let mut files: Vec<File> = Vec::new();
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if let Some(el) = doc.get_element_by_id("book-files") {
                if let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>() {
                    if let Some(list) = input.files() {
                        files.extend(file_list_files(&list));
                    }
                }
            }
        }
        files.extend(dropped_files.get());
        if files.is_empty() {
            set_error(toast, "파일을 선택하거나 서버 경로를 입력하세요");
            return;
        }
        let form = match web_sys::FormData::new() {
            Ok(f) => f,
            Err(_) => {
                set_error(toast, "업로드 폼을 만들지 못했습니다");
                return;
            }
        };
        if files.len() == 1 {
            let f = &files[0];
            let blob: web_sys::Blob = f.clone().unchecked_into();
            let _ = form.append_with_blob_and_filename("file", &blob, &f.name());
        } else {
            for f in &files {
                let blob: web_sys::Blob = f.clone().unchecked_into();
                let _ = form.append_with_blob_and_filename("files", &blob, &f.name());
            }
        }
        if let Some(t) = &title_opt {
            let _ = form.append_with_str("title", t);
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::create_book_multipart(form).await {
                Ok(book) => {
                    busy.set(false);
                    navigate(&format!("#/books/{}", book.id));
                }
                Err(e) => {
                    busy.set(false);
                    set_error(toast, format!("업로드 실패: {e}"));
                }
            }
        });
    };

    let scroll_to_register = move |_| {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("register"))
        {
            el.scroll_into_view();
        }
    };

    view! {
        <main>
            <section class="tile tile-white hero">
                <div class="container-narrow">
                    <h1>"만화를, 한국어로."</h1>
                    <p class="lead">"일본 만화를 읽고, 한국어로 조판합니다."</p>
                    <div class="row center-row mt-lg">
                        <button type="button" class="btn btn-primary" on:click=scroll_to_register>
                            "새 책 등록"
                        </button>
                    </div>
                </div>
            </section>

            <section class="tile tile-parchment" id="register">
                <div class="container-narrow stack">
                    <div>
                        <h2 class="section-title">"새 책 등록"</h2>
                        <p class="section-sub">
                            "서버의 로컬 경로, ZIP/CBZ 파일, 또는 이미지 파일로 책을 등록합니다."
                        </p>
                    </div>
                    <div class="card">
                        <form class="stack" on:submit=on_register>
                            <div class="field">
                                <label for="book-path">"서버 경로"</label>
                                <input
                                    id="book-path"
                                    class="input"
                                    type="text"
                                    placeholder="/Users/me/Downloads/책 폴더 또는 .zip 경로"
                                    prop:value=move || path_input.get()
                                    on:input=move |ev| path_input.set(event_target_value(&ev))
                                />
                            </div>
                            <div class="field">
                                <label for="book-title">"제목 (선택)"</label>
                                <input
                                    id="book-title"
                                    class="input"
                                    type="text"
                                    placeholder="비워 두면 파일/폴더 이름으로 등록됩니다"
                                    prop:value=move || title_input.get()
                                    on:input=move |ev| title_input.set(event_target_value(&ev))
                                />
                            </div>
                            <label
                                class="dropzone"
                                class:drag-over=move || drag_over.get()
                                on:dragover=move |ev: web_sys::DragEvent| {
                                    ev.prevent_default();
                                    drag_over.set(true);
                                }
                                on:dragleave=move |_| drag_over.set(false)
                                on:drop=move |ev: web_sys::DragEvent| {
                                    ev.prevent_default();
                                    drag_over.set(false);
                                    if let Some(dt) = ev.data_transfer() {
                                        if let Some(list) = dt.files() {
                                            let files = file_list_files(&list);
                                            dropped_names.set(
                                                files.iter().map(|f| f.name()).collect(),
                                            );
                                            dropped_files.set(files);
                                        }
                                    }
                                }
                            >
                                <input
                                    id="book-files"
                                    type="file"
                                    accept=".zip,.cbz,image/*"
                                    multiple
                                    on:change=move |ev| {
                                        if let Some(input) = ev
                                            .target()
                                            .and_then(|t| {
                                                t.dyn_into::<web_sys::HtmlInputElement>().ok()
                                            })
                                        {
                                            if let Some(list) = input.files() {
                                                file_names.set(
                                                    file_list_files(&list)
                                                        .iter()
                                                        .map(|f| f.name())
                                                        .collect(),
                                                );
                                            }
                                        }
                                    }
                                />
                                <span class="dropzone-line">
                                    "ZIP/CBZ 또는 이미지 파일을 끌어다 놓거나 클릭해 선택하세요"
                                </span>
                                <span class="dropzone-line caption">
                                    ".zip · .cbz · jpg/png/webp 등 · 여러 장 가능"
                                </span>
                            </label>
                            <Show when=move || !file_names.get().is_empty()>
                                <p class="caption">
                                    {move || {
                                        format!("선택됨: {}", file_names.get().join(", "))
                                    }}
                                </p>
                            </Show>
                            <Show when=move || !dropped_names.get().is_empty()>
                                <p class="caption">
                                    {move || {
                                        format!("드롭됨: {}", dropped_names.get().join(", "))
                                    }}
                                </p>
                            </Show>
                            <div class="row">
                                <button
                                    type="submit"
                                    class="btn btn-primary"
                                    disabled=move || busy.get()
                                >
                                    "등록하기"
                                </button>
                                <span class="caption">
                                    "경로를 입력하면 경로로, 파일을 선택하면 파일로 등록됩니다."
                                </span>
                            </div>
                        </form>
                    </div>
                </div>
            </section>

            <section class="tile tile-white">
                <div class="container stack">
                    <div class="row-between">
                        <h2 class="section-title">"서재"</h2>
                        <button
                            type="button"
                            class="btn btn-pearl btn-small"
                            on:click=move |_| bump(refresh_tick)
                        >
                            "새로고침"
                        </button>
                    </div>
                    <Show when=move || loading.get()>
                        <p class="caption">"책 목록을 불러오는 중…"</p>
                    </Show>
                    <Show when=move || !loading.get() && books.get().is_empty()>
                        <div class="card">
                            <p class="body-strong">"아직 등록된 책이 없습니다"</p>
                            <p class="caption">
                                "위의 폼에서 폴더/ZIP 경로를 입력하거나 파일을 업로드해 첫 책을 등록하세요."
                            </p>
                        </div>
                    </Show>
                    <div class="books-grid">
                        <For
                            each=move || books.get()
                            key=|b: &Book| b.id.clone()
                            children=move |book: Book| {
                                view! { <BookCard book=book toast=toast /> }
                            }
                        />
                    </div>
                </div>
            </section>
        </main>
    }
}

// ---------------------------------------------------------------------------
// Progress panel (SSE)
// ---------------------------------------------------------------------------

fn refresh_job(job: RwSignal<Option<Job>>) {
    let Some(cur) = job.get() else { return };
    let id = cur.id.clone();
    leptos::task::spawn_local(async move {
        if let Ok(j) = api::get_job(&id).await {
            job.set(Some(j));
        }
    });
}

fn handle_job_event(
    evt: JobEvent,
    job: RwSignal<Option<Job>>,
    logs: RwSignal<Vec<String>>,
    failed: RwSignal<Vec<FailedPage>>,
    refresh_tick: RwSignal<u64>,
    buster: RwSignal<u64>,
) {
    logs.update(|v| push_log(v, evt.describe()));
    match &evt {
        JobEvent::JobStarted { total, .. } => {
            job.update(|jo| {
                if let Some(j) = jo {
                    j.total = *total;
                    if j.status == "queued" {
                        j.status = "running".to_string();
                    }
                }
            });
        }
        JobEvent::PageStarted { page, .. } => {
            job.update(|jo| {
                if let Some(j) = jo {
                    j.current_page = Some(*page);
                    if j.status == "queued" {
                        j.status = "running".to_string();
                    }
                }
            });
        }
        JobEvent::PageOcr { .. } | JobEvent::PageTranslated { .. } => {}
        JobEvent::PageRendered { page_id, .. } => {
            failed.update(|f| f.retain(|x| x.page_id != *page_id));
            bump_buster(buster);
            bump(refresh_tick);
            refresh_job(job);
        }
        JobEvent::PageFailed { page, page_id, error } => {
            failed.update(|f| {
                f.retain(|x| x.page_id != *page_id);
                f.push(FailedPage {
                    page: *page,
                    page_id: page_id.clone(),
                    error: error.clone(),
                });
            });
            bump(refresh_tick);
            refresh_job(job);
        }
        JobEvent::JobDone { done, failed: failed_count, .. } => {
            job.update(|jo| {
                if let Some(j) = jo {
                    j.done = *done;
                    j.failed = *failed_count;
                    j.status = "done".to_string();
                    j.current_page = None;
                }
            });
            bump_buster(buster);
            bump(refresh_tick);
            refresh_job(job);
        }
        JobEvent::JobCancelled { .. } => {
            job.update(|jo| {
                if let Some(j) = jo {
                    j.status = "cancelled".to_string();
                    j.current_page = None;
                }
            });
            bump(refresh_tick);
        }
        JobEvent::JobFailed { error, .. } => {
            job.update(|jo| {
                if let Some(j) = jo {
                    j.status = "failed".to_string();
                    j.error = Some(error.clone());
                    j.current_page = None;
                }
            });
            bump(refresh_tick);
        }
    }
}

fn export_book_action(
    book_id: String,
    format: String,
    url_sig: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    toast: Toast,
) {
    leptos::task::spawn_local(async move {
        match api::export_book(&book_id, &format).await {
            Ok(resp) => {
                notice.set(Some(format!("내보내기 완료 ({format}): {}", resp.url)));
                if let Some(w) = web_sys::window() {
                    let _ = w.open_with_url(&resp.url);
                }
                url_sig.set(Some(resp.url));
            }
            Err(e) => set_error(toast, format!("내보내기 실패: {e}")),
        }
    });
}

#[component]
fn ProgressPanel(
    job_id: RwSignal<Option<String>>,
    failed: RwSignal<Vec<FailedPage>>,
    refresh_tick: RwSignal<u64>,
    buster: RwSignal<u64>,
    toast: Toast,
) -> impl IntoView {
    let job = RwSignal::new(None::<Job>);
    let logs = RwSignal::new(Vec::<String>::new());

    Effect::new(move |_| {
        let Some(jid) = job_id.get() else { return };
        // Initial snapshot.
        {
            let jid_fetch = jid.clone();
            let job_fetch = job;
            let logs_fetch = logs;
            leptos::task::spawn_local(async move {
                match api::get_job(&jid_fetch).await {
                    Ok(j) => job_fetch.set(Some(j)),
                    Err(e) => {
                        logs_fetch.update(|v| push_log(v, format!("작업 상태 조회 실패: {e}")))
                    }
                }
            });
        }
        let url = format!("/api/jobs/{jid}/events");
        let es = match EventSource::new(&url) {
            Ok(es) => es,
            Err(_) => {
                logs.update(|v| push_log(v, "진행 이벤트(SSE) 연결에 실패했습니다".into()));
                return;
            }
        };
        let mut closures: Vec<Closure<dyn FnMut(MessageEvent)>> = Vec::new();
        let mut err_closures: Vec<Closure<dyn FnMut(web_sys::Event)>> = Vec::new();
        for name in [
            "job.started",
            "page.started",
            "page.ocr",
            "page.translated",
            "page.rendered",
            "page.failed",
            "job.done",
            "job.cancelled",
            "job.failed",
        ] {
            let logs_c = logs;
            let job_c = job;
            let failed_c = failed;
            let tick_c = refresh_tick;
            let buster_c = buster;
            let es_c = es.clone();
            let cb = Closure::new(move |ev: MessageEvent| {
                let Some(data) = ev.data().as_string() else { return };
                match serde_json::from_str::<JobEvent>(&data) {
                    Ok(evt) => {
                        let terminal = evt.is_terminal();
                        handle_job_event(evt, job_c, logs_c, failed_c, tick_c, buster_c);
                        if terminal {
                            es_c.close();
                        }
                    }
                    Err(_) => {
                        logs_c.update(|v| push_log(v, format!("이벤트 해석 실패: {data}")))
                    }
                }
            });
            if es
                .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
                .is_ok()
            {
                closures.push(cb);
            }
        }
        {
            let logs_e = logs;
            let err_cb = Closure::new(move |_: web_sys::Event| {
                logs_e.update(|v| push_log(v, "SSE 연결이 종료되었습니다".into()))
            });
            if es.add_event_listener_with_callback(
                "error",
                err_cb.as_ref().unchecked_ref(),
            ).is_ok()
            {
                err_closures.push(err_cb);
            }
        }
        // `Closure<dyn FnMut>` is not Send/Sync, so it cannot be captured by
        // `on_cleanup` (which requires Send + Sync). The listeners are
        // detached when the EventSource is closed; the Rust-side closure
        // objects are intentionally leaked (one job's worth, tiny).
        std::mem::forget(closures);
        std::mem::forget(err_closures);
        on_cleanup(move || {
            es.close();
        });
    });

    // Failed-page retries read `book_id` back from the Job snapshot at
    // click time, so the list closures need no extra String capture.
    view! {
        <Show when=move || job_id.get().is_some()>
            <section class="card" aria-label="진행 상황">
                <div class="row-between">
                    <h3 class="panel-title" style="margin-bottom:0">"진행 상황"</h3>
                    <span
                        class="badge"
                        class:badge-running=move || {
                            job.get().map(|j| j.status == "running").unwrap_or(false)
                        }
                        class:badge-failed=move || {
                            job.get().map(|j| j.status == "failed").unwrap_or(false)
                        }
                    >
                        {move || {
                            job.get()
                                .map(|j| job_status_label(&j.status).to_string())
                                .unwrap_or_else(|| "연결 중…".to_string())
                        }}
                    </span>
                </div>
                <div class="stack mt-md">
                    <div
                        class="progress-track"
                        role="progressbar"
                        aria-valuemin="0"
                        aria-valuemax="100"
                        aria-valuenow=move || progress_percent_or_zero(job.get().as_ref())
                        aria-label="작업 진행률"
                    >
                        <div
                            class="progress-fill"
                            style=move || {
                                format!(
                                    "width:{}%",
                                    progress_percent_or_zero(job.get().as_ref())
                                )
                            }
                        ></div>
                    </div>
                    <p class="caption num">
                        {move || match job.get() {
                            Some(j) => {
                                let cur = j
                                    .current_page
                                    .map(|p| format!(" · 현재 {}페이지", p + 1))
                                    .unwrap_or_default();
                                format!(
                                    "완료 {}/{} · 실패 {} · {}{}",
                                    j.done,
                                    j.total,
                                    j.failed,
                                    j.progress_percent(),
                                    cur
                                )
                            }
                            None => "작업 정보를 불러오는 중…".to_string(),
                        }}
                    </p>
                    <Show when=move || {
                        job.get().and_then(|j| j.error).map(|e| !e.is_empty()).unwrap_or(false)
                    }>
                        <p class="error-text">
                            {move || {
                                job.get()
                                    .and_then(|j| j.error)
                                    .unwrap_or_else(|| "작업 오류".to_string())
                            }}
                        </p>
                    </Show>
                    <div class="row">
                        <Show when=move || {
                            !job.get().map(|j| j.is_terminal()).unwrap_or(true)
                        }>
                            <button
                                type="button"
                                class="btn btn-dark btn-small"
                                on:click=move |_| {
                                    if let Some(id) = job_id.get() {
                                        leptos::task::spawn_local(async move {
                                            if let Err(e) = api::cancel_job(&id).await {
                                                set_error(
                                                    toast,
                                                    format!("작업 취소 실패: {e}"),
                                                );
                                            }
                                        });
                                    }
                                }
                            >
                                "취소"
                            </button>
                        </Show>
                        <button
                            type="button"
                            class="btn btn-pearl btn-small"
                            on:click=move |_| {
                                job.set(None);
                                job_id.set(None);
                            }
                        >
                            "닫기"
                        </button>
                    </div>
                    <p class="caption-strong">"이벤트 로그"</p>
                    <div class="log-box">
                        <Show when=move || logs.get().is_empty()>
                            <p class="log-line">"이벤트 대기 중…"</p>
                        </Show>
                        <For
                            each=move || {
                                logs.get()
                                    .into_iter()
                                    .enumerate()
                                    .collect::<Vec<(usize, String)>>()
                            }
                            key=|entry: &(usize, String)| entry.0
                            children=move |(_i, line): (usize, String)| {
                                view! { <div class="log-line">{line}</div> }
                            }
                        />
                    </div>
                    <Show when=move || !failed.get().is_empty()>
                        <div class="stack">
                            <p class="caption-strong">"실패한 페이지"</p>
                            <For
                                each=move || failed.get()
                                key=|f: &FailedPage| f.page_id.clone()
                                children=move |item: FailedPage| {
                                    let page_id = item.page_id.clone();
                                    let item_page = item.page;
                                    let line = format!(
                                        "{}페이지 실패: {}",
                                        item.page + 1,
                                        item.error
                                    );
                                    view! {
                                        <div class="failed-item">
                                            <p class="error-text">{line}</p>
                                            <div class="row mt-sm">
                                                <button
                                                    type="button"
                                                    class="text-link text-link-small"
                                                    on:click=move |_| {
                                                        let bid = job
                                                            .get()
                                                            .map(|j| j.book_id)
                                                            .unwrap_or_default();
                                                        start_translate_job(
                                                            bid,
                                                            TranslateRequest {
                                                                from: Some(item_page),
                                                                to: Some(item_page),
                                                                force: Some(true),
                                                            },
                                                            job_id,
                                                            toast,
                                                        )
                                                    }
                                                >
                                                    "재번역"
                                                </button>
                                                <button
                                                    type="button"
                                                    class="text-link text-link-small"
                                                    on:click={
                                                        let pid = page_id.clone();
                                                        move |_| {
                                                            let pid2 = pid.clone();
                                                            leptos::task::spawn_local(
                                                                async move {
                                                                    match api::rerender_page(
                                                                        &pid2,
                                                                    ).await
                                                                    {
                                                                        Ok(_) => {
                                                                            failed.update(
                                                                                |f| {
                                                                                    f.retain(
                                                                                        |x| {
                                                                                            x.page_id
                                                                                                != pid2
                                                                                        },
                                                                                    )
                                                                                },
                                                                            );
                                                                            bump_buster(buster);
                                                                            bump(refresh_tick);
                                                                        }
                                                                        Err(e) => set_error(
                                                                            toast,
                                                                            format!(
                                                                                "재렌더 실패: {e}"
                                                                            ),
                                                                        ),
                                                                    }
                                                                },
                                                            );
                                                        }
                                                    }
                                                >
                                                    "재렌더"
                                                </button>
                                            </div>
                                        </div>
                                    }
                                }
                            />
                        </div>
                    </Show>
                </div>
            </section>
        </Show>
    }
}

// ---------------------------------------------------------------------------
// Viewer / Editor
// ---------------------------------------------------------------------------

#[component]
fn ViewerPage(
    book_id: String,
    initial_job: Option<String>,
    toast: Toast,
) -> impl IntoView {
    let book_detail = RwSignal::new(None::<BookDetail>);
    let page_detail = RwSignal::new(None::<PageDetail>);
    let selected_idx = RwSignal::new(0i32);
    let refresh_tick = RwSignal::new(0u64);
    let buster = RwSignal::new(0u64);
    let show_translated = RwSignal::new(true);
    let edit_mode = RwSignal::new(false);
    let selected_region = RwSignal::new(None::<String>);
    let edit_ko = RwSignal::new(String::new());
    let edit_font = RwSignal::new(String::new());
    let job_id = RwSignal::new(initial_job);
    let failed = RwSignal::new(Vec::<FailedPage>::new());
    let busy = RwSignal::new(false);
    let notice = RwSignal::new(None::<String>);
    let export_url = RwSignal::new(None::<String>);

    // Load book (+pages) on mount / refresh_tick changes.
    {
        let bid = book_id.clone();
        Effect::new(move |_| {
            let _ = refresh_tick.get();
            let bid2 = bid.clone();
            leptos::task::spawn_local(async move {
                match api::get_book(&bid2).await {
                    Ok(d) => book_detail.set(Some(d)),
                    Err(e) => {
                        set_error(toast, format!("책을 불러오지 못했습니다: {e}"))
                    }
                }
            });
        });
    }

    // Load the selected page detail whenever the selection/book changes.
    Effect::new(move |_| {
        let _ = refresh_tick.get();
        let idx = selected_idx.get();
        let Some(detail) = book_detail.get() else { return };
        if detail.pages.is_empty() {
            return;
        }
        let mut pages = detail.pages.clone();
        pages.sort_by_key(|p| p.idx);
        let page = pages
            .iter()
            .find(|p| p.idx == idx)
            .cloned()
            .unwrap_or_else(|| pages[0].clone());
        if page.idx != idx {
            selected_idx.set(page.idx);
            return;
        }
        let pid = page.id.clone();
        leptos::task::spawn_local(async move {
            match api::get_page_detail(&pid).await {
                Ok(d) => page_detail.set(Some(d)),
                Err(e) => {
                    set_error(toast, format!("페이지를 불러오지 못했습니다: {e}"))
                }
            }
        });
    });

    // Sync edit fields when the selected region / page detail changes.
    Effect::new(move |_| {
        let Some(pd) = page_detail.get() else { return };
        let Some(rid) = selected_region.get() else { return };
        if let Some(r) = pd.regions.iter().find(|r| r.id == rid) {
            edit_ko.set(r.ko.clone().unwrap_or_default());
            edit_font.set(
                r.font_size
                    .map(|f| f.to_string())
                    .unwrap_or_default(),
            );
        }
    });

    let book_title = move || {
        book_detail
            .get()
            .map(|d| d.book.title)
            .unwrap_or_else(|| "책 불러오는 중…".to_string())
    };

    let main_image_src = move || match page_detail.get() {
        Some(pd) => {
            let kind = if edit_mode.get() {
                "original"
            } else if show_translated.get() && pd.page.has_translated() {
                "translated"
            } else {
                "original"
            };
            Some(format!(
                "/api/pages/{}/image/{}?t={}",
                pd.page.id,
                kind,
                buster.get()
            ))
        }
        None => None,
    };

    let bid_all = book_id.clone();
    let bid_cbz = book_id.clone();
    let bid_html = book_id.clone();
    let bid_md = book_id.clone();
    let bid_json = book_id.clone();

    view! {
        <main>
            <div class="sub-nav">
                <a class="text-link" href="#/">"‹ 서재"</a>
                <span class="sub-title">{book_title}</span>
                <span class="spacer"></span>
                <button
                    type="button"
                    class="btn btn-primary btn-small"
                    on:click=move |_| {
                        start_translate_job(
                            bid_all.clone(),
                            TranslateRequest::default(),
                            job_id,
                            toast,
                        )
                    }
                >
                    "전체 번역"
                </button>
            </div>

            <section class="viewer-shell">
                <div class="viewer-grid">
                    // Thumbnail strip (dark tile)
                    <aside class="thumb-strip on-dark" aria-label="페이지 목록">
                        <For
                            each=move || {
                                book_detail
                                    .get()
                                    .map(|d| {
                                        let mut pages = d.pages;
                                        pages.sort_by_key(|p| p.idx);
                                        pages
                                    })
                                    .unwrap_or_default()
                            }
                            key=|p: &Page| p.id.clone()
                            children=move |page: Page| {
                                let pid = page.id.clone();
                                let idx = page.idx;
                                let label = format!(
                                    "{} · {}",
                                    idx + 1,
                                    page_status_label(&page.status)
                                );
                                view! {
                                    <button
                                        type="button"
                                        class="thumb-btn"
                                        class:selected=move || selected_idx.get() == idx
                                        on:click=move |_| {
                                            selected_idx.set(idx);
                                            selected_region.set(None);
                                            notice.set(None);
                                        }
                                    >
                                        <img
                                            src=move || {
                                                format!(
                                                    "/api/pages/{pid}/image/thumb?t={}",
                                                    buster.get()
                                                )
                                            }
                                            alt=format!("{}페이지 썸네일", idx + 1)
                                        />
                                        <span class="thumb-label">{label}</span>
                                    </button>
                                }
                            }
                        />
                    </aside>

                    // Stage (dark tile)
                    <section class="stage on-dark" aria-label="페이지 뷰어">
                        <div class="stage-head">
                            <div class="toggle-group" role="group" aria-label="원본/번역 토글">
                                <button
                                    type="button"
                                    class="toggle-btn"
                                    class:active=move || !show_translated.get()
                                    on:click=move |_| show_translated.set(false)
                                >
                                    "원본"
                                </button>
                                <button
                                    type="button"
                                    class="toggle-btn"
                                    class:active=move || show_translated.get()
                                    on:click=move |_| show_translated.set(true)
                                >
                                    "번역"
                                </button>
                            </div>
                            <div class="toggle-group" role="group" aria-label="편집 모드 토글">
                                <button
                                    type="button"
                                    class="toggle-btn"
                                    class:active=move || edit_mode.get()
                                    on:click=move |_| {
                                        edit_mode.update(|v| *v = !*v);
                                        if !edit_mode.get() {
                                            selected_region.set(None);
                                        }
                                    }
                                >
                                    "편집 모드"
                                </button>
                            </div>
                        </div>

                        <div class="page-frame">
                            <Show
                                when=move || page_detail.get().is_some()
                                fallback=move || {
                                    view! {
                                        <p class="caption caption-on-dark">"페이지를 불러오는 중…"</p>
                                    }
                                }
                            >
                                {move || {
                                    view! {
                                        <img
                                            class="page-img"
                                            src=move || {
                                                main_image_src().unwrap_or_default()
                                            }
                                            alt=move || {
                                                page_detail
                                                    .get()
                                                    .map(|pd| format!("{}페이지", pd.page.idx + 1))
                                                    .unwrap_or_default()
                                            }
                                        />
                                    }
                                }}
                            </Show>
                            <Show when=move || edit_mode.get() && page_detail.get().is_some()>
                                {move || {
                                    view! {
                                        <For
                                            each=move || {
                                                page_detail
                                                    .get()
                                                    .map(|pd| pd.regions)
                                                    .unwrap_or_default()
                                            }
                                            key=|r: &Region| r.id.clone()
                                            children=move |region: Region| {
                                                let (w, h) = page_detail
                                                    .get()
                                                    .map(|pd| (pd.page.width, pd.page.height))
                                                    .unwrap_or((0, 0));
                                                let style =
                                                    region_box_style(&region.bbox, w, h);
                                                // Transparent expanded hit area: the
                                                // visual box (style above) is unchanged,
                                                // but the hit area is at least
                                                // MIN_REGION_TOUCH_TARGET in both dims.
                                                let hit_style =
                                                    region_hit_box_style(&region.bbox, w, h);
                                                let rid = region.id.clone();
                                                let rid_click = region.id.clone();
                                                let rid_click_hit = region.id.clone();
                                                let label = (region.idx + 1).to_string();
                                                view! {
                                                    <>
                                                        <button
                                                            type="button"
                                                            class="region-box"
                                                            class:selected=move || {
                                                                selected_region.get().as_deref()
                                                                    == Some(rid.as_str())
                                                            }
                                                            style=style
                                                            aria-label=format!("영역 {}", region.idx + 1)
                                                            on:click=move |_| {
                                                                selected_region.set(Some(rid_click.clone()));
                                                            }
                                                        >
                                                            <span class="region-index">{label}</span>
                                                        </button>
                                                        <div
                                                            class="region-hit"
                                                            style=hit_style
                                                            on:click=move |_| {
                                                                selected_region.set(Some(rid_click_hit.clone()));
                                                            }
                                                        ></div>
                                                    </>
                                                }
                                            }
                                        />
                                    }
                                }}
                            </Show>
                        </div>

                        <Show
                            when=move || {
                                show_translated.get()
                                    && !edit_mode.get()
                                    && page_detail
                                        .get()
                                        .map(|pd| !pd.page.has_translated())
                                        .unwrap_or(false)
                            }
                        >
                            <p class="caption caption-on-dark mt-md">
                                "아직 번역본이 없습니다. 원본을 표시합니다."
                            </p>
                        </Show>

                        <div class="stage-nav">
                            <button
                                type="button"
                                class="icon-btn"
                                aria-label="이전 페이지"
                                disabled=move || {
                                    let idx = selected_idx.get();
                                    book_detail
                                        .get()
                                        .map(|d| {
                                            d.pages.iter().map(|p| p.idx).min().map(|m| idx <= m).unwrap_or(true)
                                        })
                                        .unwrap_or(true)
                                }
                                on:click=move |_| {
                                    if let Some(d) = book_detail.get() {
                                        let mut pages = d.pages;
                                        pages.sort_by_key(|p| p.idx);
                                        if let Some(pos) =
                                            pages.iter().position(|p| p.idx == selected_idx.get())
                                        {
                                            if pos > 0 {
                                                selected_idx.set(pages[pos - 1].idx);
                                                selected_region.set(None);
                                            }
                                        }
                                    }
                                }
                            >
                                "‹"
                            </button>
                            <span class="caption caption-on-dark num">
                                {move || match page_detail.get() {
                                    Some(pd) => format!(
                                        "{} / {}페이지",
                                        pd.page.idx + 1,
                                        book_detail
                                            .get()
                                            .map(|d| d.pages.len())
                                            .unwrap_or(0)
                                    ),
                                    None => "…".to_string(),
                                }}
                            </span>
                            <button
                                type="button"
                                class="icon-btn"
                                aria-label="다음 페이지"
                                disabled=move || {
                                    let idx = selected_idx.get();
                                    book_detail
                                        .get()
                                        .map(|d| {
                                            d.pages.iter().map(|p| p.idx).max().map(|m| idx >= m).unwrap_or(true)
                                        })
                                        .unwrap_or(true)
                                }
                                on:click=move |_| {
                                    if let Some(d) = book_detail.get() {
                                        let mut pages = d.pages;
                                        pages.sort_by_key(|p| p.idx);
                                        if let Some(pos) =
                                            pages.iter().position(|p| p.idx == selected_idx.get())
                                        {
                                            if pos + 1 < pages.len() {
                                                selected_idx.set(pages[pos + 1].idx);
                                                selected_region.set(None);
                                            }
                                        }
                                    }
                                }
                            >
                                "›"
                            </button>
                        </div>
                    </section>

                    // Right column: progress + editor
                    <div class="side-stack">
                        <ProgressPanel
                            job_id=job_id
                            failed=failed
                            refresh_tick=refresh_tick
                            buster=buster
                            toast=toast
                        />

                        <section class="card" aria-label="편집 패널">
                            <h3 class="panel-title">"편집"</h3>
                            <Show
                                when=move || selected_region.get().is_some()
                                fallback=move || {
                                    view! {
                                        <p class="caption">
                                            "편집 모드를 켜고 페이지 위 영역 박스(번호 표시)를 클릭하면
                                            번역문을 수정할 수 있습니다."
                                        </p>
                                    }
                                }
                            >
                                {move || {
                                    let jp_text = page_detail
                                        .get()
                                        .and_then(|pd| {
                                            selected_region.get().and_then(|rid| {
                                                pd.regions
                                                    .iter()
                                                    .find(|r| r.id == rid)
                                                    .map(|r| {
                                                        (
                                                            r.jp.clone().unwrap_or_default(),
                                                            r.class.clone(),
                                                        )
                                                    })
                                            })
                                        })
                                        .unwrap_or_default();
                                    view! {
                                        <div class="stack">
                                            <div class="field">
                                                <span class="caption-strong">
                                                    "원문 (읽기 전용)"
                                                </span>
                                                <div class="jp-box">
                                                    {if jp_text.0.is_empty() {
                                                        "（원문 없음）".to_string()
                                                    } else {
                                                        jp_text.0.clone()
                                                    }}
                                                </div>
                                                <span class="caption">
                                                    {format!("종류: {}", jp_text.1)}
                                                </span>
                                            </div>
                                            <div class="field">
                                                <label for="region-ko">"번역문"</label>
                                                <textarea
                                                    id="region-ko"
                                                    class="textarea"
                                                    prop:value=move || edit_ko.get()
                                                    on:input=move |ev| {
                                                        edit_ko.set(event_target_value(&ev))
                                                    }
                                                ></textarea>
                                            </div>
                                            <div class="field">
                                                <label for="region-font">"폰트 크기 (선택)"</label>
                                                <input
                                                    id="region-font"
                                                    class="input num"
                                                    type="text"
                                                    inputmode="decimal"
                                                    placeholder="자동"
                                                    prop:value=move || edit_font.get()
                                                    on:input=move |ev| {
                                                        edit_font.set(event_target_value(&ev))
                                                    }
                                                />
                                            </div>
                                            <div class="row">
                                                <button
                                                    type="button"
                                                    class="btn btn-primary btn-small"
                                                    disabled=move || busy.get()
                                                    on:click=move |_| {
                                                        let Some(pd) = page_detail.get() else { return };
                                                        let Some(rid) = selected_region.get() else { return };
                                                        let font_size =
                                                            match edit_font_size_for_patch(
                                                                &edit_font.get(),
                                                            ) {
                                                                Ok(v) => v,
                                                                Err(msg) => {
                                                                    set_error(toast, msg);
                                                                    return;
                                                                }
                                                            };
                                                        let ko = edit_ko.get();
                                                        let pid = pd.page.id.clone();
                                                        busy.set(true);
                                                        notice.set(None);
                                                        leptos::task::spawn_local(async move {
                                                            let patch = PatchRegionRequest {
                                                                ko: Some(ko),
                                                                font_size,
                                                            };
                                                            match api::patch_region(&rid, &patch).await {
                                                                Ok(_) => {
                                                                    match api::rerender_page(&pid).await {
                                                                        Ok(d) => {
                                                                            page_detail.set(Some(d));
                                                                            bump_buster(buster);
                                                                            bump(refresh_tick);
                                                                            notice.set(Some(
                                                                                "저장하고 다시 렌더링했습니다"
                                                                                    .to_string(),
                                                                            ));
                                                                        }
                                                                        Err(e) => set_error(
                                                                            toast,
                                                                            format!("재렌더 실패: {e}"),
                                                                        ),
                                                                    }
                                                                }
                                                                Err(e) => set_error(
                                                                    toast,
                                                                    format!("저장 실패: {e}"),
                                                                ),
                                                            }
                                                            busy.set(false);
                                                        });
                                                    }
                                                >
                                                    "저장"
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn btn-ghost btn-small"
                                                    disabled=move || busy.get()
                                                    on:click=move |_| {
                                                        let Some(pd) = page_detail.get() else { return };
                                                        let Some(rid) = selected_region.get() else { return };
                                                        let pid = pd.page.id.clone();
                                                        busy.set(true);
                                                        notice.set(None);
                                                        leptos::task::spawn_local(async move {
                                                            let req = RetranslateRequest {
                                                                region_id: Some(rid),
                                                                force: None,
                                                            };
                                                            match api::retranslate_page(&pid, &req).await {
                                                                Ok(d) => {
                                                                    page_detail.set(Some(d));
                                                                    bump_buster(buster);
                                                                    bump(refresh_tick);
                                                                    notice.set(Some(
                                                                        "이 영역을 다시 번역했습니다"
                                                                            .to_string(),
                                                                    ));
                                                                }
                                                                Err(e) => set_error(
                                                                    toast,
                                                                    format!("재번역 실패: {e}"),
                                                                ),
                                                            }
                                                            busy.set(false);
                                                        });
                                                    }
                                                >
                                                    "이 영역만 재번역"
                                                </button>
                                            </div>
                                        </div>
                                    }
                                }}
                            </Show>

                            <Show when=move || notice.get().is_some()>
                                <p class="notice mt-sm">
                                    {move || notice.get().unwrap_or_default()}
                                </p>
                            </Show>

                            <div class="stack mt-lg">
                                <p class="caption-strong">"페이지 작업"</p>
                                <div class="row">
                                    <button
                                        type="button"
                                        class="btn btn-dark btn-small"
                                        disabled=move || busy.get()
                                        on:click=move |_| {
                                            let Some(pd) = page_detail.get() else { return };
                                            let pid = pd.page.id.clone();
                                            busy.set(true);
                                            notice.set(None);
                                            leptos::task::spawn_local(async move {
                                                match api::rerender_page(&pid).await {
                                                    Ok(d) => {
                                                        page_detail.set(Some(d));
                                                        bump_buster(buster);
                                                        bump(refresh_tick);
                                                        notice.set(Some(
                                                            "페이지를 다시 렌더링했습니다".to_string(),
                                                        ));
                                                    }
                                                    Err(e) => set_error(
                                                        toast,
                                                        format!("재렌더 실패: {e}"),
                                                    ),
                                                }
                                                busy.set(false);
                                            });
                                        }
                                    >
                                        "재렌더"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-pearl btn-small"
                                        disabled=move || busy.get()
                                        on:click=move |_| {
                                            let Some(pd) = page_detail.get() else { return };
                                            let idx = pd.page.idx;
                                            start_translate_job(
                                                book_id.clone(),
                                                TranslateRequest {
                                                    from: Some(idx),
                                                    to: Some(idx),
                                                    force: Some(true),
                                                },
                                                job_id,
                                                toast,
                                            );
                                        }
                                    >
                                        "이 페이지 번역"
                                    </button>
                                </div>
                                <p class="caption-strong">"내보내기"</p>
                                <div class="row">
                                    <button
                                        type="button"
                                        class="btn btn-pearl btn-small"
                                        on:click=move |_| {
                                            export_book_action(
                                                bid_cbz.clone(),
                                                "cbz".to_string(),
                                                export_url,
                                                notice,
                                                toast,
                                            )
                                        }
                                    >
                                        "CBZ"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-pearl btn-small"
                                        on:click=move |_| {
                                            export_book_action(
                                                bid_html.clone(),
                                                "html".to_string(),
                                                export_url,
                                                notice,
                                                toast,
                                            )
                                        }
                                    >
                                        "HTML"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-pearl btn-small"
                                        on:click=move |_| {
                                            export_book_action(
                                                bid_md.clone(),
                                                "markdown".to_string(),
                                                export_url,
                                                notice,
                                                toast,
                                            )
                                        }
                                    >
                                        "Markdown"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-pearl btn-small"
                                        on:click=move |_| {
                                            export_book_action(
                                                bid_json.clone(),
                                                "json".to_string(),
                                                export_url,
                                                notice,
                                                toast,
                                            )
                                        }
                                    >
                                        "JSON"
                                    </button>
                                </div>
                                <Show when=move || export_url.get().is_some()>
                                    <p class="caption export-url">
                                        <a
                                            class="text-link text-link-small"
                                            href=move || export_url.get().unwrap_or_default()
                                            target="_blank"
                                            rel="noreferrer"
                                        >
                                            "내보낸 파일 열기"
                                        </a>
                                    </p>
                                </Show>
                            </div>
                        </section>
                    </div>
                </div>
            </section>
        </main>
    }
}

// ---------------------------------------------------------------------------
// Glossary
// ---------------------------------------------------------------------------

#[component]
fn GlossaryPage(toast: Toast) -> impl IntoView {
    let entries = RwSignal::new(Vec::<GlossaryEntry>::new());
    let refresh_tick = RwSignal::new(0u64);
    let filter = RwSignal::new(String::new());
    let src = RwSignal::new(String::new());
    let dst = RwSignal::new(String::new());
    let scope = RwSignal::new("global".to_string());
    let note = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let notice = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        let _ = refresh_tick.get();
        leptos::task::spawn_local(async move {
            match api::list_glossary().await {
                Ok(list) => entries.set(list),
                Err(e) => set_error(toast, format!("용어집을 불러오지 못했습니다: {e}")),
            }
        });
    });

    let on_add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let src_val = src.get();
        let dst_val = dst.get();
        if src_val.trim().is_empty() || dst_val.trim().is_empty() {
            set_error(toast, "일본어와 한국어 용어를 모두 입력하세요");
            return;
        }
        let scope_val = {
            let s = scope.get();
            let s = s.trim().to_string();
            if s.is_empty() { "global".to_string() } else { s }
        };
        let note_val = {
            let n = note.get();
            let n = n.trim().to_string();
            if n.is_empty() { None } else { Some(n) }
        };
        busy.set(true);
        notice.set(None);
        leptos::task::spawn_local(async move {
            let req = CreateGlossaryRequest {
                src: src_val.trim().to_string(),
                dst: dst_val.trim().to_string(),
                scope: Some(scope_val),
                note: note_val,
            };
            match api::create_glossary(&req).await {
                Ok(entry) => {
                    src.set(String::new());
                    dst.set(String::new());
                    note.set(String::new());
                    notice.set(Some(format!("추가했습니다: {} → {}", entry.src, entry.dst)));
                    bump(refresh_tick);
                }
                Err(e) => set_error(toast, format!("용어 추가 실패: {e}")),
            }
            busy.set(false);
        });
    };

    let filtered_glossary = move || {
        let q = filter.get();
        entries
            .get()
            .into_iter()
            .filter(|e| glossary_matches(e, &q))
            .collect::<Vec<GlossaryEntry>>()
    };

    view! {
        <main class="tile tile-parchment">
            <div class="container-narrow stack">
                <div>
                    <h1 class="section-title">"용어집"</h1>
                    <p class="section-sub">"고유명사와 표현을 일관되게 번역합니다."</p>
                </div>

                <div class="card">
                    <form class="stack" on:submit=on_add>
                        <div class="row">
                            <div class="field input-grow">
                                <label for="gloss-src">"일본어"</label>
                                <input
                                    id="gloss-src"
                                    class="input"
                                    type="text"
                                    placeholder="山姫"
                                    prop:value=move || src.get()
                                    on:input=move |ev| src.set(event_target_value(&ev))
                                />
                            </div>
                            <span class="glossary-arrow" aria-hidden="true">"→"</span>
                            <div class="field input-grow">
                                <label for="gloss-dst">"한국어"</label>
                                <input
                                    id="gloss-dst"
                                    class="input"
                                    type="text"
                                    placeholder="산희"
                                    prop:value=move || dst.get()
                                    on:input=move |ev| dst.set(event_target_value(&ev))
                                />
                            </div>
                        </div>
                        <div class="row">
                            <div class="field">
                                <label for="gloss-scope">"범위"</label>
                                <input
                                    id="gloss-scope"
                                    class="input input-scope"
                                    type="text"
                                    placeholder="global 또는 책 ID"
                                    prop:value=move || scope.get()
                                    on:input=move |ev| scope.set(event_target_value(&ev))
                                />
                            </div>
                            <div class="field input-grow">
                                <label for="gloss-note">"메모 (선택)"</label>
                                <input
                                    id="gloss-note"
                                    class="input"
                                    type="text"
                                    prop:value=move || note.get()
                                    on:input=move |ev| note.set(event_target_value(&ev))
                                />
                            </div>
                            <button
                                type="submit"
                                class="btn btn-primary"
                                disabled=move || busy.get()
                            >
                                "추가"
                            </button>
                        </div>
                        <Show when=move || notice.get().is_some()>
                            <p class="notice">{move || notice.get().unwrap_or_default()}</p>
                        </Show>
                    </form>
                </div>

                <div class="field">
                    <label for="gloss-filter">"검색"</label>
                    <input
                        id="gloss-filter"
                        class="input"
                        type="text"
                        placeholder="일본어 · 한국어 · 범위 · 메모"
                        prop:value=move || filter.get()
                        on:input=move |ev| filter.set(event_target_value(&ev))
                    />
                </div>

                <div class="stack">
                    <For
                        each=move || filtered_glossary()
                        key=|e: &GlossaryEntry| e.id
                        children=move |entry: GlossaryEntry| {
                            let entry_id = entry.id;
                            let note_line = entry
                                .note
                                .clone()
                                .unwrap_or_default();
                            let has_note = !note_line.is_empty();
                            view! {
                                <div class="card glossary-item">
                                    <span class="body-strong">{entry.src}</span>
                                    <span class="glossary-arrow" aria-hidden="true">"→"</span>
                                    <span class="body-strong">{entry.dst}</span>
                                    <span class="badge">{entry.scope}</span>
                                    <Show when=move || has_note>
                                        <span class="caption">{note_line.clone()}</span>
                                    </Show>
                                    <span class="spacer"></span>
                                    <button
                                        type="button"
                                        class="text-link text-link-small"
                                        on:click=move |_| {
                                            leptos::task::spawn_local(async move {
                                                match api::delete_glossary(entry_id).await {
                                                    Ok(_) => bump(refresh_tick),
                                                    Err(e) => set_error(
                                                        toast,
                                                        format!("용어 삭제 실패: {e}"),
                                                    ),
                                                }
                                            });
                                        }
                                    >
                                        "삭제"
                                    </button>
                                </div>
                            }
                        }
                    />
                    <Show when=move || filtered_glossary().is_empty()>
                        <div class="card">
                            <p class="caption">"조건에 맞는 용어가 없습니다."</p>
                        </div>
                    </Show>
                </div>
            </div>
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(src: &str, dst: &str, scope: &str, note: Option<&str>) -> GlossaryEntry {
        GlossaryEntry {
            id: 1,
            src: src.to_string(),
            dst: dst.to_string(),
            scope: scope.to_string(),
            note: note.map(|n| n.to_string()),
        }
    }

    #[test]
    fn region_box_style_maps_pixels_to_percent() {
        let bbox = BBox { x1: 100.0, y1: 200.0, x2: 300.0, y2: 600.0 };
        assert_eq!(
            region_box_style(&bbox, 1000, 2000),
            "left:10.000%;top:10.000%;width:20.000%;height:20.000%"
        );
    }

    #[test]
    fn region_box_style_clamps_inverted_box_to_zero_size() {
        let bbox = BBox { x1: 500.0, y1: 500.0, x2: 100.0, y2: 100.0 };
        let style = region_box_style(&bbox, 1000, 1000);
        assert!(style.contains("width:0.000%"), "style={style}");
        assert!(style.contains("height:0.000%"), "style={style}");
    }

    #[test]
    fn region_box_style_zero_page_size_does_not_panic() {
        let bbox = BBox { x1: 0.0, y1: 0.0, x2: 0.0, y2: 0.0 };
        assert_eq!(
            region_box_style(&bbox, 0, 0),
            "left:0.000%;top:0.000%;width:0.000%;height:0.000%"
        );
    }

    #[test]
    fn glossary_matches_empty_query_matches_all() {
        let e = entry("山姫", "산희", "global", None);
        assert!(glossary_matches(&e, ""));
        assert!(glossary_matches(&e, "   "));
    }

    #[test]
    fn glossary_matches_is_case_insensitive_and_trims() {
        let e = entry("Yama", "산", "Global", None);
        assert!(glossary_matches(&e, " yama "));
        assert!(glossary_matches(&e, "GLOBAL"));
    }

    #[test]
    fn glossary_matches_checks_dst_scope_and_note() {
        let e = entry("山姫", "산희", "book-1", Some("주인공 이름"));
        assert!(glossary_matches(&e, "산희"));
        assert!(glossary_matches(&e, "book-1"));
        assert!(glossary_matches(&e, "주인공"));
        assert!(!glossary_matches(&e, "없는용어"));
    }

    #[test]
    fn edit_font_size_blank_and_whitespace_mean_explicit_null() {
        assert_eq!(edit_font_size_for_patch("").expect("empty"), Some(None));
        assert_eq!(edit_font_size_for_patch("   ").expect("blank"), Some(None));
        assert_eq!(edit_font_size_for_patch("\t\n").expect("ws"), Some(None));
    }

    #[test]
    fn edit_font_size_parses_numeric_value() {
        assert_eq!(edit_font_size_for_patch("32.5").expect("ok"), Some(Some(32.5)));
        assert_eq!(edit_font_size_for_patch(" 40 ").expect("ok"), Some(Some(40.0)));
    }

    #[test]
    fn edit_font_size_rejects_non_numeric() {
        let err = edit_font_size_for_patch("abc").expect_err("must fail");
        assert!(err.contains("숫자"), "got {err}");
    }

    #[test]
    fn edit_font_size_patch_serializes_blank_as_json_null() {
        let font_size = edit_font_size_for_patch("").expect("blank");
        let req = PatchRegionRequest {
            ko: Some("안녕".to_string()),
            font_size,
        };
        let v = serde_json::to_value(&req).expect("serialize");
        assert_eq!(v, serde_json::json!({"ko": "안녕", "font_size": null}));
    }

    #[test]
    fn parse_page_input_empty_means_none() {
        assert_eq!(parse_page_input("", "시작").expect("empty ok"), None);
        assert_eq!(parse_page_input("   ", "시작").expect("blank ok"), None);
    }

    #[test]
    fn parse_page_input_converts_one_based_to_zero_based() {
        assert_eq!(parse_page_input("1", "시작").expect("ok"), Some(0));
        assert_eq!(parse_page_input(" 3 ", "끝").expect("ok"), Some(2));
        assert_eq!(parse_page_input("36", "끝").expect("ok"), Some(35));
    }

    #[test]
    fn parse_page_input_rejects_zero_negative_and_text() {
        assert!(parse_page_input("0", "시작").is_err());
        assert!(parse_page_input("-1", "시작").is_err());
        assert!(parse_page_input("abc", "시작").is_err());
        assert!(parse_page_input("1.5", "시작").is_err());
    }

    #[test]
    fn parse_page_range_full_partial_and_inverted() {
        assert_eq!(
            parse_page_range("", "").expect("ok"),
            (None, None)
        );
        assert_eq!(
            parse_page_range("2", "5").expect("ok"),
            (Some(1), Some(4))
        );
        assert_eq!(
            parse_page_range("3", "").expect("ok"),
            (Some(2), None)
        );
        assert!(parse_page_range("5", "2").is_err());
    }

    #[test]
    fn parse_hash_library_variants() {
        for h in ["", "#", "#/", "#/unknown", "#/books"] {
            assert_eq!(parse_hash(h), Route::Library, "hash={h}");
        }
    }

    #[test]
    fn parse_hash_book_with_and_without_job() {
        assert_eq!(
            parse_hash("#/books/abc"),
            Route::Book("abc".to_string(), None)
        );
        assert_eq!(
            parse_hash("#/books/abc?job=j1"),
            Route::Book("abc".to_string(), Some("j1".to_string()))
        );
        assert_eq!(
            parse_hash("#/books/abc?x=1&job=j2"),
            Route::Book("abc".to_string(), Some("j2".to_string()))
        );
    }

    #[test]
    fn parse_hash_rejects_empty_and_nested_book_ids() {
        assert_eq!(parse_hash("#/books/"), Route::Library);
        assert_eq!(parse_hash("#/books/a/b"), Route::Library);
    }

    #[test]
    fn parse_hash_glossary() {
        assert_eq!(parse_hash("#/glossary"), Route::Glossary);
    }

    #[test]
    fn status_labels_cover_known_and_unknown() {
        assert_eq!(job_status_label("queued"), "대기 중");
        assert_eq!(job_status_label("running"), "진행 중");
        assert_eq!(job_status_label("done"), "완료");
        assert_eq!(job_status_label("weird"), "알 수 없음");
        assert_eq!(page_status_label("pending"), "대기");
        assert_eq!(page_status_label("ocr_done"), "OCR 완료");
        assert_eq!(page_status_label("rendered"), "렌더 완료");
        assert_eq!(page_status_label("weird"), "알 수 없음");
    }

    #[test]
    fn push_log_is_capped_and_keeps_recent_lines() {
        let mut lines: Vec<String> = Vec::new();
        for i in 0..205 {
            push_log(&mut lines, format!("l{i}"));
        }
        assert_eq!(lines.len(), 200);
        assert_eq!(lines[0], "l5");
        assert_eq!(lines[199], "l204");
    }

    // ---------- region hit target (min 44x44) ----------

    #[test]
    fn region_hit_box_expands_small_box_to_min_target() {
        let bbox = BBox {
            x1: 0.0,
            y1: 0.0,
            x2: 10.0,
            y2: 10.0,
        };
        let (x1, y1, x2, y2) = region_hit_box(&bbox);
        assert_eq!(x2 - x1, MIN_REGION_TOUCH_TARGET);
        assert_eq!(y2 - y1, MIN_REGION_TOUCH_TARGET);
        // Extra space is split evenly around the visual box.
        assert_eq!(x1, -17.0);
        assert_eq!(y1, -17.0);
        assert_eq!(x2, 27.0);
        assert_eq!(y2, 27.0);
    }

    #[test]
    fn region_hit_box_keeps_box_that_already_meets_target() {
        let bbox = BBox {
            x1: 0.0,
            y1: 0.0,
            x2: 100.0,
            y2: 100.0,
        };
        let (x1, y1, x2, y2) = region_hit_box(&bbox);
        assert_eq!((x1, y1, x2, y2), (0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn region_hit_box_zero_bbox_expands_to_min_target() {
        let bbox = BBox {
            x1: 0.0,
            y1: 0.0,
            x2: 0.0,
            y2: 0.0,
        };
        let (x1, y1, x2, y2) = region_hit_box(&bbox);
        assert_eq!(x2 - x1, MIN_REGION_TOUCH_TARGET);
        assert_eq!(y2 - y1, MIN_REGION_TOUCH_TARGET);
        assert_eq!(x1, -22.0);
        assert_eq!(y1, -22.0);
    }

    #[test]
    fn region_hit_box_style_expands_area_in_percent() {
        let bbox = BBox {
            x1: 0.0,
            y1: 0.0,
            x2: 10.0,
            y2: 10.0,
        };
        let style = region_hit_box_style(&bbox, 1000, 1000);
        assert_eq!(
            style,
            "left:-1.700%;top:-1.700%;width:4.400%;height:4.400%"
        );
    }

    #[test]
    fn region_hit_box_style_matches_visual_when_target_already_met() {
        let bbox = BBox {
            x1: 100.0,
            y1: 200.0,
            x2: 300.0,
            y2: 600.0,
        };
        let style = region_hit_box_style(&bbox, 1000, 2000);
        assert_eq!(
            style,
            "left:10.000%;top:10.000%;width:20.000%;height:20.000%"
        );
    }

    // ---------- progressbar ARIA ----------

    fn job_for_percent(total: usize, done: usize, failed: usize) -> Job {
        Job {
            id: "j1".to_string(),
            book_id: "b1".to_string(),
            from_idx: 0,
            to_idx: 0,
            status: "running".to_string(),
            created_at: 0,
            total,
            done,
            failed,
            current_page: None,
            error: None,
            finished_at: None,
        }
    }

    #[test]
    fn progress_aria_valuenow_clamps_to_max_100() {
        assert_eq!(progress_aria_valuenow(0), 0);
        assert_eq!(progress_aria_valuenow(37), 37);
        assert_eq!(progress_aria_valuenow(100), 100);
        assert_eq!(progress_aria_valuenow(250), 100);
    }

    #[test]
    fn progress_percent_or_zero_uses_job_percent_or_zero() {
        let j = job_for_percent(4, 1, 0);
        assert_eq!(progress_percent_or_zero(Some(&j)), 25);
        assert_eq!(progress_percent_or_zero(None), 0);
        let empty = job_for_percent(0, 0, 0);
        assert_eq!(progress_percent_or_zero(Some(&empty)), 0);
    }
}
