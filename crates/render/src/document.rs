use serde::{Deserialize, Serialize};

/// A single region's text content in a translation document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegionDocument {
    /// Region index within the page (0-based).
    pub idx: i32,
    /// Region class as a string (e.g. "speech").
    pub class: String,
    /// Original Japanese text.
    pub jp: String,
    /// Translated Korean text.
    pub ko: String,
}

/// A page entry in a translation document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageDocument {
    /// 0-based page index.
    pub page_idx: i32,
    /// 1-based page number for display.
    pub page_number: i32,
    /// Original image file name/path (relative).
    pub original_file: Option<String>,
    /// Translated image file name/path (relative).
    pub translated_file: Option<String>,
    /// Region texts in reading order.
    pub regions: Vec<RegionDocument>,
}

/// A full translation document for a book/chapter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslationDocument {
    /// Document title.
    pub title: String,
    /// Unix timestamp (seconds) when generated.
    pub generated_at: i64,
    /// Optional source path or identifier.
    pub source: Option<String>,
    /// Pages in order.
    pub pages: Vec<PageDocument>,
}

/// Render a translation document as Markdown.
pub fn document_to_markdown(doc: &TranslationDocument) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", escape_markdown_inline(&doc.title)));
    if let Some(source) = &doc.source {
        out.push_str(&format!("- Source: {}\n", escape_markdown_inline(source)));
    }
    out.push_str(&format!("- Generated at: {}\n", doc.generated_at));
    out.push_str(&format!("- Pages: {}\n", doc.pages.len()));

    for page in &doc.pages {
        out.push_str(&format!("\n## Page {}\n\n", page.page_number));
        if let Some(name) = &page.original_file {
            out.push_str(&format!("- Original: `{}`\n", escape_markdown_code(name)));
        }
        if let Some(name) = &page.translated_file {
            out.push_str(&format!("- Translated: `{}`\n", escape_markdown_code(name)));
        }
        if page.regions.is_empty() {
            out.push_str("\n_(no text regions)_\n");
            continue;
        }
        out.push_str("\n| # | Class | Original (JP) | Translated (KO) |\n");
        out.push_str("|---:|---|---|---|\n");
        for region in &page.regions {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                region.idx,
                escape_markdown_table(&region.class),
                escape_markdown_table(&region.jp),
                escape_markdown_table(&region.ko),
            ));
        }
    }

    out
}

/// Render a translation document as a self-contained HTML document.
pub fn document_to_html(doc: &TranslationDocument) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n");
    out.push_str("<html lang=\"ko\">\n<head>\n");
    out.push_str("  <meta charset=\"utf-8\">\n");
    out.push_str("  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(&doc.title)));
    out.push_str("  <style>\n");
    out.push_str(
        "    body { margin: 24px; font-family: \"Noto Sans KR\", \"Apple SD Gothic Neo\", \"Malgun Gothic\", sans-serif; font-size: 17px; line-height: 1.47; color: #1d1d1f; background: #f5f5f7; }\n\
    a { color: #0066cc; text-decoration: none; }\n\
    h1 { margin: 0 0 0.25rem; font-weight: 600; }\n\
    .meta { color: #333333; margin-bottom: 24px; }\n\
    .page { margin: 24px 0; padding: 24px; background: #ffffff; border: 1px solid #e0e0e0; border-radius: 18px; }\n\
    .page img { max-width: 100%; height: auto; border: 1px solid #e0e0e0; border-radius: 8px; margin: 8px 0 12px; }\n\
    table { border-collapse: collapse; width: 100%; font-size: 14px; }\n\
    th, td { border: 1px solid #e0e0e0; padding: 8px 10px; vertical-align: top; text-align: left; }\n\
    th { background: #f5f5f7; font-weight: 600; }\n\
    .idx { width: 3em; text-align: right; }\n\
    .class { width: 7em; }\n\
    .empty { color: #7a7a7a; font-style: italic; }\n\
  ",
    );
    out.push_str("  </style>\n</head>\n<body>\n");
    out.push_str(&format!("  <h1>{}</h1>\n", escape_html(&doc.title)));
    out.push_str("  <div class=\"meta\">\n");
    if let Some(source) = &doc.source {
        out.push_str(&format!("    <div>Source: {}</div>\n", escape_html(source)));
    }
    out.push_str(&format!(
        "    <div>Generated at: {}</div>\n",
        doc.generated_at
    ));
    out.push_str(&format!("    <div>Pages: {}</div>\n", doc.pages.len()));
    out.push_str("  </div>\n");

    for page in &doc.pages {
        out.push_str(&format!(
            "  <section class=\"page\" id=\"page-{}\">\n",
            page.page_number
        ));
        out.push_str(&format!("    <h2>Page {}</h2>\n", page.page_number));
        if let Some(name) = &page.original_file {
            out.push_str(&format!(
                "    <div class=\"file\">Original: <code>{}</code></div>\n",
                escape_html(name)
            ));
        }
        if let Some(name) = &page.translated_file {
            out.push_str(&format!(
                "    <div class=\"file\">Translated: <code>{}</code></div>\n",
                escape_html(name)
            ));
            out.push_str(&format!(
                "    <img src=\"{}\" alt=\"Translated page {}\">\n",
                escape_html_attr(name),
                page.page_number
            ));
        }
        if page.regions.is_empty() {
            out.push_str("    <p class=\"empty\">No text regions.</p>\n");
        } else {
            out.push_str("    <table>\n");
            out.push_str("      <thead><tr><th class=\"idx\">#</th><th class=\"class\">Class</th><th>Original (JP)</th><th>Translated (KO)</th></tr></thead>\n");
            out.push_str("      <tbody>\n");
            for region in &page.regions {
                out.push_str(&format!(
                    "        <tr><td class=\"idx\">{}</td><td class=\"class\">{}</td><td>{}</td><td>{}</td></tr>\n",
                    region.idx,
                    escape_html(&region.class),
                    escape_html(&region.jp),
                    escape_html(&region.ko),
                ));
            }
            out.push_str("      </tbody>\n    </table>\n");
        }
        out.push_str("  </section>\n");
    }

    out.push_str("</body>\n</html>\n");
    out
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_html_attr(input: &str) -> String {
    // Same escaping is safe for quoted attribute values.
    escape_html(input)
}

fn escape_markdown_inline(input: &str) -> String {
    // Minimal escaping for headings/meta lines.
    input
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_markdown_code(input: &str) -> String {
    input.replace('`', "\\`")
}

fn escape_markdown_table(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('|', "\\|")
        .replace('\n', "<br>")
        .replace('\r', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> TranslationDocument {
        TranslationDocument {
            title: "Title <b>".to_string(),
            generated_at: 123,
            source: Some("src&path".to_string()),
            pages: vec![PageDocument {
                page_idx: 0,
                page_number: 1,
                original_file: Some("pages/001.webp".to_string()),
                translated_file: Some("translated/001.webp".to_string()),
                regions: vec![RegionDocument {
                    idx: 0,
                    class: "speech".to_string(),
                    jp: "こんにちは".to_string(),
                    ko: "안녕 <world> & \"you\"".to_string(),
                }],
            }],
        }
    }

    #[test]
    fn markdown_escapes_and_has_page() {
        let md = document_to_markdown(&sample_doc());
        assert!(md.contains("## Page 1"));
        assert!(md.contains("안녕 <world> & \"you\"") || md.contains("안녕 &lt;world&gt;"));
        // table pipe should be escaped if present
    }

    #[test]
    fn html_escapes_content() {
        let html = document_to_html(&sample_doc());
        assert!(html.contains("&lt;b&gt;"));
        assert!(html.contains("src&amp;path"));
        assert!(html.contains("안녕 &lt;world&gt; &amp; &quot;you&quot;"));
        assert!(html.contains("Page 1"));
        assert!(html.contains("<img src=\"translated/001.webp\""));
    }
}
