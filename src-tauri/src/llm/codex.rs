//! Vision backend powered by the official `codex exec` CLI (`-i <screenshot.jpg>`).
//!
//! Uses only documented non-interactive flags (`--ephemeral`, `--ignore-user-config`,
//! `--ignore-rules`, `--sandbox read-only`, `--no-subagents`, `-o <file>`) so no session
//! state is persisted, no hooks/MCP servers add startup latency, and the user's existing
//! `codex login` session is used cleanly without ever touching credentials directly.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::annotations::{parse_batch_lenient, AnnotationBatch};
use crate::capture::CapturedFrame;

use super::LlmError;

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Discovers vision-capable models exposed by the local Codex CLI catalog
/// (`${CODEX_HOME:-~/.codex}/models_cache.json`, containing only public model metadata).
pub fn discover_codex_models() -> Vec<super::LocalModelInfo> {
    let Some(codex_bin) = resolve_codex_binary() else {
        return Vec::new();
    };
    let bin_str = codex_bin.display().to_string();

    let cache_path = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".codex"))
        })
        .map(|d| d.join("models_cache.json"));

    if let Some(path) = cache_path {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = parsed.get("models").and_then(|v| v.as_array()) {
                    let mut models: Vec<(i64, super::LocalModelInfo)> = arr
                        .iter()
                        .filter_map(|m| {
                            let visibility =
                                m.get("visibility").and_then(|v| v.as_str()).unwrap_or("");
                            if visibility != "list" {
                                return None;
                            }
                            let slug = m.get("slug")?.as_str()?.trim();
                            if slug.is_empty() {
                                return None;
                            }
                            let supports_vision = m
                                .get("input_modalities")
                                .and_then(|v| v.as_array())
                                .map(|mods| mods.iter().any(|x| x.as_str() == Some("image")))
                                .unwrap_or(true);
                            if !supports_vision {
                                return None;
                            }
                            let display_name = m
                                .get("display_name")
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            let description = m
                                .get("description")
                                .and_then(|v| v.as_str())
                                .map(str::to_string);
                            let priority = m.get("priority").and_then(|v| v.as_i64()).unwrap_or(99);
                            Some((
                                priority,
                                super::LocalModelInfo {
                                    name: slug.to_string(),
                                    display_name,
                                    description,
                                    provider: crate::config::ProviderKind::CodexCli,
                                    base_url: bin_str.clone(),
                                    supports_vision,
                                    size_bytes: None,
                                },
                            ))
                        })
                        .collect();

                    if !models.is_empty() {
                        // Prefer fast/visual daily-driver models first (terra, sol, luna), then flagship astra.
                        models.sort_by_key(|(prio, info)| {
                            let tier = codex_speed_tier(&info.name, info.description.as_deref());
                            (tier, *prio)
                        });
                        return models.into_iter().map(|(_, m)| m).collect();
                    }
                }
            }
        }
    }

    vec![super::LocalModelInfo {
        name: "codex-default".into(),
        display_name: Some("Codex Default".into()),
        description: Some("Default logged-in Codex CLI model".into()),
        provider: crate::config::ProviderKind::CodexCli,
        base_url: bin_str,
        supports_vision: true,
        size_bytes: None,
    }]
}

/// Orders Codex models so fast visual / computer-use models appear before heavyweight flagships.
pub fn codex_speed_tier(slug: &str, description: Option<&str>) -> u8 {
    let lower = slug.to_lowercase();
    let desc = description.unwrap_or("").to_lowercase();
    if lower.contains("terra")
        || desc.contains("visual understanding")
        || desc.contains("computer use")
    {
        0
    } else if lower.contains("sol") || lower.contains("mini") || lower.contains("flash") {
        1
    } else if lower.contains("luna") {
        2
    } else {
        3
    }
}

/// Locates the `codex` CLI binary via `PATH` and standard user-local install locations.
pub fn resolve_codex_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    const BIN_NAMES: &[&str] = &["codex.exe", "codex.cmd", "codex.bat", "codex"];
    #[cfg(not(target_os = "windows"))]
    const BIN_NAMES: &[&str] = &["codex"];

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in BIN_NAMES {
                let candidate = dir.join(name);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let npm_dir = PathBuf::from(appdata).join("npm");
            for name in ["codex.exe", "codex.cmd"] {
                let candidate = npm_dir.join(name);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let home_dir = PathBuf::from(profile);
            for rel in [".local\\bin\\codex.exe", ".local\\bin\\codex.cmd"] {
                let candidate = home_dir.join(rel);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    for abs in ["/opt/homebrew/bin/codex", "/usr/local/bin/codex"] {
        let candidate = PathBuf::from(abs);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }

    #[cfg(not(target_os = "windows"))]
    if let Some(home) = std::env::var_os("HOME") {
        let home_dir = PathBuf::from(home);
        for rel in [
            ".local/state/omarchy/agent-accounts/bin/codex",
            ".local/bin/codex",
            ".npm-global/bin/codex",
            ".volta/bin/codex",
        ] {
            let candidate = home_dir.join(rel);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

/// Validates a Codex model identifier (`^[A-Za-z0-9._:/-]+$`, no leading `-`) to prevent
/// CLI flag injection when passing `--model=<m>`.
pub fn validate_codex_model_name(model: &str) -> Result<&str, String> {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        return Err("Codex model name must not be empty".into());
    }
    if trimmed.starts_with('-') {
        return Err(format!(
            "invalid Codex model name '{trimmed}': must not start with '-'"
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '-'))
    {
        return Err(format!(
            "invalid Codex model name '{trimmed}': only [A-Za-z0-9._:/-] characters allowed"
        ));
    }
    Ok(trimmed)
}

/// Removes orphaned `overmark-codex-*` temporary staging directories left behind by
/// prior crashes or abrupt exits.
pub fn cleanup_orphaned_staging_dirs() {
    let mut dirs = vec![staging_base_dir()];
    let fallback = std::env::temp_dir();
    if dirs.first() != Some(&fallback) {
        dirs.push(fallback);
    }

    for base in dirs {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if !name_str.starts_with("overmark-codex-") {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let my_uid = unsafe { libc::geteuid() };
                if meta.uid() != my_uid {
                    continue;
                }
            }
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn staging_base_dir() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let trimmed = runtime_dir.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.is_dir() {
                return path;
            }
        }
    }
    std::env::temp_dir()
}

/// Invokes `codex exec` non-interactively with the captured screenshot and returns the parsed
/// `AnnotationBatch` along with the reported model name.
pub async fn call_codex_vision(
    model: Option<&str>,
    system_prompt: &str,
    user_prompt: &str,
    frame: &CapturedFrame,
    accurate_thinking: bool,
) -> Result<(AnnotationBatch, String), LlmError> {
    let bin = resolve_codex_binary().ok_or_else(|| {
        LlmError::Network(
            "`codex` CLI not found in PATH. Install or log in via `codex login`.".into(),
        )
    })?;

    let temp_dir = staging_base_dir().join(format!("overmark-codex-{}", uuid::Uuid::new_v4()));
    {
        let mut dir_builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dir_builder.mode(0o700);
        }
        dir_builder
            .create(&temp_dir)
            .map_err(|e| LlmError::InvalidResponse(format!("failed to create temp dir: {e}")))?;
    }
    let _guard = TempDirGuard(temp_dir.clone());

    let img_path = temp_dir.join("screen.jpg");
    let out_path = temp_dir.join("response.txt");

    {
        use std::io::Write as _;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&img_path)
            .map_err(|e| LlmError::InvalidResponse(format!("failed to stage screenshot: {e}")))?;
        file.write_all(&frame.jpeg_bytes)
            .map_err(|e| LlmError::InvalidResponse(format!("failed to stage screenshot: {e}")))?;
    }

    let effort = if accurate_thinking { "medium" } else { "low" };

    let mut cmd = Command::new(&bin);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args([
        "exec",
        "--ephemeral",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "--sandbox",
        "read-only",
        "--no-subagents",
        "--color",
        "never",
    ])
    .arg("-C")
    .arg(&temp_dir)
    .arg("-c")
    .arg(format!("model_reasoning_effort={effort}"))
    .arg("-i")
    .arg(&img_path)
    .arg("-o")
    .arg(&out_path);

    let explicit_model = match model.map(str::trim).filter(|m| {
        !m.is_empty() && !m.eq_ignore_ascii_case("auto") && !m.eq_ignore_ascii_case("codex-default")
    }) {
        Some(m) => Some(validate_codex_model_name(m).map_err(LlmError::InvalidResponse)?),
        None => None,
    };
    if let Some(m) = explicit_model {
        cmd.arg(format!("--model={m}"));
    }

    // Read the combined system + user prompt from stdin to avoid CLI argv limits.
    cmd.arg("-")
        .kill_on_drop(true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let combined_prompt = format!(
        "{system_prompt}\n\n---\n\n{user_prompt}\n\nRemember: output ONLY the single valid JSON object, with no extra text or tool calls."
    );

    let mut child = cmd
        .spawn()
        .map_err(|e| LlmError::Network(format!("failed to start codex exec: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(combined_prompt.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }

    let output = tokio::time::timeout(Duration::from_secs(90), child.wait_with_output())
        .await
        .map_err(|_| LlmError::Network("codex exec timed out after 90s".into()))?
        .map_err(|e| LlmError::Network(format!("codex exec failed: {e}")))?;

    let stderr_str = String::from_utf8_lossy(&output.stderr);
    let stdout_str = String::from_utf8_lossy(&output.stdout);

    if !output.status.success() {
        let detail = extract_codex_error(&stderr_str, &stdout_str);
        return Err(LlmError::ProviderHttp {
            status: output.status.code().unwrap_or(1) as u16,
            body: detail,
        });
    }

    let raw_response = std::fs::read_to_string(&out_path)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| stdout_str.to_string());

    let detected_model = parse_codex_model(&stderr_str)
        .or_else(|| parse_codex_model(&stdout_str))
        .or_else(|| explicit_model.map(str::to_string))
        .unwrap_or_else(|| "codex".into());

    let batch =
        parse_batch_lenient(&raw_response).map_err(|e| LlmError::InvalidAnnotationJson {
            error: e.to_string(),
            raw_preview: raw_response.chars().take(280).collect(),
        })?;

    Ok((batch, format!("codex · {detected_model}")))
}

fn parse_codex_model(log: &str) -> Option<String> {
    for line in log.lines() {
        if let Some(rest) = line.trim().strip_prefix("model:") {
            let m = rest.trim();
            if !m.is_empty() {
                return Some(m.to_string());
            }
        }
    }
    None
}

fn extract_codex_error(stderr: &str, stdout: &str) -> String {
    for src in [stderr, stdout] {
        for line in src.lines().rev() {
            let trimmed = line.trim();
            if trimmed.starts_with("ERROR:") || trimmed.starts_with("Error:") {
                return trimmed.to_string();
            }
        }
    }
    let fallback = if !stderr.trim().is_empty() {
        stderr.trim()
    } else {
        stdout.trim()
    };
    fallback.chars().take(280).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_model_and_error_from_codex_output() {
        let sample = "OpenAI Codex\nmodel: gpt-6.3-astra\nreasoning effort: low\n";
        assert_eq!(parse_codex_model(sample).as_deref(), Some("gpt-6.3-astra"));

        let err = "warning: foo\nERROR: Model not supported\n";
        assert_eq!(extract_codex_error(err, ""), "ERROR: Model not supported");

        assert!(
            codex_speed_tier("gpt-6.1-terra", Some("Efficient visual understanding"))
                < codex_speed_tier("gpt-6.3-astra", Some("Most capable"))
        );
        assert!(
            codex_speed_tier("gpt-6.2-sol", Some("Fast go-to"))
                < codex_speed_tier("gpt-6.3-astra", Some("Most capable"))
        );
    }

    #[test]
    fn validates_codex_model_names_against_flag_injection() {
        assert_eq!(
            validate_codex_model_name("gpt-6.1-terra").unwrap(),
            "gpt-6.1-terra"
        );
        assert_eq!(
            validate_codex_model_name("openai/gpt-5.2:latest_1").unwrap(),
            "openai/gpt-5.2:latest_1"
        );
        assert!(validate_codex_model_name("-c").is_err());
        assert!(validate_codex_model_name("--sandbox=danger").is_err());
        assert!(validate_codex_model_name("model;rm -rf /").is_err());
        assert!(validate_codex_model_name("model with space").is_err());
        assert!(validate_codex_model_name("   ").is_err());
    }
}
