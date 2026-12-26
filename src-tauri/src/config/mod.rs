use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// User preferences persisted to `config.json`.
/// Unknown legacy fields from older Overmark versions are silently ignored on load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub send_coordinate_grid: bool,
    pub exclude_overlay_from_capture: bool,
    pub excluded_apps: Vec<String>,
    pub shortcut_clear_overlay: String,
    pub shortcut_toggle_interact: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            send_coordinate_grid: true,
            exclude_overlay_from_capture: true,
            excluded_apps: vec!["1Password".into(), "Bitwarden".into(), "KeePassXC".into()],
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
    fn deserializes_legacy_config_with_extra_fields_cleanly() {
        let legacy = r#"{
            "llm_provider": "ollama",
            "llm_model": "qwen3-vl:8b",
            "llm_base_url": "http://127.0.0.1:11434",
            "watch_interval_ms": 900,
            "shortcut_toggle_bar": "CmdOrCtrl+Shift+Space",
            "send_coordinate_grid": false,
            "excluded_apps": ["KeePassXC", "Signal"],
            "shortcut_clear_overlay": "Ctrl+Alt+C"
        }"#;

        let parsed: AppConfig =
            serde_json::from_str(legacy).expect("legacy config should deserialize cleanly");
        assert!(!parsed.send_coordinate_grid);
        assert!(parsed.exclude_overlay_from_capture);
        assert_eq!(parsed.excluded_apps, vec!["KeePassXC", "Signal"]);
        assert_eq!(parsed.shortcut_clear_overlay, "Ctrl+Alt+C");
        assert_eq!(parsed.shortcut_toggle_interact, "CmdOrCtrl+Shift+I");
    }

    #[test]
    fn empty_json_uses_expected_defaults() {
        let parsed: AppConfig = serde_json::from_str("{}").expect("empty JSON should use defaults");
        assert_eq!(parsed, AppConfig::default());
        assert!(parsed.send_coordinate_grid);
        assert!(parsed.exclude_overlay_from_capture);
        assert_eq!(
            parsed.excluded_apps,
            vec!["1Password", "Bitwarden", "KeePassXC"]
        );
    }
}
