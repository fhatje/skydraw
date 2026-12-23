//! Lightweight Unix-domain-socket IPC and CLI control for Linux (especially Wayland,
//! where compositors like Hyprland/Sway own global keybindings) as well as the local
//! Stdio MCP server bridge (`overmark --mcp`).
//!
//! Examples:
//!   overmark --toggle-bar
//!   overmark --clear
//!   overmark --toggle-interact
//!   overmark --settings
//!   overmark --status
//!   overmark --no-bar
//!   overmark --mcp

use std::io::{BufRead, BufReader, Read as _, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as AsyncBufReader,
};
use tokio::net::UnixListener;
use tokio::sync::Semaphore;

use crate::annotations::{
    parse_batch_lenient, AnnotationBatch, DemoScene, OverlaySnapshot, SurfaceTone,
};
use crate::capture::{capture_primary_monitor, CaptureOptions};
use crate::commands::{
    apply_annotation_batch_inner, clear_annotations, dismiss_annotation, emit_overlay,
    emit_overlay_capture_mask, emit_status, open_settings_window, set_overlay_interactive,
    toggle_prompt_bar, ManagedState,
};
use crate::platform;

const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(3);
const CAPTURE_READ_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const SERVER_READ_TIMEOUT: Duration = Duration::from_secs(5);
const SERVER_DISPATCH_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_IPC_REQUEST_BYTES: usize = 2 * 1024 * 1024;
const MAX_IPC_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CONCURRENT_IPC_CONNECTIONS: usize = 16;
const DAEMON_START_POLL_INTERVAL: Duration = Duration::from_millis(100);
const DAEMON_START_MAX_POLLS: usize = 50; // 5 seconds total

fn default_capture_with_grid() -> bool {
    true
}

fn default_capture_max_width() -> u32 {
    1280
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureIpcRequest {
    #[serde(default = "default_capture_with_grid")]
    pub with_grid: bool,
    #[serde(default = "default_capture_max_width")]
    pub max_width: u32,
}

impl Default for CaptureIpcRequest {
    fn default() -> Self {
        Self {
            with_grid: default_capture_with_grid(),
            max_width: default_capture_max_width(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureIpcResponse {
    pub jpeg_base64: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub surface_tone: SurfaceTone,
    pub with_grid: bool,
}

pub fn socket_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime_dir.trim().is_empty() {
            return PathBuf::from(runtime_dir).join("overmark.sock");
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/overmark-{uid}")).join("overmark.sock")
}

/// Ensures the socket's parent directory exists, is NOT a symlink, is owned by the current
/// effective UID, and (for the `/tmp/overmark-{uid}` fallback) has strict `0700` permissions.
fn ensure_secure_socket_parent(path: &Path, create_if_missing: bool) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "socket path has no parent directory",
        ));
    };

    let my_uid = unsafe { libc::geteuid() };
    let is_tmp_fallback = parent == Path::new(&format!("/tmp/overmark-{my_uid}"));

    if create_if_missing && is_tmp_fallback && std::fs::symlink_metadata(parent).is_err() {
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        match builder.create(parent) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }

    let meta = std::fs::symlink_metadata(parent)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "refusing insecure socket directory {} (not a real directory)",
                parent.display()
            ),
        ));
    }
    if meta.uid() != my_uid {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "refusing socket directory {} owned by uid {} (expected {my_uid})",
                parent.display(),
                meta.uid()
            ),
        ));
    }
    if is_tmp_fallback && (meta.mode() & 0o077 != 0) {
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        let recheck = std::fs::symlink_metadata(parent)?;
        if recheck.file_type().is_symlink()
            || recheck.uid() != my_uid
            || (recheck.mode() & 0o077 != 0)
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "refusing socket directory {} with unsafe permissions",
                    parent.display()
                ),
            ));
        }
    }

    Ok(())
}

fn read_line_bounded_sync<R: BufRead>(reader: &mut R, max_bytes: usize) -> std::io::Result<String> {
    let mut line = String::new();
    let mut limited = reader.take((max_bytes + 1) as u64);
    let _ = limited.read_line(&mut line)?;
    if line.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("IPC response exceeded {max_bytes} byte limit"),
        ));
    }
    Ok(line)
}

async fn read_line_bounded_async<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<String> {
    let mut line = String::new();
    let mut limited = reader.take((max_bytes + 1) as u64);
    let _ = limited.read_line(&mut line).await?;
    if line.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("IPC request exceeded {max_bytes} byte limit"),
        ));
    }
    Ok(line)
}

pub fn cleanup_socket() {
    let _ = std::fs::remove_file(socket_path());
}

pub fn send_command_with_timeout(
    cmd: &str,
    read_timeout: Duration,
) -> Result<String, std::io::Error> {
    let path = socket_path();
    ensure_secure_socket_parent(&path, false)?;
    let mut stream = UnixStream::connect(&path)?;
    stream.set_read_timeout(Some(read_timeout))?;
    stream.set_write_timeout(Some(DEFAULT_WRITE_TIMEOUT))?;
    writeln!(stream, "{cmd}")?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let line = read_line_bounded_sync(&mut reader, MAX_IPC_RESPONSE_BYTES)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

fn send_command(cmd: &str) -> Result<String, std::io::Error> {
    send_command_with_timeout(cmd, DEFAULT_READ_TIMEOUT)
}

pub fn is_daemon_running() -> bool {
    send_command_with_timeout("status", Duration::from_secs(2)).is_ok()
}

/// Ensures an Overmark GUI/overlay daemon is reachable on the Unix control socket.
/// If not already running, spawns `overmark --no-bar` fully detached from stdin/stdout/stderr
/// so zero extraneous bytes ever leak onto an MCP server's stdio streams.
pub fn ensure_daemon_running() -> Result<(), String> {
    if is_daemon_running() {
        return Ok(());
    }

    let exe = std::env::current_exe()
        .map_err(|e| format!("failed to locate overmark executable: {e}"))?;

    let mut child = Command::new(&exe)
        .arg("--no-bar")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn overmark --no-bar: {e}"))?;

    for _ in 0..DAEMON_START_MAX_POLLS {
        std::thread::sleep(DAEMON_START_POLL_INTERVAL);
        if is_daemon_running() {
            return Ok(());
        }
        if let Ok(Some(exit_status)) = child.try_wait() {
            if is_daemon_running() {
                return Ok(());
            }
            return Err(format!(
                "overmark --no-bar exited prematurely ({exit_status})"
            ));
        }
    }

    Err(format!(
        "timed out waiting for Overmark control socket at {}",
        socket_path().display()
    ))
}

fn extract_ipc_error(raw: &str) -> Option<String> {
    if let Some(msg) = raw.strip_prefix("error:") {
        return Some(msg.trim().to_string());
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return Some(err.to_string());
        }
    }
    None
}

fn parse_ipc_json<T: for<'de> Deserialize<'de>>(raw: &str, context: &str) -> Result<T, String> {
    if let Some(err) = extract_ipc_error(raw) {
        return Err(err);
    }
    serde_json::from_str(raw).map_err(|e| format!("invalid {context} response from daemon: {e}"))
}

pub fn client_snapshot() -> Result<OverlaySnapshot, String> {
    let raw = send_command("snapshot").map_err(|e| format!("IPC snapshot failed: {e}"))?;
    parse_ipc_json(&raw, "snapshot")
}

pub fn client_status() -> Result<serde_json::Value, String> {
    let raw = send_command("status").map_err(|e| format!("IPC status failed: {e}"))?;
    parse_ipc_json(&raw, "status")
}

pub fn client_capture(req: &CaptureIpcRequest) -> Result<CaptureIpcResponse, String> {
    let payload = serde_json::to_string(req)
        .map_err(|e| format!("failed to serialize capture request: {e}"))?;
    let raw = send_command_with_timeout(&format!("capture {payload}"), CAPTURE_READ_TIMEOUT)
        .map_err(|e| format!("IPC capture failed: {e}"))?;
    parse_ipc_json(&raw, "capture")
}

pub fn client_apply_batch(
    batch: &AnnotationBatch,
    surface_tone: Option<SurfaceTone>,
) -> Result<OverlaySnapshot, String> {
    let mut val = serde_json::to_value(batch)
        .map_err(|e| format!("failed to serialize annotation batch: {e}"))?;
    if let (Some(tone), Some(obj)) = (surface_tone, val.as_object_mut()) {
        let tone_val = serde_json::to_value(tone)
            .map_err(|e| format!("failed to serialize surface_tone: {e}"))?;
        obj.insert("surface_tone".into(), tone_val);
    }
    let payload = serde_json::to_string(&val)
        .map_err(|e| format!("failed to encode apply-batch payload: {e}"))?;
    let raw = send_command(&format!("apply-batch {payload}"))
        .map_err(|e| format!("IPC apply-batch failed: {e}"))?;
    parse_ipc_json(&raw, "apply-batch")
}

pub fn client_clear() -> Result<(), String> {
    let raw = send_command("clear").map_err(|e| format!("IPC clear failed: {e}"))?;
    if let Some(err) = extract_ipc_error(&raw) {
        return Err(err);
    }
    Ok(())
}

pub fn client_dismiss(id: &str) -> Result<OverlaySnapshot, String> {
    let clean_id = id.trim();
    if clean_id.is_empty() {
        return Err("annotation id must not be empty".into());
    }
    let raw = send_command(&format!("dismiss {clean_id}"))
        .map_err(|e| format!("IPC dismiss failed: {e}"))?;
    parse_ipc_json(&raw, "dismiss")
}

pub fn client_set_interactive(interactive: bool) -> Result<OverlaySnapshot, String> {
    let raw = send_command(&format!("set-interactive {interactive}"))
        .map_err(|e| format!("IPC set-interactive failed: {e}"))?;
    parse_ipc_json(&raw, "set-interactive")
}

fn parse_cli_action(arg: &str) -> Option<&'static str> {
    match arg {
        "--toggle-bar" | "toggle-bar" => Some("toggle-bar"),
        "--clear" | "clear" => Some("clear"),
        "--toggle-interact" | "toggle-interact" => Some("toggle-interact"),
        "--settings" | "settings" => Some("settings"),
        "--demo-ui" | "demo-ui" => Some("demo-ui"),
        "--demo-math" | "demo-math" => Some("demo-math"),
        "--status" | "status" => Some("status"),
        "--quit" | "quit" => Some("quit"),
        _ => None,
    }
}

fn print_help() {
    println!(
        "Overmark — desktop screen annotation companion\n\
         \n\
         USAGE:\n\
           overmark [OPTIONS | COMMAND]\n\
         \n\
         STARTUP OPTIONS:\n\
           --no-bar            Start overlay, tray & control socket with Prompt Bar hidden\n\
           --mcp               Run as a Stdio MCP server (JSON-RPC 2.0 over stdin/stdout)\n\
         \n\
         COMMANDS (sent to a running Overmark instance over {}):\n\
           --toggle-bar        Show or hide the floating Prompt Bar\n\
           --clear             Clear all active on-screen annotations\n\
           --toggle-interact   Toggle full overlay interaction lock\n\
           --settings          Open the Settings window\n\
           --demo-ui           Load the UI arrow walkthrough demo\n\
           --demo-math         Load the PDF KaTeX math derivation demo\n\
           --status            Print current runtime state as JSON\n\
           --quit              Quit the running instance\n\
           -h, --help          Show this help message\n\
         \n\
         HYPRLAND / WAYLAND KEYBINDING EXAMPLE:\n\
           bind = CTRL SHIFT, Space, exec, overmark --toggle-bar\n\
           bind = CTRL SHIFT, X,     exec, overmark --clear\n\
           bind = CTRL SHIFT, I,     exec, overmark --toggle-interact",
        socket_path().display()
    );
}

/// Processes CLI control flags, `--mcp`, and single-instance forwarding before booting Tauri.
/// Returns `Some(exit_code)` when this process should exit immediately, or `None` to start the app.
pub fn handle_cli_or_single_instance() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Some(0);
    }

    if args.iter().any(|a| a == "--mcp") {
        return Some(crate::platform::mcp::run_stdio_server());
    }

    if let Some(cmd) = args.iter().find_map(|a| parse_cli_action(a)) {
        match send_command(cmd) {
            Ok(resp) => {
                if !resp.is_empty() && resp != "ok" {
                    println!("{resp}");
                }
                return Some(0);
            }
            Err(err) => {
                eprintln!(
                    "Overmark is not running (could not reach {}): {err}",
                    socket_path().display()
                );
                return Some(1);
            }
        }
    }

    if args.iter().any(|a| a == "--no-bar") {
        if is_daemon_running() {
            return Some(0);
        }
        return None;
    }

    // No explicit control flag: if an instance is already running, toggle its prompt bar and exit.
    if args.is_empty() && send_command("toggle-bar").is_ok() {
        return Some(0);
    }

    None
}

/// Starts the background Unix socket server inside the running Tauri app.
pub fn spawn_ipc_server(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let path = socket_path();
        if let Err(err) = ensure_secure_socket_parent(&path, true) {
            eprintln!(
                "overmark: insecure socket directory for {}: {err}",
                path.display()
            );
            return;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() {
                eprintln!(
                    "overmark: refusing symlink at socket path {}",
                    path.display()
                );
                return;
            }
            let _ = std::fs::remove_file(&path);
        }

        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(err) => {
                eprintln!(
                    "overmark: failed to bind control socket {}: {err}",
                    path.display()
                );
                return;
            }
        };

        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_IPC_CONNECTIONS));
        let my_uid = unsafe { libc::geteuid() };

        loop {
            let Ok((stream, _addr)) = listener.accept().await else {
                continue;
            };
            let Ok(permit) = semaphore.clone().acquire_owned().await else {
                break;
            };
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let _permit = permit;
                match stream.peer_cred() {
                    Ok(cred) if cred.uid() == my_uid => {}
                    _ => return,
                }
                let (read_half, mut write_half) = stream.into_split();
                let mut reader = AsyncBufReader::new(read_half);
                let line = match tokio::time::timeout(
                    SERVER_READ_TIMEOUT,
                    read_line_bounded_async(&mut reader, MAX_IPC_REQUEST_BYTES),
                )
                .await
                {
                    Ok(Ok(l)) => l,
                    Ok(Err(err)) => {
                        let reply =
                            serde_json::json!({ "error": format!("IPC read error: {err}") })
                                .to_string();
                        let _ = write_half.write_all(reply.as_bytes()).await;
                        let _ = write_half.write_all(b"\n").await;
                        return;
                    }
                    Err(_) => {
                        let reply = serde_json::json!({ "error": "IPC request read timed out" })
                            .to_string();
                        let _ = write_half.write_all(reply.as_bytes()).await;
                        let _ = write_half.write_all(b"\n").await;
                        return;
                    }
                };
                let reply = match tokio::time::timeout(
                    SERVER_DISPATCH_TIMEOUT,
                    dispatch_command(&app_handle, line.trim()),
                )
                .await
                {
                    Ok(r) => r,
                    Err(_) => serde_json::json!({ "error": "IPC command timed out" }).to_string(),
                };
                let _ = write_half.write_all(reply.as_bytes()).await;
                let _ = write_half.write_all(b"\n").await;
            });
        }
    });
}

async fn dispatch_command(app: &AppHandle, cmd: &str) -> String {
    if let Some(payload) = cmd.strip_prefix("apply-batch ") {
        return handle_apply_batch(app, payload.trim());
    }
    if let Some(id) = cmd.strip_prefix("dismiss ") {
        return handle_dismiss(app, id.trim());
    }
    if let Some(val) = cmd.strip_prefix("set-interactive ") {
        return handle_set_interactive(app, val.trim());
    }
    if cmd == "capture" {
        return handle_capture(app, None).await;
    }
    if let Some(payload) = cmd.strip_prefix("capture ") {
        return handle_capture(app, Some(payload.trim())).await;
    }

    match cmd {
        "toggle-bar" => match toggle_prompt_bar(app.clone()) {
            Ok(visible) => format!("{{\"visible\":{visible}}}"),
            Err(e) => format!("error: {e}"),
        },
        "clear" => {
            let state = app.state::<ManagedState>();
            let _ = clear_annotations(app.clone(), state);
            "ok".into()
        }
        "toggle-interact" => {
            let state = app.state::<ManagedState>();
            let next = !state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .is_interactive();
            let regions = state
                .hit_regions
                .lock()
                .expect("hit_regions lock poisoned")
                .clone();
            let dragging = *state
                .overlay_dragging
                .lock()
                .expect("overlay_dragging lock poisoned");
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = platform::sync_overlay_input_regions(&overlay, next, dragging, &regions);
            }
            let snap = state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .set_interactive(next);
            emit_overlay(app, &snap);
            emit_status(app, &state);
            format!("{{\"interactive\":{next}}}")
        }
        "settings" => match open_settings_window(app.clone()) {
            Ok(()) => "ok".into(),
            Err(e) => format!("error: {e}"),
        },
        "demo-ui" => {
            let state = app.state::<ManagedState>();
            let batch = crate::annotations::build_demo_scene(DemoScene::UiWalkthrough);
            let snap = state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .apply_batch(batch);
            emit_overlay(app, &snap);
            emit_status(app, &state);
            "ok".into()
        }
        "demo-math" => {
            let state = app.state::<ManagedState>();
            let batch = crate::annotations::build_demo_scene(DemoScene::PdfMathDerivation);
            let snap = state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .apply_batch(batch);
            emit_overlay(app, &snap);
            emit_status(app, &state);
            "ok".into()
        }
        "status" => {
            let state = app.state::<ManagedState>();
            serde_json::to_string(&state.runtime_state()).unwrap_or_else(|_| "{}".into())
        }
        "snapshot" => {
            let state = app.state::<ManagedState>();
            let snap = state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .snapshot();
            serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into())
        }
        "quit" => {
            if let Some(state) = app.try_state::<ManagedState>() {
                state.invalidate_active_turn();
            }
            cleanup_socket();
            app.exit(0);
            "ok".into()
        }
        other => format!("error: unknown command '{other}'"),
    }
}

fn handle_apply_batch(app: &AppHandle, payload_json: &str) -> String {
    let parsed_value: serde_json::Value = match serde_json::from_str(payload_json) {
        Ok(v) => v,
        Err(err) => {
            return serde_json::json!({
                "error": format!("invalid apply-batch JSON: {err}")
            })
            .to_string();
        }
    };

    let surface_tone = match parsed_value.get("surface_tone") {
        None | Some(serde_json::Value::Null) => None,
        Some(tone_val) => match serde_json::from_value::<SurfaceTone>(tone_val.clone()) {
            Ok(tone) => Some(tone),
            Err(err) => {
                return serde_json::json!({
                    "error": format!("invalid surface_tone: {err}")
                })
                .to_string();
            }
        },
    };

    let batch = match parse_batch_lenient(payload_json) {
        Ok(b) => b,
        Err(err) => {
            return serde_json::json!({
                "error": format!("invalid annotation batch: {err}")
            })
            .to_string();
        }
    };

    let state = app.state::<ManagedState>();
    if let Some(tone) = surface_tone {
        state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .set_surface_tone(tone);
    }

    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::sync_window_to_focused_monitor(&overlay);
    }

    let status_text = match batch
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(summary) => format!("MCP: {summary}"),
        None => format!("MCP: {} Annotation(en)", batch.annotations.len()),
    };
    *state.last_error.lock().expect("last_error lock poisoned") = None;
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some(status_text);

    let snap = apply_annotation_batch_inner(app, &state, batch);
    if snap.annotations.is_empty() {
        state
            .hit_regions
            .lock()
            .expect("hit_regions lock poisoned")
            .clear();
        *state
            .overlay_dragging
            .lock()
            .expect("overlay_dragging lock poisoned") = false;
        if let Some(overlay) = app.get_webview_window("overlay") {
            let _ = platform::sync_overlay_input_regions(&overlay, snap.interactive, false, &[]);
        }
    }

    serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into())
}

fn handle_dismiss(app: &AppHandle, id: &str) -> String {
    if id.is_empty() {
        return serde_json::json!({ "error": "missing annotation id" }).to_string();
    }
    let state = app.state::<ManagedState>();
    let snap = dismiss_annotation(app.clone(), state, id.to_string());
    serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into())
}

fn handle_set_interactive(app: &AppHandle, value: &str) -> String {
    let interactive = match value {
        "true" => true,
        "false" => false,
        other => {
            return serde_json::json!({
                "error": format!("expected 'true' or 'false', got '{other}'")
            })
            .to_string();
        }
    };
    let state = app.state::<ManagedState>();
    match set_overlay_interactive(app.clone(), state, interactive) {
        Ok(snap) => serde_json::to_string(&snap).unwrap_or_else(|_| "{}".into()),
        Err(err) => serde_json::json!({ "error": err }).to_string(),
    }
}

async fn handle_capture(app: &AppHandle, payload_json: Option<&str>) -> String {
    let req: CaptureIpcRequest = match payload_json.map(str::trim).filter(|s| !s.is_empty()) {
        None => CaptureIpcRequest::default(),
        Some(raw) => match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(err) => {
                return serde_json::json!({
                    "error": format!("invalid capture options: {err}")
                })
                .to_string();
            }
        },
    };

    let state = app.state::<ManagedState>();
    let _capture_guard = state.capture_lock.lock().await;

    let (excluded_apps, exclude_overlay) = {
        let cfg = state.config.lock().expect("config lock poisoned");
        (cfg.excluded_apps.clone(), cfg.exclude_overlay_from_capture)
    };

    let privacy_res =
        tokio::task::spawn_blocking(move || platform::detect_visible_excluded_app(&excluded_apps))
            .await;
    match privacy_res {
        Ok(Ok(None)) => {}
        Ok(Ok(Some(app_name))) => {
            return serde_json::json!({
                "error": format!("Screenshot blockiert: Geschützte App sichtbar ({app_name})")
            })
            .to_string();
        }
        Ok(Err(err_msg)) => {
            return serde_json::json!({ "error": err_msg }).to_string();
        }
        Err(join_err) => {
            return serde_json::json!({
                "error": format!("Screenshot blockiert: Fensterprüfung fehlgeschlagen ({join_err})")
            })
            .to_string();
        }
    }

    let has_annotations = !state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .snapshot()
        .annotations
        .is_empty();

    let masked_overlay = if exclude_overlay && has_annotations {
        emit_overlay_capture_mask(app, true);
        tokio::time::sleep(Duration::from_millis(65)).await;
        true
    } else {
        false
    };

    let capture_opts = CaptureOptions {
        max_width: req.max_width.clamp(320, 3840),
        jpeg_quality: 80,
        draw_coordinate_grid: req.with_grid,
    };

    let capture_result =
        tokio::task::spawn_blocking(move || capture_primary_monitor(&capture_opts))
            .await
            .map_err(|e| e.to_string())
            .and_then(|inner| inner.map_err(|e| e.to_string()));

    if masked_overlay {
        emit_overlay_capture_mask(app, false);
    }

    match capture_result {
        Ok(frame) => {
            state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .set_surface_tone(frame.surface_tone);

            let response = CaptureIpcResponse {
                jpeg_base64: frame.jpeg_base64,
                width: frame.width,
                height: frame.height,
                original_width: frame.original_width,
                original_height: frame.original_height,
                surface_tone: frame.surface_tone,
                with_grid: req.with_grid,
            };
            serde_json::to_string(&response).unwrap_or_else(|e| {
                serde_json::json!({ "error": format!("failed to serialize capture response: {e}") })
                    .to_string()
            })
        }
        Err(err) => serde_json::json!({ "error": err }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_cli_control_flags() {
        assert_eq!(parse_cli_action("--toggle-bar"), Some("toggle-bar"));
        assert_eq!(parse_cli_action("toggle-bar"), Some("toggle-bar"));
        assert_eq!(parse_cli_action("--clear"), Some("clear"));
        assert_eq!(
            parse_cli_action("--toggle-interact"),
            Some("toggle-interact")
        );
        assert_eq!(parse_cli_action("--demo-math"), Some("demo-math"));
        assert_eq!(parse_cli_action("--status"), Some("status"));
        assert_eq!(parse_cli_action("--quit"), Some("quit"));
        assert_eq!(parse_cli_action("--mcp"), None);
        assert_eq!(parse_cli_action("--no-bar"), None);
        assert_eq!(parse_cli_action("--unknown"), None);
    }

    #[test]
    fn capture_ipc_request_uses_expected_defaults() {
        let parsed: CaptureIpcRequest =
            serde_json::from_str("{}").expect("empty JSON should deserialize with defaults");
        assert!(parsed.with_grid);
        assert_eq!(parsed.max_width, 1280);
    }

    #[test]
    fn extracts_ipc_errors_from_json_and_legacy_text() {
        assert_eq!(
            extract_ipc_error("error: unknown command 'foo'").as_deref(),
            Some("unknown command 'foo'")
        );
        assert_eq!(
            extract_ipc_error(
                r#"{"error":"Screenshot blockiert: Geschützte App sichtbar (1Password)"}"#
            )
            .as_deref(),
            Some("Screenshot blockiert: Geschützte App sichtbar (1Password)")
        );
        assert_eq!(extract_ipc_error(r#"{"annotations":[]}"#), None);
    }

    #[test]
    fn bounded_sync_line_reader_rejects_oversized_payloads() {
        let mut ok_reader = std::io::Cursor::new(b"hello\n");
        assert_eq!(
            read_line_bounded_sync(&mut ok_reader, 16).unwrap(),
            "hello\n"
        );

        let mut too_big = std::io::Cursor::new(b"0123456789abcdef\n");
        let err = read_line_bounded_sync(&mut too_big, 8).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }
}
