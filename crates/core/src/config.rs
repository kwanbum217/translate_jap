//! Runtime configuration loaded from environment variables with sensible defaults.

use std::env;
use std::path::PathBuf;

use crate::error::Result;

/// Default Ollama model from the plan.
pub const DEFAULT_OLLAMA_MODEL: &str = "huihui_ai/Qwen3.8-abliterated:27b-q3_K";
pub const DEFAULT_OLLAMA_HOST: &str = "http://localhost:11434";
pub const DEFAULT_NUM_CTX: u32 = 8192;
pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 8787;

/// Application configuration.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Root runtime data directory (default `./data`).
    pub data_dir: PathBuf,
    /// ONNX model directory (default `{data_dir}/models`).
    pub models_dir: PathBuf,
    /// Ollama base URL (default `http://localhost:11434`).
    pub ollama_base_url: String,
    /// Ollama model name.
    pub ollama_model: String,
    /// Fixed context length sent on every request.
    pub num_ctx: u32,
    /// HTTP server bind host.
    pub host: String,
    /// HTTP server port.
    pub port: u16,
    /// Korean font path used by the typesetter.
    pub font_path: PathBuf,
    /// Built UI directory served by the HTTP server.
    pub ui_dir: PathBuf,
    /// Detector confidence threshold.
    pub detector_conf: f32,
    /// Detector NMS IoU threshold.
    pub detector_nms: f32,
    /// Number of pages allowed in flight (pipeline overlap window).
    pub pipeline_window: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        let data_dir = PathBuf::from("data");
        Self {
            models_dir: data_dir.join("models"),
            data_dir,
            ollama_base_url: DEFAULT_OLLAMA_HOST.to_string(),
            ollama_model: DEFAULT_OLLAMA_MODEL.to_string(),
            num_ctx: DEFAULT_NUM_CTX,
            host: DEFAULT_HOST.to_string(),
            port: DEFAULT_PORT,
            font_path: PathBuf::from("assets/fonts/NotoSansKR-Variable.ttf"),
            ui_dir: PathBuf::from("target/site"),
            detector_conf: 0.4,
            detector_nms: 0.5,
            pipeline_window: 2,
        }
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
}

fn env_parse<T: std::str::FromStr>(key: &str) -> Option<T> {
    env::var(key).ok().and_then(|v| v.trim().parse::<T>().ok())
}

/// Normalize an Ollama host value (`OLLAMA_HOST` / `OLLAMA_BASE_URL`) into a client URL.
///
/// - Adds `http://` when no scheme is present.
/// - Appends the default Ollama port `11434` when the port is omitted
///   (e.g. the server bind variable `OLLAMA_HOST=0.0.0.0`).
/// - Maps wildcard bind addresses (`0.0.0.0`, `::`) to `127.0.0.1` for client connections.
pub fn normalize_ollama_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else {
        ("http://", trimmed)
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p))
            if !h.contains("://") && !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) =>
        {
            (h, p)
        }
        _ => (rest, "11434"),
    };
    let host = match host {
        "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        h => h,
    };
    format!("{scheme}{host}:{port}")
}

impl AppConfig {
    /// Build configuration from environment variables.
    ///
    /// Supported variables:
    /// `TRANSLATE_JAP_DATA_DIR`, `TRANSLATE_JAP_MODELS_DIR`, `OLLAMA_HOST`/`OLLAMA_BASE_URL`,
    /// `OLLAMA_MODEL`, `TRANSLATE_JAP_NUM_CTX`, `TRANSLATE_JAP_HOST`, `TRANSLATE_JAP_PORT`,
    /// `TRANSLATE_JAP_FONT`, `TRANSLATE_JAP_UI_DIR`, `TRANSLATE_JAP_DETECTOR_CONF`,
    /// `TRANSLATE_JAP_DETECTOR_NMS`, `TRANSLATE_JAP_PIPELINE_WINDOW`.
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Some(dir) = env_path("TRANSLATE_JAP_DATA_DIR") {
            cfg.data_dir = dir;
        }
        cfg.models_dir =
            env_path("TRANSLATE_JAP_MODELS_DIR").unwrap_or_else(|| cfg.data_dir.join("models"));
        // `OLLAMA_BASE_URL` (client URL) takes precedence over `OLLAMA_HOST`
        // (often set to a server bind address such as `0.0.0.0`).
        if let Ok(host) = env::var("OLLAMA_BASE_URL") {
            if !host.trim().is_empty() {
                cfg.ollama_base_url = normalize_ollama_url(&host);
            }
        } else if let Ok(host) = env::var("OLLAMA_HOST") {
            if !host.trim().is_empty() {
                cfg.ollama_base_url = normalize_ollama_url(&host);
            }
        }
        if let Ok(model) = env::var("OLLAMA_MODEL") {
            if !model.trim().is_empty() {
                cfg.ollama_model = model.trim().to_string();
            }
        }
        if let Some(v) = env_parse("TRANSLATE_JAP_NUM_CTX") {
            cfg.num_ctx = v;
        }
        if let Ok(v) = env::var("TRANSLATE_JAP_HOST") {
            if !v.trim().is_empty() {
                cfg.host = v.trim().to_string();
            }
        }
        if let Some(v) = env_parse("TRANSLATE_JAP_PORT") {
            cfg.port = v;
        }
        if let Some(v) = env_path("TRANSLATE_JAP_FONT") {
            cfg.font_path = v;
        }
        if let Some(v) = env_path("TRANSLATE_JAP_UI_DIR") {
            cfg.ui_dir = v;
        }
        if let Some(v) = env_parse("TRANSLATE_JAP_DETECTOR_CONF") {
            cfg.detector_conf = v;
        }
        if let Some(v) = env_parse("TRANSLATE_JAP_DETECTOR_NMS") {
            cfg.detector_nms = v;
        }
        if let Some(v) = env_parse::<usize>("TRANSLATE_JAP_PIPELINE_WINDOW") {
            cfg.pipeline_window = v.max(1);
        }
        cfg
    }

    /// Create the runtime directories if they do not exist.
    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.data_dir,
            &self.models_dir,
            &self.data_dir.join("books"),
            &self.data_dir.join("cache"),
            &self.data_dir.join("exports"),
            &self.data_dir.join("outputs"),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("app.db")
    }

    pub fn books_dir(&self) -> PathBuf {
        self.data_dir.join("books")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.data_dir.join("exports")
    }

    pub fn outputs_dir(&self) -> PathBuf {
        self.data_dir.join("outputs")
    }

    /// Resolve a path stored in the DB (relative to `data_dir`).
    pub fn resolve_data_path(&self, stored: &str) -> PathBuf {
        let p = PathBuf::from(stored);
        if p.is_absolute() {
            p
        } else {
            self.data_dir.join(p)
        }
    }

    pub fn detector_model_path(&self) -> PathBuf {
        self.models_dir
            .join("comic-text-detector/comic-text-detector.onnx")
    }

    pub fn ocr_dir(&self) -> PathBuf {
        self.models_dir.join("manga-ocr")
    }

    pub fn lama_model_path(&self) -> PathBuf {
        self.models_dir.join("lama/lama-manga.onnx")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BBox, JobEvent, PageStatus};

    #[test]
    fn default_ollama_model_is_qwen38_abliterated() {
        assert_eq!(
            DEFAULT_OLLAMA_MODEL,
            "huihui_ai/Qwen3.8-abliterated:27b-q3_K"
        );
        assert_eq!(AppConfig::default().ollama_model, DEFAULT_OLLAMA_MODEL);
    }

    #[test]
    fn normalize_url_adds_scheme() {
        assert_eq!(
            normalize_ollama_url("localhost:11434/"),
            "http://localhost:11434"
        );
        assert_eq!(
            normalize_ollama_url("http://127.0.0.1:11434"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            normalize_ollama_url("https://ollama.example"),
            "https://ollama.example:11434"
        );
    }

    #[test]
    fn normalize_url_handles_bind_address_and_missing_port() {
        assert_eq!(normalize_ollama_url("0.0.0.0"), "http://127.0.0.1:11434");
        assert_eq!(
            normalize_ollama_url("0.0.0.0:11434"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(normalize_ollama_url("127.0.0.1"), "http://127.0.0.1:11434");
        assert_eq!(normalize_ollama_url("localhost"), "http://localhost:11434");
        assert_eq!(
            normalize_ollama_url("http://[::1]:11434"),
            "http://[::1]:11434"
        );
    }

    #[test]
    fn derivative_paths() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.db_path(), PathBuf::from("data/app.db"));
        assert_eq!(
            cfg.detector_model_path(),
            PathBuf::from("data/models/comic-text-detector/comic-text-detector.onnx")
        );
        assert_eq!(cfg.ocr_dir(), PathBuf::from("data/models/manga-ocr"));
        assert_eq!(
            cfg.lama_model_path(),
            PathBuf::from("data/models/lama/lama-manga.onnx")
        );
    }

    #[test]
    fn bbox_helpers() {
        let a = BBox::new(10.0, 20.0, 30.0, 40.0);
        let b = BBox::new(25.0, 35.0, 50.0, 60.0);
        assert_eq!(a.width(), 20.0);
        assert_eq!(a.height(), 20.0);
        assert!((a.area() - 400.0).abs() < 1e-6);
        assert!(a.intersects(&b));
        assert!((a.intersection_area(&b) - 25.0).abs() < 1e-6);
        let u = a.union(&b);
        assert_eq!((u.x1, u.y1, u.x2, u.y2), (10.0, 20.0, 50.0, 60.0));
        let p = BBox::new(0.0, 0.0, 5.0, 5.0).pad(10.0, 100.0, 100.0);
        assert_eq!((p.x1, p.y1, p.x2, p.y2), (0.0, 0.0, 15.0, 15.0));
    }

    #[test]
    fn status_roundtrip() {
        for s in ["pending", "ocr_done", "translated", "rendered", "failed"] {
            let st: PageStatus = s.parse().unwrap();
            assert_eq!(st.as_str(), s);
        }
        let ev = JobEvent::PageTranslated {
            page: 1,
            page_id: "p".into(),
            regions: 3,
            cache_hit: false,
            ms: 10,
        };
        let v = serde_json::to_value(&ev).unwrap();
        assert_eq!(v["type"], "page.translated");
        assert_eq!(v["cache_hit"], false);
    }
}
