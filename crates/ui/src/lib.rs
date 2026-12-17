//! translate-jap-ui — Leptos 0.8 CSR frontend.
//!
//! The binary entry (`src/main.rs`) calls [`run`]; Trunk builds the
//! `translate-jap-ui` bin target for `wasm32-unknown-unknown`.

pub mod api;
pub mod app;
pub mod types;

/// Mount the SPA to `<body>` (CSR).
pub fn run() {
    let _ = console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
