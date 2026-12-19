//! Execution provider selection policy for ONNX sessions.
//!
//! All ONNX sessions are created through `crate::build_session`, which applies
//! an explicit execution provider list: by default the stable CPU execution
//! provider only (CoreML is not used unless `TRANSLATE_JAP_ML_EP=coreml` is
//! set).

#[cfg(target_os = "macos")]
use ort::ep::CoreML;
use ort::ep::{ExecutionProviderDispatch, CPU};
use ort::session::builder::AutoDevicePolicy;

use crate::error::{MlError, Result};

/// Environment variable used to select the execution provider.
pub const EP_ENV_VAR: &str = "TRANSLATE_JAP_ML_EP";

/// Environment variable used to select the execution provider for LaMa only.
/// When unset, falls back to `EP_ENV_VAR`.
pub const LAMA_EP_ENV_VAR: &str = "TRANSLATE_JAP_LAMA_EP";

/// Default selection value: stable CPU.
pub const DEFAULT_EP: &str = "cpu";

/// The auto device policy used when building sessions.
///
/// `PreferCPU` never lets ORT auto-register additional execution providers
/// (e.g. CoreML on macOS); only the EPs selected via
/// [`execution_providers`] are used.
pub const AUTO_DEVICE_POLICY: AutoDevicePolicy = AutoDevicePolicy::PreferCPU;

/// Which execution provider(s) a session should register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpSelection {
    /// CPU execution provider only.
    Cpu,
    /// CoreML (when available) followed by the stable CPU fallback.
    CoreMl,
}

/// Parse a selection value (e.g. the `TRANSLATE_JAP_ML_EP` value).
pub fn parse_ep_selection(value: &str) -> Result<EpSelection> {
    match value.trim() {
        "cpu" => Ok(EpSelection::Cpu),
        "coreml" => Ok(EpSelection::CoreMl),
        other => Err(MlError::InvalidModel(format!(
            "unsupported {EP_ENV_VAR} value {other:?} (expected \"cpu\" or \"coreml\")"
        ))),
    }
}

/// Resolve the selection from an explicit environment value.
///
/// `None` means the variable is unset, which selects the default (CPU).
pub fn ep_selection_from_env_value(value: Option<String>) -> Result<EpSelection> {
    match value {
        None => parse_ep_selection(DEFAULT_EP),
        Some(v) => parse_ep_selection(&v),
    }
}

/// Resolve the selection from the environment.
pub fn ep_selection_from_env() -> Result<EpSelection> {
    ep_selection_from_env_value(std::env::var(EP_ENV_VAR).ok())
}

/// Resolve LaMa EP selection from explicit values: lama-specific overrides global.
pub fn lama_ep_selection_from_env_values(
    lama_value: Option<String>,
    global_value: Option<String>,
) -> Result<EpSelection> {
    match lama_value {
        Some(v) => parse_ep_selection(&v),
        None => ep_selection_from_env_value(global_value),
    }
}

/// Resolve LaMa EP selection from the environment.
pub fn lama_ep_selection_from_env() -> Result<EpSelection> {
    lama_ep_selection_from_env_values(
        std::env::var(LAMA_EP_ENV_VAR).ok(),
        std::env::var(EP_ENV_VAR).ok(),
    )
}

/// Build the execution provider dispatch list for a selection.
///
/// The list is applied explicitly when creating session options, so the
/// runtime default provider list (which may contain CoreML on macOS) is not
/// used unless a selection opts in.
pub fn execution_providers(selection: EpSelection) -> Vec<ExecutionProviderDispatch> {
    match selection {
        EpSelection::Cpu => vec![CPU::default().build()],
        EpSelection::CoreMl => coreml_providers(),
    }
}

/// CoreML first, CPU as the stable fallback (macOS builds only).
#[cfg(target_os = "macos")]
fn coreml_providers() -> Vec<ExecutionProviderDispatch> {
    vec![CoreML::default().build(), CPU::default().build()]
}

/// CoreML does not exist off macOS (the `ort` feature is macOS-only): fall back to CPU.
#[cfg(not(target_os = "macos"))]
fn coreml_providers() -> Vec<ExecutionProviderDispatch> {
    tracing::warn!("CoreML execution provider requested but unavailable on this OS; using CPU");
    vec![CPU::default().build()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ep_selection_cpu() {
        assert_eq!(parse_ep_selection("cpu").unwrap(), EpSelection::Cpu);
    }

    #[test]
    fn parse_ep_selection_coreml() {
        assert_eq!(parse_ep_selection("coreml").unwrap(), EpSelection::CoreMl);
    }

    #[test]
    fn parse_ep_selection_trims_surrounding_whitespace() {
        assert_eq!(parse_ep_selection("  cpu  ").unwrap(), EpSelection::Cpu);
        assert_eq!(
            parse_ep_selection("\tcoreml\n").unwrap(),
            EpSelection::CoreMl
        );
    }

    #[test]
    fn parse_ep_selection_rejects_unknown_values() {
        for bad in ["gpu", "", "CPU", "core-ml", "default"] {
            assert!(
                matches!(parse_ep_selection(bad), Err(MlError::InvalidModel(_))),
                "expected error for {bad:?}"
            );
        }
    }

    #[test]
    fn ep_selection_from_env_value_none_defaults_to_cpu() {
        assert_eq!(ep_selection_from_env_value(None).unwrap(), EpSelection::Cpu);
    }

    #[test]
    fn ep_selection_from_env_value_cpu() {
        assert_eq!(
            ep_selection_from_env_value(Some("cpu".to_string())).unwrap(),
            EpSelection::Cpu
        );
    }

    #[test]
    fn ep_selection_from_env_value_coreml() {
        assert_eq!(
            ep_selection_from_env_value(Some("coreml".to_string())).unwrap(),
            EpSelection::CoreMl
        );
    }

    #[test]
    fn ep_selection_from_env_value_rejects_unknown() {
        assert!(matches!(
            ep_selection_from_env_value(Some("bogus".to_string())),
            Err(MlError::InvalidModel(_))
        ));
    }

    #[test]
    fn auto_device_policy_is_prefer_cpu() {
        assert!(matches!(AUTO_DEVICE_POLICY, AutoDevicePolicy::PreferCPU));
    }

    #[test]
    fn execution_providers_default_is_cpu_only() {
        let eps = execution_providers(EpSelection::Cpu);
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].name(), "CPUExecutionProvider");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn execution_providers_coreml_falls_back_to_cpu_off_macos() {
        let eps = execution_providers(EpSelection::CoreMl);
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].name(), "CPUExecutionProvider");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn execution_providers_coreml_includes_coreml_and_cpu() {
        let eps = execution_providers(EpSelection::CoreMl);
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].name(), "CoreMLExecutionProvider");
        assert_eq!(eps[1].name(), "CPUExecutionProvider");
    }

    #[test]
    fn lama_ep_selection_prefers_lama_env_over_global() {
        let sel =
            lama_ep_selection_from_env_values(Some("coreml".to_string()), Some("cpu".to_string()))
                .unwrap();
        assert_eq!(sel, EpSelection::CoreMl);
    }

    #[test]
    fn lama_ep_selection_falls_back_to_global() {
        let sel = lama_ep_selection_from_env_values(None, Some("coreml".to_string())).unwrap();
        assert_eq!(sel, EpSelection::CoreMl);
    }

    #[test]
    fn lama_ep_selection_defaults_to_cpu_when_both_unset() {
        let sel = lama_ep_selection_from_env_values(None, None).unwrap();
        assert_eq!(sel, EpSelection::Cpu);
    }

    #[test]
    fn lama_ep_selection_rejects_invalid_lama_value() {
        let r = lama_ep_selection_from_env_values(
            Some("bogus".to_string()),
            Some("coreml".to_string()),
        );
        assert!(matches!(r, Err(crate::error::MlError::InvalidModel(_))));
    }
}
