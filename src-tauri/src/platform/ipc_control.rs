//! Cross-platform local control IPC and CLI dispatcher for Linux, macOS, and Windows,
//! plus the Stdio MCP server bridge (`overmark --mcp`).
//!
//! Transport:
//! - Unix (Linux & macOS): `0600` Unix domain socket in a user-owned `0700` directory,
//!   verified via `SO_PEERCRED` (Linux) or `getpeereid` (macOS).
//! - Windows: Ephemeral `127.0.0.1:0` loopback TCP listener authenticated by a per-process
//!   32-byte random hex token written atomically to `%LOCALAPPDATA%\Overmark\ipc.json`.

use std::io::{BufRead, BufReader, Read as _, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::path::Path;

#[cfg(windows)]
use std::net::{SocketAddr, TcpStream};
#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as AsyncBufReader,
};
use tokio::sync::Semaphore;

use crate::annotations::{
    parse_batch_lenient, AnnotationBatch, DemoScene, OverlaySnapshot, SurfaceTone,
};
use crate::capture::{capture_primary_monitor, CaptureOptions};
use crate::commands::{
    apply_annotation_batch_with_workspace, clear_annotations, dismiss_annotation, emit_overlay,
    emit_overlay_capture_mask, handle_notify_click, load_demo_scene_with_workspace,
    on_workspace_changed, open_settings_window, set_overlay_interactive, ManagedState,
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
const DAEMON_START_MAX_POLLS: usize = 80; // 8 seconds total

#[cfg(any(all(unix, not(target_os = "linux")), test))]
const MAX_MACOS_SOCK_PATH_BYTES: usize = 96;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Tracks whether *this* process owns the active IPC listener so only the daemon process
/// deletes the socket / `ipc.json` endpoint on clean exit.
static IPC_SERVER_STARTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAction {
    Exit(i32),
    StartDaemon { open_settings: bool },
}

fn default_capture_max_width() -> u32 {
    1280
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureIpcRequest {
    /// When `None`, falls back to the user's `AppConfig.send_coordinate_grid` preference.
    #[serde(default)]
    pub with_grid: Option<bool>,
    #[serde(default = "default_capture_max_width")]
    pub max_width: u32,
}

impl Default for CaptureIpcRequest {
    fn default() -> Self {
        Self {
            with_grid: None,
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

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct WindowsIpcInfo {
    port: u16,
    token: String,
    pid: u32,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AuthenticatedIpcRequest {
    token: String,
    command: String,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn generate_auth_token() -> String {
    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    let mut hex = String::with_capacity(64);
    for byte in a.as_bytes().iter().chain(b.as_bytes().iter()) {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

#[cfg_attr(not(windows), allow(dead_code))]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg_attr(not(windows), allow(dead_code))]
fn verify_authenticated_line(line: &str, expected_token: &str) -> Result<String, &'static str> {
    let req: AuthenticatedIpcRequest =
        serde_json::from_str(line).map_err(|_| "invalid IPC request JSON")?;
    if !constant_time_eq(req.token.as_bytes(), expected_token.as_bytes()) {
        return Err("unauthorized IPC token");
    }
    Ok(req.command)
}

#[cfg(any(all(unix, not(target_os = "linux")), test))]
fn select_macos_socket_path(
    xdg_runtime_dir: Option<&str>,
    tmpdir: Option<&str>,
    uid: u32,
    tmpdir_is_safe: bool,
) -> PathBuf {
    if let Some(runtime_dir) = xdg_runtime_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(runtime_dir.trim_end_matches('/')).join("overmark.sock");
        if candidate.as_os_str().len() < MAX_MACOS_SOCK_PATH_BYTES {
            return candidate;
        }
    }
    if tmpdir_is_safe {
        if let Some(dir) = tmpdir.map(str::trim).filter(|s| !s.is_empty()) {
            let candidate = PathBuf::from(dir.trim_end_matches('/')).join("overmark.sock");
            if candidate.as_os_str().len() < MAX_MACOS_SOCK_PATH_BYTES {
                return candidate;
            }
        }
    }
    PathBuf::from(format!("/tmp/overmark-{uid}")).join("overmark.sock")
}

#[cfg(all(unix, not(target_os = "linux")))]
fn is_safe_owned_private_dir(dir: &Path, my_uid: libc::uid_t) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    !meta.file_type().is_symlink()
        && meta.is_dir()
        && meta.uid() == my_uid
        && (meta.mode() & 0o077 == 0)
}

#[cfg(unix)]
pub fn socket_path() -> PathBuf {
    let uid = unsafe { libc::geteuid() };

    #[cfg(target_os = "linux")]
    {
        if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
            let trimmed = runtime_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("overmark.sock");
            }
        }
        PathBuf::from(format!("/tmp/overmark-{uid}")).join("overmark.sock")
    }

    #[cfg(not(target_os = "linux"))]
    {
        let xdg = std::env::var("XDG_RUNTIME_DIR").ok();
        let tmpdir = std::env::var("TMPDIR").ok();
        let tmpdir_is_safe = tmpdir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| PathBuf::from(s.trim_end_matches('/')))
            .is_some_and(|dir| is_safe_owned_private_dir(&dir, uid));

        select_macos_socket_path(xdg.as_deref(), tmpdir.as_deref(), uid, tmpdir_is_safe)
    }
}

#[cfg(windows)]
pub fn windows_ipc_file_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("Overmark").join("ipc.json");
        }
    }
    std::env::temp_dir().join("overmark-ipc.json")
}

pub fn ipc_endpoint_display() -> String {
    #[cfg(unix)]
    {
        socket_path().display().to_string()
    }
    #[cfg(windows)]
    {
        windows_ipc_file_path().display().to_string()
    }
}

/// Ensures the Unix socket's parent directory exists, is NOT a symlink, is owned by the current
/// effective UID, and (for the `/tmp/overmark-{uid}` fallback) has strict `0700` permissions.
#[cfg(unix)]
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

#[cfg(unix)]
fn verify_peer_uid(stream: &tokio::net::UnixStream, my_uid: libc::uid_t) -> bool {
    #[cfg(target_os = "linux")]
    {
        matches!(stream.peer_cred(), Ok(cred) if cred.uid() == my_uid)
    }

    #[cfg(not(target_os = "linux"))]
    {
        use std::os::unix::io::AsRawFd;
        let mut euid: libc::uid_t = 0;
        let mut egid: libc::gid_t = 0;
        // SAFETY: `stream.as_raw_fd()` is an open Unix domain socket and `euid`/`egid` are valid pointers.
        let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) };
        rc == 0 && euid == my_uid
    }
}

#[cfg(windows)]
fn write_windows_ipc_info_atomic(info: &WindowsIpcInfo) -> std::io::Result<PathBuf> {
    let path = windows_ipc_file_path();
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "IPC info path has no parent directory",
        ));
    };
    std::fs::create_dir_all(parent)?;

    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing symlink at IPC file {}", path.display()),
            ));
        }
    }

    let tmp_name = format!("ipc.{}.{}.tmp", info.pid, uuid::Uuid::new_v4());
    let tmp_path = parent.join(tmp_name);
    let payload = serde_json::to_vec(info)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&tmp_path, payload)?;

    match std::fs::rename(&tmp_path, &path) {
        Ok(()) => Ok(path),
        Err(_) => {
            // On Windows, `rename` fails if the target already exists; remove stale file and retry.
            let _ = std::fs::remove_file(&path);
            if let Err(err) = std::fs::rename(&tmp_path, &path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(err);
            }
            Ok(path)
        }
    }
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

/// Cleans up the local IPC endpoint (Unix socket or Windows `ipc.json`) if owned by this process.
pub fn cleanup_ipc() {
    if !IPC_SERVER_STARTED.swap(false, Ordering::SeqCst) {
        return;
    }

    #[cfg(unix)]
    {
        let path = socket_path();
        if let Ok(meta) = std::fs::symlink_metadata(&path) {
            if !meta.file_type().is_symlink() {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    #[cfg(windows)]
    {
        let path = windows_ipc_file_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(info) = serde_json::from_str::<WindowsIpcInfo>(&raw) {
                if info.pid != std::process::id() {
                    return;
                }
            }
        }
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(unix)]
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

#[cfg(windows)]
pub fn send_command_with_timeout(
    cmd: &str,
    read_timeout: Duration,
) -> Result<String, std::io::Error> {
    let path = windows_ipc_file_path();
    let raw = std::fs::read_to_string(&path)?;
    let info: WindowsIpcInfo = serde_json::from_str(&raw)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    stream.set_read_timeout(Some(read_timeout))?;
    stream.set_write_timeout(Some(DEFAULT_WRITE_TIMEOUT))?;

    let envelope = AuthenticatedIpcRequest {
        token: info.token,
        command: cmd.to_string(),
    };
    let encoded = serde_json::to_string(&envelope)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    writeln!(stream, "{encoded}")?;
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

/// Ensures an Overmark GUI/overlay daemon is reachable on the local control IPC endpoint.
/// If not already running, spawns `overmark --no-bar` detached with stdin/stdout/stderr redirected
/// to null so zero stray bytes ever leak onto an MCP server's stdio streams.
pub fn ensure_daemon_running() -> Result<(), String> {
    if is_daemon_running() {
        return Ok(());
    }

    let exe = std::env::current_exe()
        .map_err(|e| format!("failed to locate overmark executable: {e}"))?;

    let mut cmd = Command::new(&exe);
    cmd.arg("--no-bar")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn overmark daemon: {e}"))?;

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
                "overmark daemon exited prematurely ({exit_status})"
            ));
        }
    }

    Err(format!(
        "timed out waiting for Overmark control IPC at {}",
        ipc_endpoint_display()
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

const NOTIFY_CLICK_IPC_PAYLOAD: &str = r#"{"cmd":"notify-click"}"#;

pub fn is_click_notify_flag(arg: &str) -> bool {
    matches!(arg, "--click" | "--notify-click")
}

/// Ultra-fast fire-and-forget click notification over the local IPC socket.
/// Silently succeeds even when Overmark is not running.
pub fn notify_click_fire_and_forget() {
    #[cfg(unix)]
    {
        let path = socket_path();
        if ensure_secure_socket_parent(&path, false).is_err() {
            return;
        }
        let Ok(mut stream) = UnixStream::connect(&path) else {
            return;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
        let _ = writeln!(stream, "{NOTIFY_CLICK_IPC_PAYLOAD}");
        let _ = stream.flush();
    }

    #[cfg(windows)]
    {
        let path = windows_ipc_file_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(info) = serde_json::from_str::<WindowsIpcInfo>(&raw) else {
            return;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(200)) else {
            return;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
        let envelope = AuthenticatedIpcRequest {
            token: info.token,
            command: NOTIFY_CLICK_IPC_PAYLOAD.to_string(),
        };
        if let Ok(encoded) = serde_json::to_string(&envelope) {
            let _ = writeln!(stream, "{encoded}");
            let _ = stream.flush();
        }
    }
}

fn is_notify_click_ipc_command(cmd: &str) -> bool {
    if cmd == "notify-click" || cmd == NOTIFY_CLICK_IPC_PAYLOAD {
        return true;
    }
    if cmd.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(cmd) {
            return val.get("cmd").and_then(|v| v.as_str()) == Some("notify-click");
        }
    }
    false
}

fn parse_cli_action(arg: &str) -> Option<&'static str> {
    match arg {
        "--clear" | "clear" => Some("clear"),
        "--toggle-interact" | "toggle-interact" => Some("toggle-interact"),
        "--demo-ui" | "demo-ui" => Some("demo-ui"),
        "--demo-math" | "demo-math" => Some("demo-math"),
        "--status" | "status" => Some("status"),
        "--quit" | "quit" => Some("quit"),
        _ => None,
    }
}

fn print_help() {
    println!(
        "Overmark — transparent desktop annotation overlay & MCP server\n\
         \n\
         USAGE:\n\
           overmark [OPTIONS | COMMAND]\n\
         \n\
         STARTUP OPTIONS:\n\
           --mcp               Run as a Stdio MCP server (JSON-RPC 2.0 over stdin/stdout)\n\
           --settings          Open the Settings window (starts daemon if not running)\n\
           --no-bar            Start background overlay, tray & IPC silently (accepted alias)\n\
           -V, --version       Print Overmark version\n\
           -h, --help          Show this help message\n\
         \n\
         COMMANDS (sent to a running Overmark instance via {}):\n\
           --clear             Clear all active on-screen annotations\n\
           --click             Notify running instance of a pass-through click (alias: --notify-click)\n\
           --toggle-interact   Toggle full overlay interaction lock\n\
           --demo-ui           Load the UI arrow walkthrough demo\n\
           --demo-math         Load the PDF KaTeX math derivation demo\n\
           --status            Print current runtime state as JSON\n\
           --quit              Quit the running instance\n\
         \n\
         HYPRLAND / WAYLAND KEYBINDING EXAMPLE:\n\
           bind = CTRL SHIFT, X, exec, overmark --clear\n\
           bind = CTRL SHIFT, I, exec, overmark --toggle-interact",
        ipc_endpoint_display()
    );
}

/// Processes CLI control flags, `--mcp`, and single-instance forwarding before booting Tauri.
pub fn handle_cli_or_single_instance() -> CliAction {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| is_click_notify_flag(a)) {
        notify_click_fire_and_forget();
        return CliAction::Exit(0);
    }

    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return CliAction::Exit(0);
    }

    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("overmark {}", env!("CARGO_PKG_VERSION"));
        return CliAction::Exit(0);
    }

    if args.iter().any(|a| a == "--mcp") {
        return CliAction::Exit(crate::platform::mcp::run_stdio_server());
    }

    if args.iter().any(|a| a == "--settings" || a == "settings") {
        if send_command("settings").is_ok() {
            return CliAction::Exit(0);
        }
        return CliAction::StartDaemon {
            open_settings: true,
        };
    }

    if let Some(cmd) = args.iter().find_map(|a| parse_cli_action(a)) {
        match send_command(cmd) {
            Ok(resp) => {
                if !resp.is_empty() && resp != "ok" {
                    println!("{resp}");
                }
                return CliAction::Exit(0);
            }
            Err(err) => {
                eprintln!(
                    "Overmark is not running (could not reach {}): {err}",
                    ipc_endpoint_display()
                );
                return CliAction::Exit(1);
            }
        }
    }

    if args.iter().any(|a| a == "--no-bar") {
        if is_daemon_running() {
            return CliAction::Exit(0);
        }
        return CliAction::StartDaemon {
            open_settings: false,
        };
    }

    // Single-instance behavior: if another Overmark instance is already running and the user
    // launches `overmark` with no flags (or macOS LaunchServices `-psn_*`), focus Settings and exit.
    let no_user_flags = args.is_empty() || args.iter().all(|a| a.starts_with("-psn_"));
    if no_user_flags && send_command("settings").is_ok() {
        return CliAction::Exit(0);
    }

    CliAction::StartDaemon {
        open_settings: false,
    }
}

/// Starts the background local control IPC server inside the running Tauri app.
#[cfg(unix)]
pub fn spawn_ipc_server(app: AppHandle) {
    use tokio::net::UnixListener;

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

        IPC_SERVER_STARTED.store(true, Ordering::SeqCst);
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
                if !verify_peer_uid(&stream, my_uid) {
                    return;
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

/// Starts the background loopback TCP control IPC server on Windows with per-process token auth.
#[cfg(windows)]
pub fn spawn_ipc_server(app: AppHandle) {
    use tokio::net::TcpListener;

    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind("127.0.0.1:0").await {
            Ok(l) => l,
            Err(err) => {
                eprintln!("overmark: failed to bind Windows IPC loopback listener: {err}");
                return;
            }
        };

        let port = match listener.local_addr() {
            Ok(addr) => addr.port(),
            Err(err) => {
                eprintln!("overmark: failed to query Windows IPC local port: {err}");
                return;
            }
        };

        let token = Arc::new(generate_auth_token());
        let info = WindowsIpcInfo {
            port,
            token: (*token).clone(),
            pid: std::process::id(),
        };
        if let Err(err) = write_windows_ipc_info_atomic(&info) {
            eprintln!("overmark: failed to write Windows IPC info file: {err}");
            return;
        }

        IPC_SERVER_STARTED.store(true, Ordering::SeqCst);
        let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_IPC_CONNECTIONS));

        loop {
            let Ok((stream, _addr)) = listener.accept().await else {
                continue;
            };
            let Ok(permit) = semaphore.clone().acquire_owned().await else {
                break;
            };
            let app_handle = app.clone();
            let expected_token = token.clone();
            tauri::async_runtime::spawn(async move {
                let _permit = permit;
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

                let cmd = match verify_authenticated_line(line.trim(), &expected_token) {
                    Ok(c) => c,
                    Err(err) => {
                        let reply = serde_json::json!({ "error": err }).to_string();
                        let _ = write_half.write_all(reply.as_bytes()).await;
                        let _ = write_half.write_all(b"\n").await;
                        return;
                    }
                };

                let reply = match tokio::time::timeout(
                    SERVER_DISPATCH_TIMEOUT,
                    dispatch_command(&app_handle, cmd.trim()),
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
    if is_notify_click_ipc_command(cmd) {
        let dismissed = handle_notify_click(app).await;
        return format!("{{\"dismissed\":{dismissed}}}");
    }
    if let Some(payload) = cmd.strip_prefix("apply-batch ") {
        return handle_apply_batch(app, payload.trim()).await;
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
            match set_overlay_interactive(app.clone(), state, next) {
                Ok(_) => format!("{{\"interactive\":{next}}}"),
                Err(e) => format!("error: {e}"),
            }
        }
        "settings" => match open_settings_window(app.clone()) {
            Ok(()) => "ok".into(),
            Err(e) => format!("error: {e}"),
        },
        "demo-ui" => {
            let current_ws = tokio::task::spawn_blocking(platform::active_workspace_id)
                .await
                .ok()
                .flatten();
            let state = app.state::<ManagedState>();
            let _ =
                load_demo_scene_with_workspace(app, &state, DemoScene::UiWalkthrough, current_ws);
            "ok".into()
        }
        "demo-math" => {
            let current_ws = tokio::task::spawn_blocking(platform::active_workspace_id)
                .await
                .ok()
                .flatten();
            let state = app.state::<ManagedState>();
            let _ = load_demo_scene_with_workspace(
                app,
                &state,
                DemoScene::PdfMathDerivation,
                current_ws,
            );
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
            platform::cleanup_click_to_dismiss_monitor();
            cleanup_ipc();
            app.exit(0);
            "ok".into()
        }
        other => format!("error: unknown command '{other}'"),
    }
}

async fn handle_apply_batch(app: &AppHandle, payload_json: &str) -> String {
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

    // Query active desktop workspace off-thread without holding any mutex so drawings are
    // always stamped onto the true current workspace.
    let current_ws = tokio::task::spawn_blocking(platform::active_workspace_id)
        .await
        .ok()
        .flatten();

    let state = app.state::<ManagedState>();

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
        None => format!("MCP: {} annotation(s)", batch.annotations.len()),
    };
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some(status_text);

    let snap = apply_annotation_batch_with_workspace(app, &state, batch, surface_tone, current_ws);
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

    let (excluded_apps, exclude_overlay, default_grid) = {
        let cfg = state.config.lock().expect("config lock poisoned");
        (
            cfg.excluded_apps.clone(),
            cfg.exclude_overlay_from_capture,
            cfg.send_coordinate_grid,
        )
    };

    let privacy_res =
        tokio::task::spawn_blocking(move || platform::detect_visible_excluded_app(&excluded_apps))
            .await;
    match privacy_res {
        Ok(Ok(None)) => {}
        Ok(Ok(Some(app_name))) => {
            return serde_json::json!({
                "error": format!("Capture blocked: protected app visible ({app_name})")
            })
            .to_string();
        }
        Ok(Err(err_msg)) => {
            return serde_json::json!({ "error": err_msg }).to_string();
        }
        Err(join_err) => {
            return serde_json::json!({
                "error": format!("Capture blocked: window check failed ({join_err})")
            })
            .to_string();
        }
    }

    // Sync active workspace off-thread before checking whether any visible annotations need masking.
    if let Ok(Some(current_ws)) = tokio::task::spawn_blocking(platform::active_workspace_id).await {
        on_workspace_changed(app, Some(current_ws));
    }

    // On Linux (Wayland/X11), use instant DOM masking instead of hiding the layer-shell window
    // so Hyprland `fadeLayersOut` never leaves alpha ghosting in captures.
    // On macOS/Windows, OS-level window capture exclusion (`NSWindowSharingNone` /
    // `WDA_EXCLUDEFROMCAPTURE`) handles self-exclusion natively with zero flicker.
    #[cfg(target_os = "linux")]
    let masked_overlay = {
        let has_annotations = !state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .snapshot()
            .annotations
            .is_empty();
        if exclude_overlay && has_annotations {
            emit_overlay_capture_mask(app, true);
            tokio::time::sleep(Duration::from_millis(65)).await;
            true
        } else {
            false
        }
    };
    #[cfg(not(target_os = "linux"))]
    let masked_overlay = {
        let _ = exclude_overlay;
        false
    };

    let with_grid = req.with_grid.unwrap_or(default_grid);
    let capture_opts = CaptureOptions {
        max_width: req.max_width.clamp(320, 3840),
        jpeg_quality: 80,
        draw_coordinate_grid: with_grid,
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
            let updated_snapshot = {
                let mut store = state.annotations.lock().expect("annotations lock poisoned");
                if store.set_surface_tone(frame.surface_tone) {
                    let snap = store.snapshot();
                    if !snap.annotations.is_empty() {
                        Some(snap)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(snap) = updated_snapshot {
                emit_overlay(app, &snap);
            }

            let response = CaptureIpcResponse {
                jpeg_base64: frame.jpeg_base64,
                width: frame.width,
                height: frame.height,
                original_width: frame.original_width,
                original_height: frame.original_height,
                surface_tone: frame.surface_tone,
                with_grid,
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
    fn parses_cli_control_flags() {
        assert_eq!(parse_cli_action("--clear"), Some("clear"));
        assert_eq!(parse_cli_action("clear"), Some("clear"));
        assert_eq!(
            parse_cli_action("--toggle-interact"),
            Some("toggle-interact")
        );
        assert_eq!(parse_cli_action("--demo-ui"), Some("demo-ui"));
        assert_eq!(parse_cli_action("--demo-math"), Some("demo-math"));
        assert_eq!(parse_cli_action("--status"), Some("status"));
        assert_eq!(parse_cli_action("--quit"), Some("quit"));
        assert_eq!(parse_cli_action("--toggle-bar"), None);
        assert_eq!(parse_cli_action("--settings"), None);
        assert_eq!(parse_cli_action("--mcp"), None);
        assert_eq!(parse_cli_action("--no-bar"), None);
        assert_eq!(parse_cli_action("--unknown"), None);
        assert!(is_click_notify_flag("--click"));
        assert!(is_click_notify_flag("--notify-click"));
        assert!(!is_click_notify_flag("--clear"));
        assert!(is_notify_click_ipc_command("notify-click"));
        assert!(is_notify_click_ipc_command(r#"{"cmd":"notify-click"}"#));
        assert!(is_notify_click_ipc_command(r#"{ "cmd": "notify-click" }"#));
        assert!(!is_notify_click_ipc_command(r#"{"cmd":"clear"}"#));
        assert!(!is_notify_click_ipc_command("clear"));
    }

    #[test]
    fn capture_ipc_request_uses_expected_defaults() {
        let parsed: CaptureIpcRequest =
            serde_json::from_str("{}").expect("empty JSON should deserialize with defaults");
        assert_eq!(parsed.with_grid, None);
        assert_eq!(parsed.max_width, 1280);

        let explicit: CaptureIpcRequest =
            serde_json::from_str(r#"{"with_grid":false,"max_width":1600}"#)
                .expect("explicit fields should deserialize");
        assert_eq!(explicit.with_grid, Some(false));
        assert_eq!(explicit.max_width, 1600);
    }

    #[test]
    fn extracts_ipc_errors_from_json_and_legacy_text() {
        assert_eq!(
            extract_ipc_error("error: unknown command 'foo'").as_deref(),
            Some("unknown command 'foo'")
        );
        assert_eq!(
            extract_ipc_error(r#"{"error":"Capture blocked: protected app visible (1Password)"}"#)
                .as_deref(),
            Some("Capture blocked: protected app visible (1Password)")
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

    #[test]
    fn macos_socket_path_respects_sun_path_limit_and_tmpdir_safety() {
        // Prefers short XDG_RUNTIME_DIR
        assert_eq!(
            select_macos_socket_path(
                Some("/run/user/501"),
                Some("/var/folders/aa/bb/T/"),
                501,
                true
            ),
            PathBuf::from("/run/user/501/overmark.sock")
        );

        // Uses safe short TMPDIR when XDG_RUNTIME_DIR is absent
        assert_eq!(
            select_macos_socket_path(None, Some("/var/folders/aa/bb/T/"), 501, true),
            PathBuf::from("/var/folders/aa/bb/T/overmark.sock")
        );

        // Rejects overlong TMPDIR (>= 96 bytes) and falls back to /tmp/overmark-{uid}
        let huge_dir = format!("/var/folders/{}/T/", "a".repeat(90));
        assert_eq!(
            select_macos_socket_path(None, Some(&huge_dir), 501, true),
            PathBuf::from("/tmp/overmark-501/overmark.sock")
        );

        // Rejects unsafe TMPDIR and falls back to /tmp/overmark-{uid}
        assert_eq!(
            select_macos_socket_path(None, Some("/var/folders/aa/bb/T/"), 501, false),
            PathBuf::from("/tmp/overmark-501/overmark.sock")
        );
    }

    #[test]
    fn windows_auth_token_and_constant_time_verification() {
        let t1 = generate_auth_token();
        let t2 = generate_auth_token();
        assert_eq!(t1.len(), 64);
        assert!(t1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(t1, t2);

        assert!(constant_time_eq(t1.as_bytes(), t1.as_bytes()));
        assert!(!constant_time_eq(t1.as_bytes(), t2.as_bytes()));
        assert!(!constant_time_eq(b"short", b"longer"));

        let valid_line = serde_json::to_string(&AuthenticatedIpcRequest {
            token: t1.clone(),
            command: "status".into(),
        })
        .unwrap();
        assert_eq!(
            verify_authenticated_line(&valid_line, &t1),
            Ok("status".into())
        );

        // Wrong token rejected
        let wrong_line = serde_json::to_string(&AuthenticatedIpcRequest {
            token: t2,
            command: "quit".into(),
        })
        .unwrap();
        assert!(verify_authenticated_line(&wrong_line, &t1).is_err());

        // Missing token or plain text rejected
        assert!(verify_authenticated_line(r#"{"command":"quit"}"#, &t1).is_err());
        assert!(verify_authenticated_line("quit", &t1).is_err());
    }
}
