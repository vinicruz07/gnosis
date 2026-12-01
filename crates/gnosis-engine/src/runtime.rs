//! Utilitários de runtime, preferência de renderizador (GPU vs Software CPU) e logging.
//!
//! 100% Safe Rust agnóstico de UI, compartilhado entre o host C++ (SDL3) e testes.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Modo de seleção do renderizador gráfico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RenderBackendMode {
    /// Tenta aceleração de GPU (DX11/OpenGL) e faz fallback automático para Software (CPU) se falhar.
    #[default]
    Auto,
    /// Força renderização por GPU.
    Gpu,
    /// Força renderização por Software (CPU) — ideal para hardware legado (2015-) ou VMs.
    Software,
}

impl RenderBackendMode {
    /// Converte texto salvo/UI para `RenderBackendMode` com fallback seguro para `Auto`.
    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "gpu" | "femtovg" | "hardware" => Self::Gpu,
            "software" | "cpu" | "winit-software" => Self::Software,
            _ => Self::Auto,
        }
    }

    /// Identificador canônico serializável.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gpu => "gpu",
            Self::Software => "software",
        }
    }

    /// Rótulo legível para exibição na interface.
    pub fn display_label(self) -> &'static str {
        match self {
            Self::Auto => "Automático (GPU → CPU)",
            Self::Gpu => "GPU (Hardware)",
            Self::Software => "Software (CPU / Legado)",
        }
    }

    /// Alterna para o próximo modo na ordem: Auto -> Software -> Gpu -> Auto.
    pub fn cycle_next(self) -> Self {
        match self {
            Self::Auto => Self::Software,
            Self::Software => Self::Gpu,
            Self::Gpu => Self::Auto,
        }
    }
}

fn default_confirm_before_delete() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimePreferences {
    #[serde(default)]
    pub renderer_mode: RenderBackendMode,
    #[serde(default = "default_confirm_before_delete")]
    pub confirm_before_delete: bool,
}

impl Default for RuntimePreferences {
    fn default() -> Self {
        Self {
            renderer_mode: RenderBackendMode::Auto,
            confirm_before_delete: true,
        }
    }
}

/// Retorna o diretório de configuração/dados locais do Gnosis.
pub fn app_data_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data).join("Gnosis");
        }
    }
    if let Ok(xdg_config) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg_config.trim().is_empty() {
            return PathBuf::from(xdg_config).join("gnosis");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config").join("gnosis");
        }
    }
    PathBuf::from(".gnosis")
}

/// Caminho do arquivo de preferência de runtime (`runtime.json`).
pub fn preferences_file_path() -> PathBuf {
    app_data_dir().join("runtime.json")
}

/// Caminho do arquivo de log persistente (`gnosis.log`).
pub fn log_file_path() -> PathBuf {
    app_data_dir().join("gnosis.log")
}

/// Carrega as preferências de runtime de um caminho específico.
pub fn load_preferences_from(path: &std::path::Path) -> RuntimePreferences {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return RuntimePreferences::default();
    };
    serde_json::from_str::<RuntimePreferences>(&raw).unwrap_or_default()
}

/// Salva as preferências de runtime em um caminho específico.
pub fn save_preferences_to(path: &std::path::Path, prefs: &RuntimePreferences) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório de config: {e}"))?;
    }
    let json = serde_json::to_string_pretty(prefs)
        .map_err(|e| format!("Falha ao serializar preferência: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Falha ao gravar preferência: {e}"))
}

/// Carrega a preferência de renderizador salva localmente (padrão: `Auto`).
pub fn load_renderer_preference() -> RenderBackendMode {
    load_preferences_from(&preferences_file_path()).renderer_mode
}

/// Salva a preferência de renderizador localmente preservando demais preferências.
pub fn save_renderer_preference(mode: RenderBackendMode) -> Result<(), String> {
    let path = preferences_file_path();
    let mut prefs = load_preferences_from(&path);
    prefs.renderer_mode = mode;
    save_preferences_to(&path, &prefs)
}

/// Carrega se deve pedir confirmação antes de excluir arquivos ou pastas (padrão: `true`).
pub fn load_confirm_before_delete() -> bool {
    load_preferences_from(&preferences_file_path()).confirm_before_delete
}

/// Salva a preferência de confirmação antes de excluir preservando demais preferências.
pub fn save_confirm_before_delete(confirm: bool) -> Result<(), String> {
    let path = preferences_file_path();
    let mut prefs = load_preferences_from(&path);
    prefs.confirm_before_delete = confirm;
    save_preferences_to(&path, &prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_backend_mode_parsing_and_cycling() {
        assert_eq!(RenderBackendMode::from_str_lossy("software"), RenderBackendMode::Software);
        assert_eq!(RenderBackendMode::from_str_lossy("GPU"), RenderBackendMode::Gpu);
        assert_eq!(RenderBackendMode::from_str_lossy("unknown"), RenderBackendMode::Auto);

        let m = RenderBackendMode::Auto;
        assert_eq!(m.cycle_next(), RenderBackendMode::Software);
        assert_eq!(m.cycle_next().cycle_next(), RenderBackendMode::Gpu);
        assert_eq!(m.cycle_next().cycle_next().cycle_next(), RenderBackendMode::Auto);
    }

    #[test]
    fn test_runtime_preferences_roundtrip_on_disk() {
        let dir = std::env::temp_dir().join("gnosis_engine_runtime_test");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("runtime.json");

        let prefs = RuntimePreferences {
            renderer_mode: RenderBackendMode::Software,
            confirm_before_delete: false,
        };
        assert!(save_preferences_to(&file, &prefs).is_ok());

        let loaded = load_preferences_from(&file);
        assert_eq!(loaded.renderer_mode, RenderBackendMode::Software);
        assert!(!loaded.confirm_before_delete);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
