//! Rendering, image encoding, and document export for translated manga pages.

mod document;
mod error;
mod export;
mod layout;
mod render;
mod types;

pub use document::{
    document_to_html, document_to_markdown, PageDocument, RegionDocument, TranslationDocument,
};
pub use error::{RenderError, Result};
pub use export::export_cbz;
pub use render::{encode_png, encode_webp, render_page, thumbnail};
pub use types::{RenderOptions, RenderRegion};
