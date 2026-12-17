use std::path::{Path, PathBuf};

/// Resolved paths to the ONNX model files.
#[derive(Debug, Clone)]
pub struct ModelPaths {
    pub detector: PathBuf,
    pub ocr_dir: PathBuf,
    pub lama: PathBuf,
}

impl ModelPaths {
    /// Build canonical model paths relative to a models directory.
    pub fn from_models_dir(models_dir: &Path) -> Self {
        Self {
            detector: models_dir
                .join("comic-text-detector")
                .join("comic-text-detector.onnx"),
            ocr_dir: models_dir.join("manga-ocr"),
            lama: models_dir.join("lama").join("lama-manga.onnx"),
        }
    }

    /// Return missing required files/directories. Empty means ready.
    pub fn missing(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if !self.detector.is_file() {
            out.push(self.detector.clone());
        }
        // OCR dir must exist and contain required files.
        let encoder = self.ocr_dir.join("encoder_model.onnx");
        let decoder = self.ocr_dir.join("decoder_model.onnx");
        let vocab = self.ocr_dir.join("vocab.txt");
        if !self.ocr_dir.is_dir() {
            out.push(self.ocr_dir.clone());
        } else {
            for p in [encoder, decoder, vocab] {
                if !p.is_file() {
                    out.push(p);
                }
            }
        }
        if !self.lama.is_file() {
            out.push(self.lama.clone());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_reports_expected_files() {
        let base = std::env::temp_dir().join(format!("tj-ml-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = ModelPaths::from_models_dir(&base);
        let missing = paths.missing();
        assert!(missing.iter().any(|p| p.ends_with("comic-text-detector.onnx")));
        assert!(missing.iter().any(|p| p.ends_with("manga-ocr")));
        assert!(missing.iter().any(|p| p.ends_with("lama-manga.onnx")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_empty_when_present() {
        let base = std::env::temp_dir().join(format!("tj-ml-present-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = ModelPaths::from_models_dir(&base);
        std::fs::create_dir_all(paths.detector.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&paths.ocr_dir).unwrap();
        std::fs::create_dir_all(paths.lama.parent().unwrap()).unwrap();
        std::fs::write(&paths.detector, b"x").unwrap();
        std::fs::write(paths.ocr_dir.join("encoder_model.onnx"), b"x").unwrap();
        std::fs::write(paths.ocr_dir.join("decoder_model.onnx"), b"x").unwrap();
        std::fs::write(paths.ocr_dir.join("vocab.txt"), b"a\n").unwrap();
        std::fs::write(&paths.lama, b"x").unwrap();
        assert!(paths.missing().is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
