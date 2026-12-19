//! Model file layout under a `models_dir`.

use std::path::{Path, PathBuf};

/// Resolved ONNX model paths used by the ML pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPaths {
    /// Comic text detector ONNX model.
    pub detector: PathBuf,
    /// Directory containing manga-ocr encoder/decoder/vocab.
    pub ocr_dir: PathBuf,
    /// LaMa inpainting ONNX model.
    pub lama: PathBuf,
}

impl ModelPaths {
    /// Build default paths relative to a models directory.
    ///
    /// Layout:
    /// - `{models_dir}/comic-text-detector/comic-text-detector.onnx`
    /// - `{models_dir}/manga-ocr/`
    /// - `{models_dir}/lama/lama-manga.onnx`
    pub fn from_models_dir(models_dir: &Path) -> Self {
        Self {
            detector: models_dir.join("comic-text-detector/comic-text-detector.onnx"),
            ocr_dir: models_dir.join("manga-ocr"),
            lama: models_dir.join("lama/lama-manga.onnx"),
        }
    }

    /// Return files/directories that are missing.
    ///
    /// An empty vector means the required model layout is present.
    pub fn missing(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if !self.detector.is_file() {
            out.push(self.detector.clone());
        }
        // OCR needs the directory and its required files.
        if !self.ocr_dir.is_dir() {
            out.push(self.ocr_dir.clone());
        } else {
            for name in ["encoder_model.onnx", "decoder_model.onnx", "vocab.txt"] {
                let p = self.ocr_dir.join(name);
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
    use std::fs;

    #[test]
    fn from_models_dir_layout() {
        let p = ModelPaths::from_models_dir(Path::new("data/models"));
        assert_eq!(
            p.detector,
            PathBuf::from("data/models/comic-text-detector/comic-text-detector.onnx")
        );
        assert_eq!(p.ocr_dir, PathBuf::from("data/models/manga-ocr"));
        assert_eq!(p.lama, PathBuf::from("data/models/lama/lama-manga.onnx"));
    }

    #[test]
    fn missing_reports_all_when_empty() {
        let p = ModelPaths::from_models_dir(Path::new("/definitely/missing/models"));
        let missing = p.missing();
        assert!(missing
            .iter()
            .any(|x| x.ends_with("comic-text-detector.onnx")));
        assert!(missing.iter().any(|x| x.ends_with("manga-ocr")));
        assert!(missing.iter().any(|x| x.ends_with("lama-manga.onnx")));
    }

    #[test]
    fn missing_reports_ocr_files_when_dir_exists() {
        let tmp = std::env::temp_dir().join(format!("tj-ml-paths-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("manga-ocr")).unwrap();
        fs::create_dir_all(tmp.join("comic-text-detector")).unwrap();
        // detector and lama missing, ocr dir exists but files missing
        let p = ModelPaths::from_models_dir(&tmp);
        let missing = p.missing();
        assert!(missing
            .iter()
            .any(|x| x.ends_with("comic-text-detector.onnx")));
        assert!(missing.iter().any(|x| x.ends_with("lama-manga.onnx")));
        assert!(missing.iter().any(|x| x.ends_with("encoder_model.onnx")));
        assert!(missing.iter().any(|x| x.ends_with("decoder_model.onnx")));
        assert!(missing.iter().any(|x| x.ends_with("vocab.txt")));
        // ocr dir itself should NOT be reported missing since it exists
        assert!(!missing.iter().any(|x| x == &tmp.join("manga-ocr")));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_empty_when_all_present() {
        let tmp = std::env::temp_dir().join(format!("tj-ml-paths-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("comic-text-detector")).unwrap();
        fs::create_dir_all(tmp.join("manga-ocr")).unwrap();
        fs::create_dir_all(tmp.join("lama")).unwrap();
        fs::write(
            tmp.join("comic-text-detector/comic-text-detector.onnx"),
            b"x",
        )
        .unwrap();
        fs::write(tmp.join("manga-ocr/encoder_model.onnx"), b"x").unwrap();
        fs::write(tmp.join("manga-ocr/decoder_model.onnx"), b"x").unwrap();
        fs::write(tmp.join("manga-ocr/vocab.txt"), b"x").unwrap();
        fs::write(tmp.join("lama/lama-manga.onnx"), b"x").unwrap();
        let p = ModelPaths::from_models_dir(&tmp);
        assert!(p.missing().is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }
}
