//! ONNX ML pipeline for translate-jap: text detection, OCR, and inpainting.

pub mod detector;
pub mod error;
pub mod execution;
pub mod lama;
pub mod ocr;
pub mod paths;
pub mod postprocess;

pub use detector::{DetectionOutput, Detector};
pub use error::{MlError, Result};
pub use lama::Lama;
pub use ocr::MangaOcr;
pub use paths::ModelPaths;
pub use postprocess::{dilate_mask, group_and_order, split_tall_regions, DetectedRegion, TextRegion};

use std::sync::OnceLock;

/// Global ORT environment (initialized once).
pub(crate) fn ort_env() -> Result<&'static ort::environment::Environment> {
    static ENV: OnceLock<std::result::Result<ort::environment::Environment, String>> = OnceLock::new();
    let r = ENV.get_or_init(|| {
        ort::init()
            .with_name("translate-jap")
            .build()
            .map_err(|e| e.to_string())
    });
    r.as_ref()
        .map_err(|e| MlError::InvalidModel(format!("onnxruntime environment init failed: {e}")))
}

/// Build an optimized ORT session for a model file.
pub(crate) fn build_session(path: &std::path::Path) -> Result<ort::session::Session> {
    let selection = execution::ep_selection_from_env()?;
    build_session_with_selection(path, selection)
}

/// Build an optimized ORT session for the LaMa model (honors TRANSLATE_JAP_LAMA_EP override).
pub(crate) fn build_session_for_lama(path: &std::path::Path) -> Result<ort::session::Session> {
    let selection = execution::lama_ep_selection_from_env()?;
    build_session_with_selection(path, selection)
}

pub(crate) fn build_session_with_selection(
    path: &std::path::Path,
    selection: execution::EpSelection,
) -> Result<ort::session::Session> {
    if !path.is_file() {
        return Err(MlError::MissingModel(path.to_path_buf()));
    }
    let env = ort_env()?;
    let session = ort::session::Session::builder(env)
        .map_err(|e| -> ort::Error { e.into() })?
        // Never let ORT auto-register additional execution providers (e.g.
        // CoreML on macOS); the explicit policy below decides.
        .with_auto_device(execution::AUTO_DEVICE_POLICY)
        .map_err(|e| -> ort::Error { e.into() })?
        .with_optimization_level(ort::session::builder::GraphOptimizationLevel::Level3)
        .map_err(|e| -> ort::Error { e.into() })?
        .with_execution_providers(execution::execution_providers(selection))
        .map_err(|e| -> ort::Error { e.into() })?
        .commit_from_file(path)
        .map_err(|e| -> ort::Error { e.into() })?;
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Serialize tests that mutate or depend on process-wide environment variables
    // (notably TRANSLATE_JAP_ML_EP / LAMA_EP) so parallel test threads cannot
    // observe each other's temporary env values.
    static ENV_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct EnvVarSetGuard {
        key: &'static str,
        previous: Option<String>,
    }

    impl EnvVarSetGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    impl Drop for EnvVarSetGuard {
        fn drop(&mut self) {
            match &self.previous {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }

    #[test]
    fn public_types_are_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Detector>();
        assert_send_sync::<MangaOcr>();
        assert_send_sync::<Lama>();
    }

    #[test]
    fn build_session_missing_path_returns_missing_model() {
        let _env = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let err = build_session(std::path::Path::new("/definitely/missing/model.onnx")).unwrap_err();
        assert!(matches!(err, MlError::MissingModel(_)));
    }

    #[test]
    fn build_session_rejects_invalid_ep_selection() {
        let _env = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Point the selection env var at an invalid value; build_session must
        // reject it with a clear MlError before touching any model file.
        // The RAII guard restores the previous value even if this test panics.
        let _guard = EnvVarSetGuard::set(execution::EP_ENV_VAR, "bogus");
        let dir = std::env::temp_dir().join(format!("tj-ml-ep-invalid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("model.onnx");
        std::fs::write(&path, b"not-an-onnx-model").unwrap();
        let err = build_session(&path).unwrap_err();
        assert!(matches!(err, MlError::InvalidModel(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_var_set_guard_restores_unset_variable_on_drop() {
        let _env = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let key = "TRANSLATE_JAP_TEST_ENV_GUARD_UNSET";
        std::env::remove_var(key);
        {
            let _guard = EnvVarSetGuard::set(key, "bogus");
            assert!(std::env::var(key).is_ok());
        }
        assert!(std::env::var(key).is_err());
    }

    #[test]
    fn env_var_set_guard_restores_previous_value_on_drop() {
        let _env = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let key = "TRANSLATE_JAP_TEST_ENV_GUARD_PREV";
        std::env::set_var(key, "cpu");
        {
            let _guard = EnvVarSetGuard::set(key, "bogus");
            assert_eq!(std::env::var(key).ok().as_deref(), Some("bogus"));
        }
        assert_eq!(std::env::var(key).ok().as_deref(), Some("cpu"));
    }

    #[test]
    fn build_session_for_lama_rejects_invalid_lama_ep() {
        let _env = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = EnvVarSetGuard::set(execution::LAMA_EP_ENV_VAR, "bogus");
        let dir = std::env::temp_dir().join(format!("tj-ml-lama-ep-invalid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("model.onnx");
        std::fs::write(&path, b"not-an-onnx-model").unwrap();
        let err = build_session_for_lama(&path).unwrap_err();
        assert!(matches!(err, MlError::InvalidModel(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

