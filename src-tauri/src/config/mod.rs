use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::annotations::CaptureMode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Gemini,
    OpenAi,
    Anthropic,
    OpenAiCompatible,
    Ollama,
    CodexCli,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    #[default]
    ApiKey,
    LocalNoAuth,
    OAuthDeviceCode,
    OAuthPkce,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SttBackend {
    #[default]
    LocalWhisper,
    CloudOpenAiCompatible,
    DirectMultimodalAudio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VisionSpeedProfile {
    /// Fast interactive responses (`think: false`, 1280px max width).
    #[default]
    Fast,
    /// Deeper spatial reasoning (`think: "low"`, 1600px max width) for tiny dense UIs.
    Accurate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MarkerStyle {
    #[default]
    HandDrawn,
    CrispVector,
}

/// Non-secret user preferences persisted to disk.
/// Credentials (API keys, OAuth tokens) are NEVER stored in this struct or file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub llm_provider: ProviderKind,
    pub llm_auth: AuthKind,
    pub llm_model: String,
    pub llm_base_url: Option<String>,
    pub vision_speed: VisionSpeedProfile,

    pub stt_backend: SttBackend,
    pub whisper_model: String,
    pub stt_language: String,

    pub default_capture_mode: CaptureMode,
    pub watch_interval_ms: u64,
    pub diff_threshold: f32,
    pub send_coordinate_grid: bool,
    pub exclude_overlay_from_capture: bool,
    pub excluded_apps: Vec<String>,

    pub marker_style: MarkerStyle,
    pub font_scale: f32,

    pub shortcut_toggle_bar: String,
    pub shortcut_clear_overlay: String,
    pub shortcut_toggle_interact: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            // Zero-setup default: auto-detects running local Ollama / LM Studio vision models.
            llm_provider: ProviderKind::Ollama,
            llm_auth: AuthKind::LocalNoAuth,
            llm_model: "auto".into(),
            llm_base_url: Some("http://127.0.0.1:11434".into()),
            vision_speed: VisionSpeedProfile::Fast,

            stt_backend: SttBackend::LocalWhisper,
            whisper_model: "base".into(),
            stt_language: "auto".into(),

            default_capture_mode: CaptureMode::Ask,
            watch_interval_ms: 900,
            diff_threshold: 0.035,
            send_coordinate_grid: true,
            exclude_overlay_from_capture: true,
            excluded_apps: vec!["1Password".into(), "Bitwarden".into(), "KeePassXC".into()],

            marker_style: MarkerStyle::HandDrawn,
            font_scale: 1.0,

            shortcut_toggle_bar: "CmdOrCtrl+Shift+Space".into(),
            shortcut_clear_overlay: "CmdOrCtrl+Shift+X".into(),
            shortcut_toggle_interact: "CmdOrCtrl+Shift+I".into(),
        }
    }
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("config.json"))
}

pub fn load_config(app: &AppHandle) -> AppConfig {
    let Some(path) = config_path(app) else {
        return AppConfig::default();
    };
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

/// Validates that a custom LLM base URL uses strictly `http://` or `https://` with a valid host.
pub fn validate_http_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Base-URL darf nicht leer sein".into());
    }
    let parsed =
        reqwest::Url::parse(trimmed).map_err(|e| format!("Ungültige Base-URL '{trimmed}': {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "Ungültige Base-URL '{trimmed}': nur http:// oder https:// erlaubt"
        ));
    }
    if parsed.host_str().is_none() {
        return Err(format!("Ungültige Base-URL '{trimmed}': Host fehlt"));
    }
    Ok(trimmed.to_string())
}

/// Validates an optional `llm_base_url`, normalizing empty/whitespace values to `None`.
pub fn normalize_optional_base_url(raw: Option<&str>) -> Result<Option<String>, String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(url) => validate_http_base_url(url).map(Some),
    }
}

pub fn save_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let path =
        config_path(app).ok_or_else(|| "Unable to resolve app config directory".to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_http_and_https_base_urls_only() {
        assert_eq!(
            validate_http_base_url("http://127.0.0.1:11434").unwrap(),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            validate_http_base_url("  https://api.example.com/v1  ").unwrap(),
            "https://api.example.com/v1"
        );
        assert!(validate_http_base_url("file:///etc/passwd").is_err());
        assert!(validate_http_base_url("ftp://localhost:21").is_err());
        assert!(validate_http_base_url("javascript:alert(1)").is_err());
        assert!(validate_http_base_url("not-a-url").is_err());
        assert_eq!(normalize_optional_base_url(Some("   ")).unwrap(), None);
        assert_eq!(normalize_optional_base_url(None).unwrap(), None);
    }
}
