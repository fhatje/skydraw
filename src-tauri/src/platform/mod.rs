pub mod ipc_control;
#[cfg(target_os = "linux")]
pub mod layer_shell;
pub mod mcp;

use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, LogicalSize, Position, Size, WebviewWindow};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HitRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl HitRect {
    pub fn contains_with_pad(&self, px: f64, py: f64, pad: f64) -> bool {
        px >= self.x - pad
            && px <= self.x + self.w + pad
            && py >= self.y - pad
            && py <= self.y + self.h + pad
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlatformCapabilities {
    pub os: &'static str,
    pub display_server: &'static str,
    pub click_through_supported: bool,
    pub capture_self_exclusion_supported: bool,
    pub excluded_apps_supported: bool,
    pub global_click_dismiss_supported: bool,
    pub notes: Option<&'static str>,
}

#[cfg(target_os = "linux")]
mod linux_state {
    use std::collections::HashMap;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    use gdk::prelude::MonitorExt as _;
    use gtk::prelude::WidgetExt as _;

    use super::{match_excluded_app, HitRect};

    pub static LAYER_SHELL_ACTIVE: AtomicBool = AtomicBool::new(false);
    pub static HYPR_CLICK_BINDS_ACTIVE: AtomicBool = AtomicBool::new(false);
    static HYPR_CLICK_BINDS_DESIRED: AtomicBool = AtomicBool::new(false);

    #[derive(Debug, Default)]
    struct HyprClickBindState {
        left_backend: Option<super::HyprBindBackend>,
        right_backend: Option<super::HyprBindBackend>,
        preferred_backend: Option<super::HyprBindBackend>,
    }

    fn hypr_click_bind_state() -> &'static Mutex<HyprClickBindState> {
        static STATE: OnceLock<Mutex<HyprClickBindState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(HyprClickBindState::default()))
    }

    fn detect_hyprland_bind_backend() -> super::HyprBindBackend {
        if let Ok(out) = Command::new("hyprctl").arg("status").output() {
            if out.status.success()
                && std::str::from_utf8(&out.stdout).is_ok_and(super::hyprland_status_uses_lua)
            {
                return super::HyprBindBackend::LuaEval;
            }
        }
        super::HyprBindBackend::ClassicKeyword
    }

    fn run_hyprland_bind(backend: super::HyprBindBackend, button: &str, exe: &str) -> bool {
        let output = match backend {
            super::HyprBindBackend::ClassicKeyword => {
                let spec = super::hyprland_classic_bind_spec(button, exe);
                Command::new("hyprctl")
                    .args(["keyword", "bindn", &spec])
                    .output()
            }
            super::HyprBindBackend::LuaEval => {
                let script = super::hyprland_lua_bind_script(button, exe);
                Command::new("hyprctl").args(["eval", &script]).output()
            }
        };
        output.is_ok_and(|out| super::hyprctl_output_is_ok(out.status.success(), &out.stdout))
    }

    fn run_hyprland_unbind(backend: super::HyprBindBackend, button: &str) -> bool {
        let output = match backend {
            super::HyprBindBackend::ClassicKeyword => {
                let spec = super::hyprland_classic_unbind_spec(button);
                Command::new("hyprctl")
                    .args(["keyword", "unbind", &spec])
                    .output()
            }
            super::HyprBindBackend::LuaEval => {
                let script = super::hyprland_lua_unbind_script(button);
                Command::new("hyprctl").args(["eval", &script]).output()
            }
        };
        output.is_ok_and(|out| super::hyprctl_output_is_ok(out.status.success(), &out.stdout))
    }

    fn bind_hyprland_button(
        state: &mut HyprClickBindState,
        button: &str,
        exe: &str,
    ) -> Option<super::HyprBindBackend> {
        let primary = *state
            .preferred_backend
            .get_or_insert_with(detect_hyprland_bind_backend);
        if run_hyprland_bind(primary, button, exe) {
            return Some(primary);
        }
        let fallback = primary.other();
        if run_hyprland_bind(fallback, button, exe) {
            state.preferred_backend = Some(fallback);
            return Some(fallback);
        }
        None
    }

    fn unbind_hyprland_button(backend: super::HyprBindBackend, button: &str) {
        if !run_hyprland_unbind(backend, button) {
            let _ = run_hyprland_unbind(backend.other(), button);
        }
    }

    pub fn query_hyprland_cursor_normalized() -> Option<(f64, f64)> {
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        let cursor_out = Command::new("hyprctl").arg("cursorpos").output().ok()?;
        if !cursor_out.status.success() {
            return None;
        }
        let monitors_out = Command::new("hyprctl")
            .args(["monitors", "-j"])
            .output()
            .ok()?;
        if !monitors_out.status.success() {
            return None;
        }
        let cursor_str = std::str::from_utf8(&cursor_out.stdout).ok()?;
        let monitors_str = std::str::from_utf8(&monitors_out.stdout).ok()?;
        super::hyprland_cursor_to_normalized(cursor_str, monitors_str)
    }

    fn reconcile_hyprland_click_binds(exe_path: Option<&str>, force_reconcile: bool) {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            HYPR_CLICK_BINDS_ACTIVE.store(false, Ordering::SeqCst);
            return;
        }

        let mut state = hypr_click_bind_state()
            .lock()
            .expect("hypr_click_bind_state poisoned");

        if force_reconcile {
            state.left_backend = None;
            state.right_backend = None;
            state.preferred_backend = None;
            HYPR_CLICK_BINDS_ACTIVE.store(false, Ordering::SeqCst);
        }

        loop {
            let desired = HYPR_CLICK_BINDS_DESIRED.load(Ordering::SeqCst);
            if desired {
                let exe = exe_path
                    .map(str::to_string)
                    .or_else(|| {
                        std::env::current_exe()
                            .ok()
                            .map(|p| p.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| "overmark".to_string());

                if state.left_backend.is_none() || state.right_backend.is_none() {
                    if let Ok(out) = Command::new("hyprctl").args(["binds", "-j"]).output() {
                        if out.status.success() {
                            if let Ok(binds_json) = std::str::from_utf8(&out.stdout) {
                                if state.left_backend.is_none() {
                                    match super::hyprland_button_occupancy(binds_json, "mouse:272")
                                    {
                                        Ok(super::HyprBindOccupancy::Free) => {
                                            state.left_backend =
                                                bind_hyprland_button(&mut state, "mouse:272", &exe);
                                        }
                                        Ok(super::HyprBindOccupancy::OwnedByOvermark) => {
                                            let backend = *state
                                                .preferred_backend
                                                .get_or_insert_with(detect_hyprland_bind_backend);
                                            state.left_backend = Some(backend);
                                        }
                                        Ok(super::HyprBindOccupancy::OccupiedByOther) | Err(_) => {}
                                    }
                                }
                                if state.right_backend.is_none() {
                                    match super::hyprland_button_occupancy(binds_json, "mouse:273")
                                    {
                                        Ok(super::HyprBindOccupancy::Free) => {
                                            state.right_backend =
                                                bind_hyprland_button(&mut state, "mouse:273", &exe);
                                        }
                                        Ok(super::HyprBindOccupancy::OwnedByOvermark) => {
                                            let backend = *state
                                                .preferred_backend
                                                .get_or_insert_with(detect_hyprland_bind_backend);
                                            state.right_backend = Some(backend);
                                        }
                                        Ok(super::HyprBindOccupancy::OccupiedByOther) | Err(_) => {}
                                    }
                                }
                            }
                        }
                    }
                }
                HYPR_CLICK_BINDS_ACTIVE.store(
                    state.left_backend.is_some() || state.right_backend.is_some(),
                    Ordering::SeqCst,
                );
            } else {
                if let Some(backend) = state.left_backend.take() {
                    unbind_hyprland_button(backend, "mouse:272");
                }
                if let Some(backend) = state.right_backend.take() {
                    unbind_hyprland_button(backend, "mouse:273");
                }
                HYPR_CLICK_BINDS_ACTIVE.store(false, Ordering::SeqCst);
            }

            if HYPR_CLICK_BINDS_DESIRED.load(Ordering::SeqCst) == desired {
                break;
            }
        }
    }

    pub fn sync_click_to_dismiss_monitor_inner(
        app: &tauri::AppHandle,
        has_dismissable: bool,
        force_reconcile: bool,
    ) {
        use tauri::Manager as _;

        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            return;
        }
        let prev_desired = HYPR_CLICK_BINDS_DESIRED.swap(has_dismissable, Ordering::SeqCst);
        if !force_reconcile
            && prev_desired == has_dismissable
            && HYPR_CLICK_BINDS_ACTIVE.load(Ordering::SeqCst) == has_dismissable
        {
            return;
        }
        let exe = app
            .try_state::<crate::commands::ManagedState>()
            .map(|s| s.executable_path.clone());
        tauri::async_runtime::spawn_blocking(move || {
            reconcile_hyprland_click_binds(exe.as_deref(), force_reconcile);
        });
    }

    pub fn sync_click_to_dismiss_monitor(app: &tauri::AppHandle, has_dismissable: bool) {
        sync_click_to_dismiss_monitor_inner(app, has_dismissable, false);
    }

    pub fn cleanup_stale_hyprland_click_binds() {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
            return;
        }
        let Ok(out) = Command::new("hyprctl").args(["binds", "-j"]).output() else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let Ok(binds_json) = std::str::from_utf8(&out.stdout) else {
            return;
        };

        let left_owned = matches!(
            super::hyprland_button_occupancy(binds_json, "mouse:272"),
            Ok(super::HyprBindOccupancy::OwnedByOvermark)
        );
        let right_owned = matches!(
            super::hyprland_button_occupancy(binds_json, "mouse:273"),
            Ok(super::HyprBindOccupancy::OwnedByOvermark)
        );
        if !left_owned && !right_owned {
            return;
        }

        let mut state = hypr_click_bind_state()
            .lock()
            .expect("hypr_click_bind_state poisoned");
        let backend = *state
            .preferred_backend
            .get_or_insert_with(detect_hyprland_bind_backend);
        if left_owned {
            unbind_hyprland_button(backend, "mouse:272");
            state.left_backend = None;
        }
        if right_owned {
            unbind_hyprland_button(backend, "mouse:273");
            state.right_backend = None;
        }
        HYPR_CLICK_BINDS_ACTIVE.store(
            state.left_backend.is_some() || state.right_backend.is_some(),
            Ordering::SeqCst,
        );
    }

    pub fn cleanup_click_to_dismiss_monitor() {
        HYPR_CLICK_BINDS_DESIRED.store(false, Ordering::SeqCst);
        reconcile_hyprland_click_binds(None, false);
    }

    pub fn active_workspace_id() -> Option<String> {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            let monitors_json = Command::new("hyprctl")
                .args(["monitors", "-j"])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok());

            if let Some(ws) = super::parse_hyprland_active_workspace(None, monitors_json.as_deref())
            {
                return Some(ws);
            }

            let activeworkspace_json = Command::new("hyprctl")
                .args(["activeworkspace", "-j"])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok());

            return super::parse_hyprland_active_workspace(
                activeworkspace_json.as_deref(),
                monitors_json.as_deref(),
            );
        }

        if std::env::var_os("SWAYSOCK").is_some() {
            let output = Command::new("swaymsg")
                .args(["-t", "get_workspaces"])
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let json = std::str::from_utf8(&output.stdout).ok()?;
            return super::parse_sway_active_workspace(json);
        }

        None
    }

    pub fn start_workspace_watcher(app: tauri::AppHandle) {
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        use tokio::net::UnixStream;

        let has_sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
            .ok()
            .is_some_and(|s| !s.trim().is_empty());
        if !has_sig {
            return;
        }

        tauri::async_runtime::spawn(async move {
            let mut backoff = Duration::from_millis(250);
            let max_backoff = Duration::from_secs(5);

            loop {
                let xdg = std::env::var("XDG_RUNTIME_DIR").ok();
                let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok();
                let Some(path) = super::hyprland_socket2_path(xdg.as_deref(), sig.as_deref())
                else {
                    return;
                };

                if let Ok(stream) = UnixStream::connect(&path).await {
                    if let Ok(Some(ws)) = tokio::task::spawn_blocking(active_workspace_id).await {
                        crate::commands::on_workspace_changed(&app, Some(ws));
                    }

                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) => break,
                            Ok(_) => {
                                backoff = Duration::from_millis(250);
                                if super::is_config_reloaded_event(&line) {
                                    crate::commands::on_hyprland_config_reloaded(&app);
                                } else if super::is_workspace_change_event(&line) {
                                    if let Ok(Some(ws)) =
                                        tokio::task::spawn_blocking(active_workspace_id).await
                                    {
                                        crate::commands::on_workspace_changed(&app, Some(ws));
                                    }
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }

                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(max_backoff);
            }
        });
    }

    #[derive(Debug, Clone)]
    pub struct FocusedMonitor {
        pub name: String,
        pub x: i32,
        pub y: i32,
        pub logical_w: i32,
        pub logical_h: i32,
    }

    #[derive(Debug, Clone, Default)]
    pub struct OverlayInputState {
        pub interactive: bool,
        pub dragging: bool,
        pub regions: Vec<HitRect>,
    }

    pub fn overlay_input_state() -> &'static Mutex<OverlayInputState> {
        static STATE: OnceLock<Mutex<OverlayInputState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(OverlayInputState::default()))
    }

    pub type WindowMonitorKey = (String, i32, i32);

    pub fn window_monitors() -> &'static Mutex<HashMap<String, WindowMonitorKey>> {
        static STATE: OnceLock<Mutex<HashMap<String, WindowMonitorKey>>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn record_window_monitor(label: &str, monitor: Option<FocusedMonitor>) {
        if let Some(m) = monitor {
            window_monitors()
                .lock()
                .expect("window_monitors poisoned")
                .insert(label.to_string(), (m.name, m.logical_w, m.logical_h));
        }
    }

    /// Detects whether any mapped window matching `excluded` is visible on any active or special
    /// workspace (or pinned across workspaces) under Hyprland or Sway.
    ///
    /// Fail-closed: if `excluded` is non-empty and the compositor query fails or returns invalid
    /// JSON, returns `Err(...)` so screenshots are blocked rather than leaking sensitive windows.
    pub fn detect_visible_excluded_app(excluded: &[String]) -> Result<Option<String>, String> {
        if excluded.iter().all(|s| s.trim().is_empty()) {
            return Ok(None);
        }

        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            let monitors_out = Command::new("hyprctl")
                .args(["monitors", "-j"])
                .output()
                .map_err(|e| {
                    format!("Capture blocked: window check failed (hyprctl monitors: {e})")
                })?;
            if !monitors_out.status.success() {
                return Err(format!(
                    "Capture blocked: window check failed (hyprctl monitors exit {})",
                    monitors_out.status
                ));
            }
            let clients_out = Command::new("hyprctl")
                .args(["clients", "-j"])
                .output()
                .map_err(|e| {
                    format!("Capture blocked: window check failed (hyprctl clients: {e})")
                })?;
            if !clients_out.status.success() {
                return Err(format!(
                    "Capture blocked: window check failed (hyprctl clients exit {})",
                    clients_out.status
                ));
            }

            let monitors_str = std::str::from_utf8(&monitors_out.stdout).map_err(|e| {
                format!(
                    "Capture blocked: window check failed (invalid UTF-8 in hyprctl monitors: {e})"
                )
            })?;
            let clients_str = std::str::from_utf8(&clients_out.stdout).map_err(|e| {
                format!(
                    "Capture blocked: window check failed (invalid UTF-8 in hyprctl clients: {e})"
                )
            })?;

            return super::detect_hyprland_excluded_from_json(monitors_str, clients_str, excluded);
        }

        if std::env::var_os("SWAYSOCK").is_some() {
            let output = Command::new("swaymsg")
                .args(["-t", "get_tree"])
                .output()
                .map_err(|e| {
                    format!("Capture blocked: window check failed (swaymsg get_tree: {e})")
                })?;
            if !output.status.success() {
                return Err(format!(
                    "Capture blocked: window check failed (swaymsg exit {})",
                    output.status
                ));
            }
            let tree: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
                format!("Capture blocked: window check failed (invalid swaymsg JSON: {e})")
            })?;
            return Ok(find_excluded_in_sway_tree(&tree, excluded));
        }

        Ok(None)
    }

    pub fn excluded_apps_supported() -> bool {
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
            || std::env::var_os("SWAYSOCK").is_some()
    }

    pub fn global_click_dismiss_supported() -> bool {
        std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
            .ok()
            .is_some_and(|s| !s.trim().is_empty())
    }

    fn find_excluded_in_sway_tree(node: &serde_json::Value, excluded: &[String]) -> Option<String> {
        let visible = node
            .get("visible")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if visible && matches!(node_type, "con" | "floating_con") {
            let mut candidates: Vec<&str> = Vec::with_capacity(4);
            if let Some(app_id) = node.get("app_id").and_then(|v| v.as_str()) {
                candidates.push(app_id);
            }
            if let Some(name) = node.get("name").and_then(|v| v.as_str()) {
                candidates.push(name);
            }
            if let Some(props) = node.get("window_properties") {
                if let Some(cls) = props.get("class").and_then(|v| v.as_str()) {
                    candidates.push(cls);
                }
                if let Some(inst) = props.get("instance").and_then(|v| v.as_str()) {
                    candidates.push(inst);
                }
            }
            if let Some(matched) = match_excluded_app(excluded, &candidates) {
                return Some(matched);
            }
        }

        for key in ["nodes", "floating_nodes"] {
            if let Some(children) = node.get(key).and_then(|v| v.as_array()) {
                for child in children {
                    if let Some(found) = find_excluded_in_sway_tree(child, excluded) {
                        return Some(found);
                    }
                }
            }
        }

        None
    }

    pub fn is_wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    }

    pub fn layer_shell_active() -> bool {
        LAYER_SHELL_ACTIVE.load(Ordering::Relaxed)
    }

    /// Queries Hyprland or Sway for the currently focused monitor (name + logical geometry).
    pub fn focused_wayland_monitor() -> Option<FocusedMonitor> {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            if let Ok(output) = Command::new("hyprctl").args(["monitors", "-j"]).output() {
                if output.status.success() {
                    if let Ok(monitors) =
                        serde_json::from_slice::<serde_json::Value>(&output.stdout)
                    {
                        if let Some(arr) = monitors.as_array() {
                            let target = arr
                                .iter()
                                .find(|m| m.get("focused").and_then(|v| v.as_bool()) == Some(true))
                                .or_else(|| arr.first());
                            if let Some(m) = target {
                                let name = m.get("name")?.as_str()?.to_string();
                                let x = m.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                                let y = m.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                                let phys_w =
                                    m.get("width").and_then(|v| v.as_f64()).unwrap_or(1920.0);
                                let phys_h =
                                    m.get("height").and_then(|v| v.as_f64()).unwrap_or(1080.0);
                                let scale = m
                                    .get("scale")
                                    .and_then(|v| v.as_f64())
                                    .filter(|s| *s > 0.0)
                                    .unwrap_or(1.0);
                                let transform =
                                    m.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
                                let (logical_w, logical_h) = if transform % 2 == 1 {
                                    (
                                        (phys_h / scale).round() as i32,
                                        (phys_w / scale).round() as i32,
                                    )
                                } else {
                                    (
                                        (phys_w / scale).round() as i32,
                                        (phys_h / scale).round() as i32,
                                    )
                                };
                                return Some(FocusedMonitor {
                                    name,
                                    x,
                                    y,
                                    logical_w,
                                    logical_h,
                                });
                            }
                        }
                    }
                }
            }
        }

        if std::env::var_os("SWAYSOCK").is_some() {
            if let Ok(output) = Command::new("swaymsg").args(["-t", "get_outputs"]).output() {
                if output.status.success() {
                    if let Ok(outputs) = serde_json::from_slice::<serde_json::Value>(&output.stdout)
                    {
                        if let Some(arr) = outputs.as_array() {
                            let target = arr
                                .iter()
                                .find(|m| m.get("focused").and_then(|v| v.as_bool()) == Some(true))
                                .or_else(|| {
                                    arr.iter().find(|m| {
                                        m.get("active").and_then(|v| v.as_bool()) == Some(true)
                                    })
                                });
                            if let Some(m) = target {
                                let name = m.get("name")?.as_str()?.to_string();
                                let rect = m.get("rect")?;
                                return Some(FocusedMonitor {
                                    name,
                                    x: rect.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                    y: rect.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                                    logical_w: rect
                                        .get("width")
                                        .and_then(|v| v.as_i64())
                                        .unwrap_or(1920)
                                        as i32,
                                    logical_h: rect
                                        .get("height")
                                        .and_then(|v| v.as_i64())
                                        .unwrap_or(1080)
                                        as i32,
                                });
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Resolves the best matching `gdk::Monitor` for the focused Wayland output, along with its
    /// logical `(width, height)`. Must be called on the GTK main thread.
    pub fn resolve_gdk_monitor() -> (Option<gdk::Monitor>, i32, i32) {
        let focused = focused_wayland_monitor();
        let Some(display) = gdk::Display::default() else {
            let (w, h) = focused
                .as_ref()
                .map(|m| (m.logical_w, m.logical_h))
                .unwrap_or((1920, 1080));
            return (None, w, h);
        };

        let count = display.n_monitors();
        if count <= 0 {
            let (w, h) = focused
                .as_ref()
                .map(|m| (m.logical_w, m.logical_h))
                .unwrap_or((1920, 1080));
            return (None, w, h);
        }

        if let Some(ref fm) = focused {
            for idx in 0..count {
                if let Some(mon) = display.monitor(idx) {
                    let geom = mon.geometry();
                    if geom.x() == fm.x
                        && geom.y() == fm.y
                        && (geom.width() - fm.logical_w).abs() <= 4
                        && (geom.height() - fm.logical_h).abs() <= 4
                    {
                        return (Some(mon), geom.width(), geom.height());
                    }
                }
            }
            for idx in 0..count {
                if let Some(mon) = display.monitor(idx) {
                    if mon.model().map(|s| s.as_str() == fm.name).unwrap_or(false) {
                        let geom = mon.geometry();
                        return (Some(mon), geom.width(), geom.height());
                    }
                }
            }
        }

        let fallback = display.primary_monitor().or_else(|| display.monitor(0));
        let (w, h) = fallback
            .as_ref()
            .map(|m| {
                let g = m.geometry();
                (g.width(), g.height())
            })
            .or_else(|| focused.map(|m| (m.logical_w, m.logical_h)))
            .unwrap_or((1920, 1080));
        (fallback, w, h)
    }

    /// Applies exact Cairo input-shape regions to both the GTK window and its GDK/Wayland surface.
    /// Must be called on the GTK main thread.
    pub fn apply_overlay_input_region(gtk_win: &gtk::ApplicationWindow) {
        let snapshot = overlay_input_state()
            .lock()
            .expect("overlay_input_state poisoned")
            .clone();

        if snapshot.interactive || snapshot.dragging {
            gtk_win.input_shape_combine_region(None);
            if let Some(gdk_win) = gtk_win.window() {
                let alloc = gtk_win.allocation();
                let full = cairo::Region::create_rectangle(&cairo::RectangleInt::new(
                    0,
                    0,
                    alloc.width().max(1),
                    alloc.height().max(1),
                ));
                gdk_win.input_shape_combine_region(&full, 0, 0);
            }
            if super::layer_shell::is_layer_window(gtk_win) {
                super::layer_shell::set_keyboard_mode(
                    gtk_win,
                    if snapshot.interactive {
                        super::layer_shell::KeyboardMode::OnDemand
                    } else {
                        super::layer_shell::KeyboardMode::None
                    },
                );
            }
            return;
        }

        let region = cairo::Region::create();
        for rect in &snapshot.regions {
            let x = (rect.x - 6.0).floor().max(0.0) as i32;
            let y = (rect.y - 6.0).floor().max(0.0) as i32;
            let w = (rect.w + 12.0).ceil().max(1.0) as i32;
            let h = (rect.h + 12.0).ceil().max(1.0) as i32;
            let _ = region.union_rectangle(&cairo::RectangleInt::new(x, y, w, h));
        }

        gtk_win.input_shape_combine_region(Some(&region));
        if let Some(gdk_win) = gtk_win.window() {
            gdk_win.input_shape_combine_region(&region, 0, 0);
        }
        if super::layer_shell::is_layer_window(gtk_win) {
            super::layer_shell::set_keyboard_mode(gtk_win, super::layer_shell::KeyboardMode::None);
        }
    }
}

#[cfg(target_os = "linux")]
pub fn focused_monitor_name() -> Option<String> {
    linux_state::focused_wayland_monitor().map(|m| m.name)
}

#[cfg(target_os = "linux")]
pub fn query_hyprland_cursor_normalized() -> Option<(f64, f64)> {
    linux_state::query_hyprland_cursor_normalized()
}

/// Returns a stable identifier for the currently active desktop workspace (e.g. `"hypr:4"`,
/// `"hypr:special:-99"`, `"sway:4"`), or `None` on platforms without workspace tracking.
pub fn active_workspace_id() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        linux_state::active_workspace_id()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Spawns a real-time event-driven desktop workspace watcher (Hyprland `.socket2.sock` on Linux).
/// Exits cleanly without doing work when the compositor does not expose a workspace event stream.
pub fn start_workspace_watcher(app: tauri::AppHandle) {
    #[cfg(target_os = "linux")]
    {
        linux_state::start_workspace_watcher(app);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
    }
}

/// Returns `true` iff a Hyprland `.socket2.sock` IPC event line indicates a workspace or
/// focused-monitor transition that may change which annotations should be visible.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn is_workspace_change_event(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("workspace>>")
        || trimmed.starts_with("workspacev2>>")
        || trimmed.starts_with("focusedmon>>")
        || trimmed.starts_with("focusedmonv2>>")
        || trimmed.starts_with("activespecial>>")
        || trimmed.starts_with("activespecialv2>>")
}

/// Returns `true` iff a Hyprland `.socket2.sock` IPC event line indicates `hyprctl reload`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn is_config_reloaded_event(line: &str) -> bool {
    line.trim().starts_with("configreloaded>>")
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_socket2_path(
    xdg_runtime_dir: Option<&str>,
    instance_signature: Option<&str>,
) -> Option<std::path::PathBuf> {
    let sig = instance_signature
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let base = xdg_runtime_dir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/tmp");
    Some(
        std::path::PathBuf::from(base)
            .join("hypr")
            .join(sig)
            .join(".socket2.sock"),
    )
}

#[cfg(any(target_os = "linux", test))]
fn format_hyprland_workspace_key(ws: &serde_json::Value, is_special: bool) -> Option<String> {
    if let Some(ws_id) = ws.get("id").and_then(|v| v.as_i64()).filter(|&id| id != 0) {
        return Some(if is_special {
            format!("hypr:special:{ws_id}")
        } else {
            format!("hypr:{ws_id}")
        });
    }
    if let Some(name) = ws
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if is_special {
            let clean = name.strip_prefix("special:").unwrap_or(name).trim();
            if !clean.is_empty() {
                return Some(format!("hypr:special:{clean}"));
            }
        } else {
            return Some(format!("hypr:{name}"));
        }
    }
    if let Some(addr) = ws
        .get("address")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if is_special {
            let clean = addr.strip_prefix("special:").unwrap_or(addr).trim();
            if !clean.is_empty() {
                return Some(format!("hypr:special:{clean}"));
            }
        } else {
            return Some(format!("hypr:{addr}"));
        }
    }
    None
}

/// Parses Hyprland `monitors -j` (preferred, focused monitor) and optional `activeworkspace -j`
/// fallback JSON into a stable workspace key.
///
/// Prioritizes the focused monitor's `specialWorkspace` (if open) and `activeWorkspace` from
/// `monitors -j` so multi-monitor workspace keys never mismatch the focused monitor, and supports
/// Hyprland 0.57+ workspaces that omit numeric `id`.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_hyprland_active_workspace(
    activeworkspace_json: Option<&str>,
    monitors_json: Option<&str>,
) -> Option<String> {
    if let Some(monitors_raw) = monitors_json {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(monitors_raw) {
            if let Some(arr) = val.as_array() {
                let focused = arr
                    .iter()
                    .find(|m| m.get("focused").and_then(|v| v.as_bool()) == Some(true))
                    .or_else(|| arr.first());
                if let Some(mon) = focused {
                    if let Some(special) = mon.get("specialWorkspace") {
                        if let Some(key) = format_hyprland_workspace_key(special, true) {
                            return Some(key);
                        }
                    }

                    if let Some(active) = mon.get("activeWorkspace") {
                        if let Some(key) = format_hyprland_workspace_key(active, false) {
                            return Some(key);
                        }
                    }
                }
            }
        }
    }

    if let Some(aw_raw) = activeworkspace_json {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(aw_raw) {
            if let Some(key) = format_hyprland_workspace_key(&val, false) {
                return Some(key);
            }
        }
    }

    None
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_sway_active_workspace(workspaces_json: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(workspaces_json).ok()?;
    let arr = val.as_array()?;
    let focused = arr
        .iter()
        .find(|ws| ws.get("focused").and_then(|v| v.as_bool()) == Some(true))?;
    let name = focused.get("name")?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    Some(format!("sway:{name}"))
}

/// Maps a point `(px, py)` inside rectangle `(rx, ry, rw, rh)` to normalized `0..1000` coordinates.
/// Returns `None` if the point lies outside the rectangle or dimensions are non-positive.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) fn rect_point_to_normalized(
    px: f64,
    py: f64,
    rx: f64,
    ry: f64,
    rw: f64,
    rh: f64,
) -> Option<(f64, f64)> {
    if !px.is_finite()
        || !py.is_finite()
        || !rx.is_finite()
        || !ry.is_finite()
        || !rw.is_finite()
        || !rh.is_finite()
        || rw <= 0.0
        || rh <= 0.0
    {
        return None;
    }
    if px < rx || px > rx + rw || py < ry || py > ry + rh {
        return None;
    }
    Some((((px - rx) / rw) * 1000.0, ((py - ry) / rh) * 1000.0))
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HyprBindBackend {
    ClassicKeyword,
    LuaEval,
}

#[cfg(target_os = "linux")]
impl HyprBindBackend {
    pub(crate) fn other(self) -> Self {
        match self {
            Self::ClassicKeyword => Self::LuaEval,
            Self::LuaEval => Self::ClassicKeyword,
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn shell_single_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn lua_double_quote(s: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                let _ = write!(out, "\\{:03}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Validates a `hyprctl` mutation command (`keyword` or `eval`): requires both a zero exit
/// status and trimmed stdout equal to `"ok"` so silent failures like `"unknown request"` (exit 0
/// on Hyprland Lua configs) or `"error: ..."` are never treated as success.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprctl_output_is_ok(status_success: bool, stdout: &[u8]) -> bool {
    if !status_success {
        return false;
    }
    let Ok(text) = std::str::from_utf8(stdout) else {
        return false;
    };
    text.trim().eq_ignore_ascii_case("ok")
}

/// Parses `hyprctl status` output to detect whether Hyprland uses the Lua config provider
/// (`configProvider: lua`, e.g. Hyprland 0.57+ / Omarchy).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_status_uses_lua(status_output: &str) -> bool {
    status_output.lines().any(|line| {
        let Some((key, value)) = line.split_once(':') else {
            return false;
        };
        key.trim().eq_ignore_ascii_case("configProvider")
            && value.trim().eq_ignore_ascii_case("lua")
    })
}

#[cfg(any(target_os = "linux", test))]
const OVERMARK_CLICK_BIND_DESC: &str = "overmark-click-dismiss";

#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_classic_bind_spec(button: &str, exe: &str) -> String {
    let quoted_exe = shell_single_quote(exe);
    format!(", {button}, exec, {quoted_exe} --click")
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_classic_unbind_spec(button: &str) -> String {
    format!(", {button}")
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_lua_bind_script(button: &str, exe: &str) -> String {
    let cmd = format!("{} --click", shell_single_quote(exe));
    format!(
        "hl.bind({}, hl.dsp.exec_raw({}), {{ non_consuming = true, description = {} }})",
        lua_double_quote(button),
        lua_double_quote(&cmd),
        lua_double_quote(OVERMARK_CLICK_BIND_DESC),
    )
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_lua_unbind_script(button: &str) -> String {
    format!("hl.unbind({})", lua_double_quote(button))
}

/// Converts Hyprland `hyprctl cursorpos` (`"X, Y"`) and `hyprctl monitors -j` JSON into
/// normalized `0..1000` coordinates relative to the monitor containing the cursor (falling back
/// to the focused monitor). Accounts for monitor offsets, fractional/HiDPI `scale`, and rotated
/// `transform` (`transform % 2 == 1` swaps logical width/height).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_cursor_to_normalized(
    cursorpos_raw: &str,
    monitors_json: &str,
) -> Option<(f64, f64)> {
    let mut parts = cursorpos_raw.trim().split(',');
    let cursor_x: f64 = parts.next()?.trim().parse().ok()?;
    let cursor_y: f64 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() || !cursor_x.is_finite() || !cursor_y.is_finite() {
        return None;
    }

    let monitors_val: serde_json::Value = serde_json::from_str(monitors_json).ok()?;
    let monitors = monitors_val.as_array()?;

    #[derive(Clone, Copy)]
    struct MonGeom {
        x: f64,
        y: f64,
        logical_w: f64,
        logical_h: f64,
        focused: bool,
    }

    let parsed: Vec<MonGeom> = monitors
        .iter()
        .filter_map(|m| {
            let x = m.get("x")?.as_f64()?;
            let y = m.get("y")?.as_f64()?;
            let phys_w = m.get("width")?.as_f64()?;
            let phys_h = m.get("height")?.as_f64()?;
            let scale = m
                .get("scale")
                .and_then(|v| v.as_f64())
                .filter(|s| s.is_finite() && *s > 0.0)
                .unwrap_or(1.0);
            let transform = m.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
            let (logical_w, logical_h) = if transform.rem_euclid(2) == 1 {
                (phys_h / scale, phys_w / scale)
            } else {
                (phys_w / scale, phys_h / scale)
            };
            if !logical_w.is_finite()
                || !logical_h.is_finite()
                || logical_w <= 0.0
                || logical_h <= 0.0
            {
                return None;
            }
            let focused = m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
            Some(MonGeom {
                x,
                y,
                logical_w,
                logical_h,
                focused,
            })
        })
        .collect();

    if parsed.is_empty() {
        return None;
    }

    let target = parsed
        .iter()
        .find(|m| {
            cursor_x >= m.x
                && cursor_x < m.x + m.logical_w
                && cursor_y >= m.y
                && cursor_y < m.y + m.logical_h
        })
        .or_else(|| {
            parsed.iter().find(|m| {
                cursor_x >= m.x
                    && cursor_x <= m.x + m.logical_w
                    && cursor_y >= m.y
                    && cursor_y <= m.y + m.logical_h
            })
        })
        .or_else(|| parsed.iter().find(|m| m.focused))
        .or_else(|| parsed.first())?;

    let norm_x = ((cursor_x - target.x) / target.logical_w) * 1000.0;
    let norm_y = ((cursor_y - target.y) / target.logical_h) * 1000.0;
    Some((norm_x, norm_y))
}

#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HyprBindOccupancy {
    Free,
    OwnedByOvermark,
    OccupiedByOther,
}

#[cfg(any(target_os = "linux", test))]
fn is_overmark_click_bind(bind: &serde_json::Value) -> bool {
    let desc = bind
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if desc == OVERMARK_CLICK_BIND_DESC {
        return true;
    }
    let arg = bind.get("arg").and_then(|v| v.as_str()).unwrap_or("");
    let arg_lower = arg.to_ascii_lowercase();
    arg_lower.contains("--click") && arg_lower.contains("overmark")
}

/// Classifies `hyprctl binds -j` JSON for unmodified (`modmask == 0`, default submap) binds on
/// `button` (e.g. `"mouse:272"` or `"mouse:273"`). Modified binds like Super+Click (`modmask == 64`)
/// are ignored so Overmark never conflicts with user shortcuts.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn hyprland_button_occupancy(
    binds_json: &str,
    button: &str,
) -> Result<HyprBindOccupancy, String> {
    let val: serde_json::Value =
        serde_json::from_str(binds_json).map_err(|e| format!("invalid hyprctl binds JSON: {e}"))?;
    let binds = val
        .as_array()
        .ok_or_else(|| "hyprctl binds JSON is not an array".to_string())?;

    let mut found_overmark = false;
    for b in binds {
        let modmask = b.get("modmask").and_then(|v| v.as_i64()).unwrap_or(-1);
        let submap = b.get("submap").and_then(|v| v.as_str()).unwrap_or("");
        let key = b.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if modmask == 0 && submap.is_empty() && key.eq_ignore_ascii_case(button) {
            if is_overmark_click_bind(b) {
                found_overmark = true;
            } else {
                return Ok(HyprBindOccupancy::OccupiedByOther);
            }
        }
    }

    if found_overmark {
        Ok(HyprBindOccupancy::OwnedByOvermark)
    } else {
        Ok(HyprBindOccupancy::Free)
    }
}

#[cfg(target_os = "macos")]
mod macos_click_monitor {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use tauri::{AppHandle, Manager};

    use super::rect_point_to_normalized;

    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION: i32 = 0;
    const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
    const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;

    static DESIRED: AtomicBool = AtomicBool::new(false);
    static RUNNING: AtomicBool = AtomicBool::new(false);

    fn poll_buttons() -> (bool, bool) {
        // SAFETY: CoreGraphics C APIs taking primitive integer constants.
        unsafe {
            let left = CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION,
                K_CG_MOUSE_BUTTON_LEFT,
            );
            let right = CGEventSourceButtonState(
                K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION,
                K_CG_MOUSE_BUTTON_RIGHT,
            );
            (left, right)
        }
    }

    fn current_cursor_point() -> Option<CGPoint> {
        // SAFETY: Passing NULL source creates an event at the current global cursor position;
        // released immediately via CFRelease when non-null.
        unsafe {
            let event = CGEventCreate(std::ptr::null());
            if event.is_null() {
                return None;
            }
            let pt = CGEventGetLocation(event);
            CFRelease(event);
            Some(pt)
        }
    }

    fn cursor_normalized_for_overlay(app: &AppHandle) -> Option<(f64, f64)> {
        let pt = current_cursor_point()?;
        let overlay = app.get_webview_window("overlay")?;
        let win_pos = overlay.outer_position().ok()?;
        let win_size = overlay.outer_size().ok()?;
        let scale = overlay.scale_factor().ok()?;
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let rx = f64::from(win_pos.x) / scale;
        let ry = f64::from(win_pos.y) / scale;
        let rw = f64::from(win_size.width) / scale;
        let rh = f64::from(win_size.height) / scale;
        rect_point_to_normalized(pt.x, pt.y, rx, ry, rw, rh)
    }

    pub fn sync(app: &AppHandle, has_dismissable: bool) {
        DESIRED.store(has_dismissable, Ordering::SeqCst);
        if !has_dismissable {
            return;
        }
        if RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let (mut prev_left, mut prev_right) = poll_buttons();
            let mut interval = tokio::time::interval(Duration::from_millis(25));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                interval.tick().await;
                if !DESIRED.load(Ordering::SeqCst) {
                    RUNNING.store(false, Ordering::SeqCst);
                    if DESIRED.load(Ordering::SeqCst)
                        && RUNNING
                            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                            .is_ok()
                    {
                        continue;
                    }
                    break;
                }

                let (left, right) = poll_buttons();
                let rising_edge = (left && !prev_left) || (right && !prev_right);
                prev_left = left;
                prev_right = right;

                if rising_edge {
                    if let Some((norm_x, norm_y)) = cursor_normalized_for_overlay(&app_handle) {
                        let _ = crate::commands::dismiss_on_click_at(&app_handle, norm_x, norm_y);
                    }
                }
            }
        });
    }

    pub fn cleanup() {
        DESIRED.store(false, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
mod windows_click_monitor {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use tauri::{AppHandle, Manager};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    use super::rect_point_to_normalized;

    static DESIRED: AtomicBool = AtomicBool::new(false);
    static RUNNING: AtomicBool = AtomicBool::new(false);

    fn poll_buttons() -> (bool, bool) {
        // SAFETY: Win32 GetAsyncKeyState takes virtual key codes with no pointer preconditions.
        unsafe {
            let left = (GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16) & 0x8000 != 0;
            let right = (GetAsyncKeyState(i32::from(VK_RBUTTON)) as u16) & 0x8000 != 0;
            (left, right)
        }
    }

    fn cursor_normalized_for_overlay(app: &AppHandle) -> Option<(f64, f64)> {
        let mut pt = POINT { x: 0, y: 0 };
        // SAFETY: Valid mutable pointer to stack-allocated POINT.
        let ok = unsafe { GetCursorPos(&mut pt) };
        if ok == 0 {
            return None;
        }
        let overlay = app.get_webview_window("overlay")?;
        let win_pos = overlay.outer_position().ok()?;
        let win_size = overlay.outer_size().ok()?;
        rect_point_to_normalized(
            f64::from(pt.x),
            f64::from(pt.y),
            f64::from(win_pos.x),
            f64::from(win_pos.y),
            f64::from(win_size.width),
            f64::from(win_size.height),
        )
    }

    pub fn sync(app: &AppHandle, has_dismissable: bool) {
        DESIRED.store(has_dismissable, Ordering::SeqCst);
        if !has_dismissable {
            return;
        }
        if RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let (mut prev_left, mut prev_right) = poll_buttons();
            let mut interval = tokio::time::interval(Duration::from_millis(25));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                interval.tick().await;
                if !DESIRED.load(Ordering::SeqCst) {
                    RUNNING.store(false, Ordering::SeqCst);
                    if DESIRED.load(Ordering::SeqCst)
                        && RUNNING
                            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                            .is_ok()
                    {
                        continue;
                    }
                    break;
                }

                let (left, right) = poll_buttons();
                let rising_edge = (left && !prev_left) || (right && !prev_right);
                prev_left = left;
                prev_right = right;

                if rising_edge {
                    if let Some((norm_x, norm_y)) = cursor_normalized_for_overlay(&app_handle) {
                        let _ = crate::commands::dismiss_on_click_at(&app_handle, norm_x, norm_y);
                    }
                }
            }
        });
    }

    pub fn cleanup() {
        DESIRED.store(false, Ordering::SeqCst);
    }
}

/// Synchronizes the platform pass-through global click monitor so it is active ONLY while at
/// least one `dismiss_on_click: true` annotation is currently visible on the overlay.
pub fn sync_click_to_dismiss_monitor(app: &tauri::AppHandle, has_dismissable: bool) {
    #[cfg(target_os = "linux")]
    linux_state::sync_click_to_dismiss_monitor(app, has_dismissable);

    #[cfg(target_os = "macos")]
    macos_click_monitor::sync(app, has_dismissable);

    #[cfg(target_os = "windows")]
    windows_click_monitor::sync(app, has_dismissable);
}

/// Forces re-reconciliation of the platform click monitor (e.g. after `hyprctl reload` clears
/// dynamic runtime mouse binds on Hyprland).
pub fn resync_click_to_dismiss_monitor(app: &tauri::AppHandle, has_dismissable: bool) {
    #[cfg(target_os = "linux")]
    linux_state::sync_click_to_dismiss_monitor_inner(app, has_dismissable, true);

    #[cfg(not(target_os = "linux"))]
    sync_click_to_dismiss_monitor(app, has_dismissable);
}

/// Cleans up any stale Overmark-owned Hyprland `modmask == 0` mouse binds left behind by a prior
/// SIGKILL or crash before registering new binds on startup.
pub fn cleanup_stale_hyprland_click_binds() {
    #[cfg(target_os = "linux")]
    linux_state::cleanup_stale_hyprland_click_binds();
}

/// Tears down any active pass-through global click monitor (e.g. unbinds dynamic Hyprland
/// `bindn` hooks) during application shutdown.
pub fn cleanup_click_to_dismiss_monitor() {
    #[cfg(target_os = "linux")]
    linux_state::cleanup_click_to_dismiss_monitor();

    #[cfg(target_os = "macos")]
    macos_click_monitor::cleanup();

    #[cfg(target_os = "windows")]
    windows_click_monitor::cleanup();
}

/// Pure case-insensitive substring matcher comparing window metadata (`class`, `initialClass`,
/// `title`, etc.) against the user's `excluded_apps` privacy list.
/// Returns the matched rule name (never the raw window title) so callers can display a safe status.
pub fn match_excluded_app(excluded: &[String], candidates: &[&str]) -> Option<String> {
    for pattern in excluded {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            continue;
        }
        let pat_lower = trimmed.to_lowercase();
        if candidates
            .iter()
            .any(|cand| !cand.trim().is_empty() && cand.to_lowercase().contains(&pat_lower))
        {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Parses Hyprland `monitors -j` and `clients -j` JSON payloads and returns any matching
/// excluded app visible on an active workspace, an open special workspace, a named workspace, or
/// pinned across workspaces.
///
/// Supports both legacy numeric workspace `id`s and Hyprland 0.57+ workspace objects that omit
/// `id` and identify workspaces by `name` and/or `address`. Fails closed (`Err`) on invalid JSON,
/// and fails closed (`Ok(Some(matched))`) if a mapped excluded client has no resolvable workspace
/// identifier at all.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn detect_hyprland_excluded_from_json(
    monitors_json: &str,
    clients_json: &str,
    excluded: &[String],
) -> Result<Option<String>, String> {
    if excluded.iter().all(|s| s.trim().is_empty()) {
        return Ok(None);
    }

    let monitors_val: serde_json::Value = serde_json::from_str(monitors_json).map_err(|e| {
        format!("Capture blocked: window check failed (invalid monitors JSON: {e})")
    })?;
    let monitors = monitors_val.as_array().ok_or_else(|| {
        "Capture blocked: window check failed (monitors JSON is not an array)".to_string()
    })?;

    let clients_val: serde_json::Value = serde_json::from_str(clients_json)
        .map_err(|e| format!("Capture blocked: window check failed (invalid clients JSON: {e})"))?;
    let clients = clients_val.as_array().ok_or_else(|| {
        "Capture blocked: window check failed (clients JSON is not an array)".to_string()
    })?;

    let mut visible_ws_ids = std::collections::HashSet::<i64>::new();
    let mut visible_ws_names = std::collections::HashSet::<String>::new();
    let mut visible_ws_addresses = std::collections::HashSet::<String>::new();

    let mut record_visible_ws = |ws: &serde_json::Value| {
        if let Some(id) = ws.get("id").and_then(|v| v.as_i64()).filter(|&id| id != 0) {
            visible_ws_ids.insert(id);
        }
        if let Some(name) = ws
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            visible_ws_names.insert(name.to_string());
        }
        if let Some(address) = ws
            .get("address")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            visible_ws_addresses.insert(address.to_string());
        }
    };

    for monitor in monitors {
        if let Some(active) = monitor.get("activeWorkspace") {
            record_visible_ws(active);
        }
        if let Some(special) = monitor.get("specialWorkspace") {
            record_visible_ws(special);
        }
    }

    for client in clients {
        if client.get("mapped").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let pinned = client
            .get("pinned")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let ws = client.get("workspace");
        let ws_id = ws
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64())
            .filter(|&id| id != 0);
        let ws_name = ws
            .and_then(|w| w.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ws_address = ws
            .and_then(|w| w.get("address"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let has_resolvable_ws = ws_id.is_some() || ws_name.is_some() || ws_address.is_some();
        let on_visible_ws = if !has_resolvable_ws {
            // Fail-closed: if a mapped client has no resolvable workspace identifier, treat it
            // as potentially visible so excluded apps are never leaked.
            true
        } else {
            ws_id.is_some_and(|id| visible_ws_ids.contains(&id))
                || ws_name.is_some_and(|name| visible_ws_names.contains(name))
                || ws_address.is_some_and(|addr| visible_ws_addresses.contains(addr))
        };

        if !pinned && !on_visible_ws {
            continue;
        }

        let mut candidates: Vec<&str> = Vec::with_capacity(4);
        for field in ["class", "initialClass", "title", "initialTitle"] {
            if let Some(s) = client.get(field).and_then(|v| v.as_str()) {
                candidates.push(s);
            }
        }
        if let Some(matched) = match_excluded_app(excluded, &candidates) {
            return Ok(Some(matched));
        }
    }

    Ok(None)
}

/// Checks whether a protected app from `excluded` is currently visible on any active/special
/// workspace or pinned window.
/// Returns `Ok(Some(rule))` if blocked, `Ok(None)` if safe, or `Err(msg)` on fail-closed query errors.
pub fn detect_visible_excluded_app(excluded: &[String]) -> Result<Option<String>, String> {
    if excluded.iter().all(|s| s.trim().is_empty()) {
        return Ok(None);
    }

    #[cfg(target_os = "linux")]
    {
        linux_state::detect_visible_excluded_app(excluded)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = excluded;
        Ok(None)
    }
}

/// Ensures a Linux Wayland `gtk-layer-shell` window is attached to the currently focused monitor.
/// Only calls `layer_shell::set_monitor` when the focused monitor has actually changed.
pub fn sync_window_to_focused_monitor(window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        if !linux_state::layer_shell_active() {
            return;
        }
        let Some(focused) = linux_state::focused_wayland_monitor() else {
            return;
        };
        let label = window.label().to_string();
        let target_key = (focused.name, focused.logical_w, focused.logical_h);
        {
            let mut map = linux_state::window_monitors()
                .lock()
                .expect("window_monitors poisoned");
            if map.get(&label) == Some(&target_key) {
                return;
            }
            map.insert(label.clone(), target_key);
        }

        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            use gdk::prelude::MonitorExt as _;
            use gtk::prelude::{GtkWindowExt as _, WidgetExt as _};

            let Ok(gtk_win) = win.gtk_window() else {
                return;
            };
            if !layer_shell::is_layer_window(&gtk_win) {
                return;
            }

            let (mon, mon_w, mon_h) = linux_state::resolve_gdk_monitor();
            let (target_w, target_h) = match mon.as_ref() {
                Some(gdk_mon) => {
                    let geom = gdk_mon.geometry();
                    (geom.width().max(1), geom.height().max(1))
                }
                None => (mon_w.max(1), mon_h.max(1)),
            };

            let was_visible = gtk_win.is_visible();
            if was_visible {
                gtk_win.hide();
            }
            layer_shell::set_monitor(&gtk_win, mon.as_ref());
            layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Top, true);
            layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Bottom, true);
            layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Left, true);
            layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Right, true);
            layer_shell::set_exclusive_zone(&gtk_win, -1);

            // Allow GTK3 to shrink cleanly when moving from a larger monitor to a smaller one.
            gtk_win.set_resizable(true);
            gtk_win.set_size_request(1, 1);
            gtk_win.set_default_size(target_w, target_h);
            gtk_win.resize(target_w, target_h);
            gtk_win.queue_resize();

            if was_visible {
                gtk_win.show();
                gtk_win.resize(target_w, target_h);
                gtk_win.queue_resize();
            }
            let _ = win.set_size(Size::Logical(LogicalSize::new(
                f64::from(target_w),
                f64::from(target_h),
            )));
            linux_state::apply_overlay_input_region(&gtk_win);
        });
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

#[cfg(target_os = "linux")]
pub fn is_wayland_session() -> bool {
    linux_state::is_wayland()
}

#[cfg(not(target_os = "linux"))]
pub fn is_wayland_session() -> bool {
    false
}

/// Returns `true` when active `excluded_apps` screenshot blocking is enforced on the current
/// OS/compositor (currently Hyprland and Sway on Linux). Matches `PlatformCapabilities::excluded_apps_supported`.
pub fn is_excluded_apps_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux_state::excluded_apps_supported()
    }

    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "macos")]
    {
        PlatformCapabilities {
            os: "macos",
            display_server: "quartz",
            click_through_supported: true,
            capture_self_exclusion_supported: true,
            excluded_apps_supported: is_excluded_apps_supported(),
            global_click_dismiss_supported: true,
            notes: None,
        }
    }

    #[cfg(target_os = "windows")]
    {
        PlatformCapabilities {
            os: "windows",
            display_server: "win32",
            click_through_supported: true,
            capture_self_exclusion_supported: true,
            excluded_apps_supported: is_excluded_apps_supported(),
            global_click_dismiss_supported: true,
            notes: None,
        }
    }

    #[cfg(target_os = "linux")]
    {
        let is_wayland = linux_state::is_wayland();
        let layer_active = linux_state::layer_shell_active();
        let excluded_apps_supported = is_excluded_apps_supported();
        let global_click_dismiss_supported = linux_state::global_click_dismiss_supported();
        if is_wayland && layer_active {
            PlatformCapabilities {
                os: "linux",
                display_server: "wayland (layer-shell)",
                click_through_supported: true,
                capture_self_exclusion_supported: true,
                excluded_apps_supported,
                global_click_dismiss_supported,
                notes: Some(
                    "Native wlr-layer-shell overlay active. Bind compositor hotkeys to `overmark --clear` or `overmark --toggle-interact`.",
                ),
            }
        } else if is_wayland {
            let note = if layer_shell::library_loaded() {
                "Wayland compositor does not advertise wlr-layer-shell; using GTK fallback overlay."
            } else {
                "Install `gtk-layer-shell` for native wlroots/Hyprland/Sway overlay surfaces."
            };
            PlatformCapabilities {
                os: "linux",
                display_server: "wayland",
                click_through_supported: true,
                capture_self_exclusion_supported: true,
                excluded_apps_supported,
                global_click_dismiss_supported,
                notes: Some(note),
            }
        } else {
            PlatformCapabilities {
                os: "linux",
                display_server: "x11",
                click_through_supported: true,
                capture_self_exclusion_supported: true,
                excluded_apps_supported,
                global_click_dismiss_supported,
                notes: None,
            }
        }
    }
}

/// Sizes the overlay to cover the full active monitor (including menu bar / top bar area
/// so 0..1000 coordinates match screenshots 1:1) and applies OS click-through + self-exclusion.
pub fn configure_overlay_window(window: &WebviewWindow, exclude_from_capture: bool) {
    #[cfg(target_os = "linux")]
    {
        let _ = exclude_from_capture;
        if let Ok(gtk_win) = window.gtk_window() {
            use gtk::prelude::{GtkWindowExt as _, WidgetExt as _, WidgetExtManual as _};

            gtk_win.set_app_paintable(true);
            gtk_win.set_decorated(false);
            gtk_win.set_skip_taskbar_hint(true);
            gtk_win.set_skip_pager_hint(true);

            let use_layer_shell = linux_state::is_wayland() && layer_shell::is_supported();
            if use_layer_shell {
                let initialized = if layer_shell::is_layer_window(&gtk_win) {
                    true
                } else if !gtk_win.is_realized() {
                    layer_shell::init_for_window(&gtk_win)
                } else {
                    false
                };

                if initialized {
                    use gdk::prelude::MonitorExt as _;

                    linux_state::LAYER_SHELL_ACTIVE
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    let (mon, mon_w, mon_h) = linux_state::resolve_gdk_monitor();
                    let (target_w, target_h) = match mon.as_ref() {
                        Some(gdk_mon) => {
                            let geom = gdk_mon.geometry();
                            (geom.width().max(1), geom.height().max(1))
                        }
                        None => (mon_w.max(1), mon_h.max(1)),
                    };
                    linux_state::record_window_monitor(
                        window.label(),
                        linux_state::focused_wayland_monitor(),
                    );
                    layer_shell::set_namespace(&gtk_win, "overmark-overlay");
                    layer_shell::set_layer(&gtk_win, layer_shell::Layer::Overlay);
                    layer_shell::set_monitor(&gtk_win, mon.as_ref());
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Top, true);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Bottom, true);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Left, true);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Right, true);
                    // Ignore top bar / dock exclusive zones so 0..1000 matches full-output captures 1:1.
                    layer_shell::set_exclusive_zone(&gtk_win, -1);
                    layer_shell::set_keyboard_mode(&gtk_win, layer_shell::KeyboardMode::None);

                    gtk_win.set_resizable(true);
                    gtk_win.set_size_request(1, 1);
                    gtk_win.set_default_size(target_w, target_h);
                    gtk_win.resize(target_w, target_h);
                    gtk_win.queue_resize();

                    gtk_win.connect_map_event(|win, _| {
                        linux_state::apply_overlay_input_region(win);
                        glib::Propagation::Proceed
                    });
                    linux_state::apply_overlay_input_region(&gtk_win);
                    return;
                }
            }

            // X11 / non-layer-shell Wayland fallback
            if let Ok(Some(monitor)) = window.primary_monitor() {
                let scale = monitor.scale_factor();
                let pos = monitor.position().to_logical::<f64>(scale);
                let size = monitor.size().to_logical::<f64>(scale);
                let _ = window.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
                let _ = window.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
            }
            gtk_win.connect_map_event(|win, _| {
                linux_state::apply_overlay_input_region(win);
                glib::Propagation::Proceed
            });
            linux_state::apply_overlay_input_region(&gtk_win);
        }
    }

    #[cfg(target_os = "macos")]
    {
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            // IMPORTANT: Run `level(25) -> set_size -> set_position -> show -> set_position ->
            // set_ignore_cursor_events(true)` in one deterministic main-thread sequence:
            // 1) Elevating window level before sizing/positioning prevents macOS AppKit from
            //    clamping the overlay below the menu bar (~24-38pt vertical drift).
            // 2) Calling `set_size` BEFORE `set_position` prevents AppKit/tao from computing
            //    `origin.y` against the initial 800pt height and expanding upward to y = -369pt.
            // 3) Re-applying `set_position` after `show()` guards against `orderFront` shifting
            //    the frame origin.
            apply_os_overlay_flags_main_thread(&win, exclude_from_capture, 25);

            let monitor_rect = win.primary_monitor().ok().flatten().map(|monitor| {
                let scale = monitor.scale_factor();
                let pos = monitor.position().to_logical::<f64>(scale);
                let size = monitor.size().to_logical::<f64>(scale);
                (pos, size)
            });

            if let Some((pos, size)) = monitor_rect {
                let _ = win.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
                let _ = win.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
            }

            let _ = win.show();

            if let Some((pos, _size)) = monitor_rect {
                let _ = win.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
            }

            let _ = win.set_ignore_cursor_events(true);
        });
    }

    #[cfg(target_os = "windows")]
    {
        apply_os_overlay_flags(window, exclude_from_capture, 25);

        if let Ok(Some(monitor)) = window.primary_monitor() {
            let scale = monitor.scale_factor();
            let pos = monitor.position().to_logical::<f64>(scale);
            let size = monitor.size().to_logical::<f64>(scale);
            let _ = window.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
            let _ = window.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
        }

        let _ = window.set_ignore_cursor_events(true);
    }
}

/// Synchronizes overlay click-through and per-widget interactive hit regions.
///
/// On Linux (Wayland & X11), GTK/Cairo applies the exact `HitRect` union directly to the
/// compositor's input region (`wl_surface.set_input_region` / XShape) with zero cursor polling.
pub fn sync_overlay_input_regions(
    window: &WebviewWindow,
    interactive: bool,
    dragging: bool,
    regions: &[HitRect],
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        {
            let mut state = linux_state::overlay_input_state()
                .lock()
                .expect("overlay_input_state poisoned");
            state.interactive = interactive;
            state.dragging = dragging;
            state.regions = regions.to_vec();
        }
        let win = window.clone();
        window
            .run_on_main_thread(move || {
                if let Ok(gtk_win) = win.gtk_window() {
                    linux_state::apply_overlay_input_region(&gtk_win);
                }
            })
            .map_err(|e| e.to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = regions;
        set_overlay_click_through(window, interactive || dragging)
    }
}

pub fn set_overlay_click_through(window: &WebviewWindow, interactive: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let regions = linux_state::overlay_input_state()
            .lock()
            .expect("overlay_input_state poisoned")
            .regions
            .clone();
        sync_overlay_input_regions(window, interactive, false, &regions)
    }

    #[cfg(not(target_os = "linux"))]
    {
        window
            .set_ignore_cursor_events(!interactive)
            .map_err(|e| e.to_string())
    }
}

/// Updates ONLY the OS screen-capture exclusion flag on an existing window without
/// resetting its position, size, or click-through state.
pub fn update_capture_exclusion(window: &WebviewWindow, exclude_from_capture: bool) {
    #[cfg(target_os = "macos")]
    {
        let win = window.clone();
        let _ = window.run_on_main_thread(move || {
            use objc2::msg_send;
            use objc2::runtime::AnyObject;

            if let Ok(ns_win_ptr) = win.ns_window() {
                if !ns_win_ptr.is_null() {
                    // SAFETY: Executed on the main thread; Tauri guarantees `ns_window()` returns a valid `NSWindow*`.
                    unsafe {
                        let ns_win = &*(ns_win_ptr as *const AnyObject);
                        // NSWindowSharingNone = 0, NSWindowSharingReadOnly = 1
                        let sharing_type: usize = if exclude_from_capture { 0 } else { 1 };
                        let _: () = msg_send![ns_win, setSharingType: sharing_type];
                    }
                }
            }
        });
    }

    #[cfg(target_os = "windows")]
    {
        apply_os_overlay_flags(window, exclude_from_capture, 0);
    }

    #[cfg(target_os = "linux")]
    {
        let _ = (window, exclude_from_capture);
    }
}

#[cfg(target_os = "macos")]
fn apply_os_overlay_flags_main_thread(
    window: &WebviewWindow,
    exclude_from_capture: bool,
    level: isize,
) {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};

    if let Ok(ns_win_ptr) = window.ns_window() {
        if !ns_win_ptr.is_null() {
            // SAFETY: Caller guarantees execution on the AppKit main thread.
            unsafe {
                let ns_win = &*(ns_win_ptr as *const AnyObject);
                // NSWindowSharingNone = 0, NSWindowSharingReadOnly = 1
                let sharing_type: usize = if exclude_from_capture { 0 } else { 1 };
                let _: () = msg_send![ns_win, setSharingType: sharing_type];
                // CanJoinAllSpaces (1<<0) | Stationary (1<<4) | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
                let behavior: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
                let _: () = msg_send![ns_win, setCollectionBehavior: behavior];
                let _: () = msg_send![ns_win, setLevel: level];
                let _: () = msg_send![ns_win, setHasShadow: Bool::NO];
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_os_overlay_flags(window: &WebviewWindow, exclude_from_capture: bool, _level: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    if let Ok(hwnd) = window.hwnd() {
        let affinity = if exclude_from_capture {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: Valid Win32 HWND owned by the Tauri webview window.
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd.0, affinity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_excluded_apps_case_insensitively_across_class_and_title() {
        let excluded = vec![
            "1Password".to_string(),
            "  Bitwarden ".to_string(),
            "".to_string(),
            "KeePassXC".to_string(),
        ];

        assert_eq!(
            match_excluded_app(&excluded, &["1password", "1Password", "Personal Vault"]),
            Some("1Password".to_string())
        );
        assert_eq!(
            match_excluded_app(
                &excluded,
                &["chromium", "Chromium", "Bitwarden Web Vault — Chromium"]
            ),
            Some("Bitwarden".to_string())
        );
        assert_eq!(
            match_excluded_app(
                &excluded,
                &["org.keepassxc.KeePassXC", "", "passwords.kdbx"]
            ),
            Some("KeePassXC".to_string())
        );
        assert_eq!(
            match_excluded_app(&excluded, &["firefox", "Mozilla Firefox", "Rust Docs"]),
            None
        );
        assert_eq!(match_excluded_app(&[], &["1Password"]), None);
    }

    #[test]
    fn detects_hyprland_excluded_on_active_special_and_pinned_workspaces() {
        let excluded = vec!["KeePassXC".to_string(), "1Password".to_string()];

        // 1) Normal active workspace match
        let monitors_normal = r#"[
            {"name":"DP-1","activeWorkspace":{"id":1},"specialWorkspace":{"id":0}}
        ]"#;
        let clients_normal = r#"[
            {"mapped":true,"pinned":false,"workspace":{"id":1},"class":"org.keepassxc.KeePassXC","title":"vault.kdbx"}
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(monitors_normal, clients_normal, &excluded).unwrap(),
            Some("KeePassXC".to_string())
        );

        // 2) Special workspace (-99) scratchpad match while activeWorkspace is 1
        let monitors_special = r#"[
            {"name":"DP-1","activeWorkspace":{"id":1},"specialWorkspace":{"id":-99}}
        ]"#;
        let clients_special = r#"[
            {"mapped":true,"pinned":false,"workspace":{"id":-99},"class":"1password","title":"1Password Vault"},
            {"mapped":true,"pinned":false,"workspace":{"id":1},"class":"firefox","title":"Docs"}
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(monitors_special, clients_special, &excluded)
                .unwrap(),
            Some("1Password".to_string())
        );

        // 3) Pinned window match even if its workspace id is inactive (ws 5)
        let clients_pinned = r#"[
            {"mapped":true,"pinned":true,"workspace":{"id":5},"class":"org.keepassxc.KeePassXC","title":"KeePassXC"}
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(monitors_normal, clients_pinned, &excluded).unwrap(),
            Some("KeePassXC".to_string())
        );

        // 4) Inactive non-pinned workspace -> no false positive
        let clients_inactive = r#"[
            {"mapped":true,"pinned":false,"workspace":{"id":5},"class":"org.keepassxc.KeePassXC","title":"KeePassXC"},
            {"mapped":true,"pinned":false,"workspace":{"id":-99},"class":"1password","title":"1Password"},
            {"mapped":false,"pinned":true,"workspace":{"id":1},"class":"1password","title":"Unmapped"}
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(monitors_normal, clients_inactive, &excluded)
                .unwrap(),
            None
        );

        // 5) Invalid JSON -> fail-closed Err
        assert!(detect_hyprland_excluded_from_json("{bad json", "[]", &excluded).is_err());
        assert!(detect_hyprland_excluded_from_json("[]", "not-json", &excluded).is_err());
    }

    #[test]
    fn detects_hyprland_0_57_special_named_and_unresolvable_workspace_excluded_apps() {
        let excluded = vec!["KeePassXC".to_string(), "1Password".to_string()];

        // 1) Hyprland 0.57.2 visible special:vault WITHOUT numeric `id` -> BLOCKED
        let monitors_special_open = r#"[
            {
                "name": "HEADLESS-1",
                "activeWorkspace": {"id": 1, "name": "1"},
                "specialWorkspace": {"address": "special:vault", "type": "special", "name": "special:vault"}
            }
        ]"#;
        let clients_on_special = r#"[
            {
                "mapped": true,
                "pinned": false,
                "workspace": {"address": "special:vault", "type": "special", "name": "special:vault"},
                "class": "foot",
                "title": "KeePassXC - TestVault"
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(
                monitors_special_open,
                clients_on_special,
                &excluded
            )
            .unwrap(),
            Some("KeePassXC".to_string())
        );

        // 2) Closed special:vault (empty specialWorkspace on monitor) -> ALLOWED
        let monitors_special_closed = r#"[
            {
                "name": "HEADLESS-1",
                "activeWorkspace": {"id": 1, "name": "1"},
                "specialWorkspace": {"address": "", "type": "", "name": ""}
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(
                monitors_special_closed,
                clients_on_special,
                &excluded
            )
            .unwrap(),
            None
        );

        // 3) Visible named workspace WITHOUT numeric `id` -> BLOCKED
        let monitors_named_open = r#"[
            {
                "name": "HEADLESS-1",
                "activeWorkspace": {"address": "name:secret", "name": "secret"},
                "specialWorkspace": {"address": "", "type": "", "name": ""}
            }
        ]"#;
        let clients_on_named = r#"[
            {
                "mapped": true,
                "pinned": false,
                "workspace": {"address": "name:secret", "name": "secret"},
                "class": "1password",
                "title": "Personal Vault"
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(monitors_named_open, clients_on_named, &excluded)
                .unwrap(),
            Some("1Password".to_string())
        );

        // 4) Client with missing or empty workspace object matching excluded_apps -> BLOCKED (fail-closed)
        let clients_empty_ws = r#"[
            {
                "mapped": true,
                "pinned": false,
                "workspace": {},
                "class": "org.keepassxc.KeePassXC",
                "title": "KeePassXC"
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(
                monitors_special_closed,
                clients_empty_ws,
                &excluded
            )
            .unwrap(),
            Some("KeePassXC".to_string())
        );

        let clients_missing_ws = r#"[
            {
                "mapped": true,
                "pinned": false,
                "class": "1password",
                "title": "Vault"
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(
                monitors_special_closed,
                clients_missing_ws,
                &excluded
            )
            .unwrap(),
            Some("1Password".to_string())
        );

        // Non-excluded client with empty workspace still allowed
        let clients_safe_empty_ws = r#"[
            {
                "mapped": true,
                "pinned": false,
                "workspace": {"id": 0, "name": "", "address": ""},
                "class": "firefox",
                "title": "Docs"
            }
        ]"#;
        assert_eq!(
            detect_hyprland_excluded_from_json(
                monitors_special_closed,
                clients_safe_empty_ws,
                &excluded
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn converts_hyprland_cursor_with_hidpi_offset_and_rotation() {
        let monitors = r#"[
            {
                "name": "eDP-1",
                "x": 0,
                "y": 0,
                "width": 3024,
                "height": 1964,
                "scale": 2.0,
                "transform": 0,
                "focused": false
            },
            {
                "name": "DP-1",
                "x": 1512,
                "y": 100,
                "width": 2560,
                "height": 1440,
                "scale": 1.0,
                "transform": 1,
                "focused": true
            }
        ]"#;

        // 1) HiDPI monitor (logical 1512x982 at 0,0) -> exact midpoint
        let (nx, ny) =
            hyprland_cursor_to_normalized("756, 491\n", monitors).expect("should map eDP-1");
        assert!((nx - 500.0).abs() < 1e-6);
        assert!((ny - 500.0).abs() < 1e-6);

        // 2) Offset + rotated monitor (transform=1 swaps 2560x1440 -> logical 1440x2560 at x=1512, y=100)
        // Quarter across width: 1512 + 360 = 1872 -> norm_x = 250.0
        // Half down height: 100 + 1280 = 1380 -> norm_y = 500.0
        let (rx, ry) =
            hyprland_cursor_to_normalized("1872, 1380", monitors).expect("should map rotated DP-1");
        assert!((rx - 250.0).abs() < 1e-6);
        assert!((ry - 500.0).abs() < 1e-6);

        // 3) Invalid cursorpos or monitors JSON returns None
        assert!(hyprland_cursor_to_normalized("not-a-coord", monitors).is_none());
        assert!(hyprland_cursor_to_normalized("100, 200", "{bad json").is_none());
        assert!(hyprland_cursor_to_normalized("100, 200", "[]").is_none());
    }

    #[test]
    fn classifies_hyprland_binds_occupancy_for_free_overmark_and_user_binds() {
        let super_only = r#"[
            {"modmask": 64, "submap": "", "key": "mouse:272", "dispatcher": "movewindow"},
            {"modmask": 64, "submap": "", "key": "mouse:273", "dispatcher": "resizewindow"},
            {"modmask": 0, "submap": "resize", "key": "mouse:272", "dispatcher": "submap"}
        ]"#;
        assert_eq!(
            hyprland_button_occupancy(super_only, "mouse:272").unwrap(),
            HyprBindOccupancy::Free
        );
        assert_eq!(
            hyprland_button_occupancy(super_only, "mouse:273").unwrap(),
            HyprBindOccupancy::Free
        );

        let plain_left_user = r#"[
            {"modmask": 64, "submap": "", "key": "mouse:272", "dispatcher": "movewindow"},
            {"modmask": 0, "submap": "", "key": "mouse:272", "dispatcher": "exec", "arg": "notify-send hi", "description": ""}
        ]"#;
        assert_eq!(
            hyprland_button_occupancy(plain_left_user, "mouse:272").unwrap(),
            HyprBindOccupancy::OccupiedByOther
        );
        assert_eq!(
            hyprland_button_occupancy(plain_left_user, "mouse:273").unwrap(),
            HyprBindOccupancy::Free
        );

        // Overmark bind recognized by description OR by arg containing overmark + --click
        let overmark_binds = r#"[
            {"modmask": 0, "submap": "", "key": "mouse:272", "dispatcher": "execr", "arg": "'/usr/local/bin/om' --click", "description": "overmark-click-dismiss"},
            {"modmask": 0, "submap": "", "key": "mouse:273", "dispatcher": "exec", "arg": "'/usr/bin/overmark' --click", "description": ""}
        ]"#;
        assert_eq!(
            hyprland_button_occupancy(overmark_binds, "mouse:272").unwrap(),
            HyprBindOccupancy::OwnedByOvermark
        );
        assert_eq!(
            hyprland_button_occupancy(overmark_binds, "mouse:273").unwrap(),
            HyprBindOccupancy::OwnedByOvermark
        );

        assert!(hyprland_button_occupancy("{invalid", "mouse:272").is_err());
    }

    #[test]
    fn validates_hyprctl_ok_output_and_rejects_errors() {
        assert!(hyprctl_output_is_ok(true, b"ok"));
        assert!(hyprctl_output_is_ok(true, b"ok\n"));
        assert!(hyprctl_output_is_ok(true, b"  OK\r\n"));

        assert!(!hyprctl_output_is_ok(false, b"ok\n"));
        assert!(!hyprctl_output_is_ok(true, b"unknown request\n"));
        assert!(!hyprctl_output_is_ok(true, b"error: syntax error\n"));
        assert!(!hyprctl_output_is_ok(true, b"err"));
        assert!(!hyprctl_output_is_ok(true, b""));
        assert!(!hyprctl_output_is_ok(true, b"ok\nunknown request"));
        assert!(!hyprctl_output_is_ok(true, &[0xff, 0xfe]));
    }

    #[test]
    fn detects_hyprland_lua_config_provider_from_status() {
        assert!(hyprland_status_uses_lua(
            "\nconfigProvider: lua\nbackend: drm\n"
        ));
        assert!(hyprland_status_uses_lua("configProvider: LUA\r\n"));
        assert!(!hyprland_status_uses_lua(
            "configProvider: hyprlang\nbackend: drm\n"
        ));
        assert!(!hyprland_status_uses_lua("unknown request\n"));
        assert!(!hyprland_status_uses_lua(""));
    }

    #[test]
    fn escapes_hyprland_lua_and_classic_bind_commands_safely() {
        assert_eq!(
            hyprland_classic_bind_spec("mouse:272", "/usr/bin/overmark"),
            ", mouse:272, exec, '/usr/bin/overmark' --click"
        );
        assert_eq!(hyprland_classic_unbind_spec("mouse:272"), ", mouse:272");
        assert_eq!(
            hyprland_lua_bind_script("mouse:272", "/usr/bin/overmark"),
            r#"hl.bind("mouse:272", hl.dsp.exec_raw("\'/usr/bin/overmark\' --click"), { non_consuming = true, description = "overmark-click-dismiss" })"#
        );
        assert_eq!(
            hyprland_lua_unbind_script("mouse:273"),
            r#"hl.unbind("mouse:273")"#
        );

        let tricky = "/tmp/o'brien \"dir\"\\$(id)`rm`\n\r\0/overmark";
        let quoted_lua = lua_double_quote(tricky);
        assert_eq!(
            quoted_lua,
            r#""/tmp/o\'brien \"dir\"\\$(id)`rm`\n\r\000/overmark""#
        );

        let script = hyprland_lua_bind_script("mouse:272", tricky);
        assert!(script.starts_with(r#"hl.bind("mouse:272", hl.dsp.exec_raw(""#));
        assert!(script
            .ends_with(r#""), { non_consuming = true, description = "overmark-click-dismiss" })"#));
        assert!(!script.contains('\n'));
        assert!(!script.contains('\r'));
        assert!(!script.contains('\0'));
        assert!(script.contains(r#"\'\\\'\'"#));
    }

    #[test]
    fn maps_rect_points_to_normalized_coordinates() {
        assert_eq!(
            rect_point_to_normalized(250.0, 150.0, 100.0, 50.0, 300.0, 200.0),
            Some((500.0, 500.0))
        );
        assert_eq!(
            rect_point_to_normalized(99.0, 150.0, 100.0, 50.0, 300.0, 200.0),
            None
        );
        assert_eq!(
            rect_point_to_normalized(150.0, 150.0, 100.0, 50.0, 0.0, 200.0),
            None
        );
    }

    #[test]
    fn parses_hyprland_active_and_special_workspaces_from_json() {
        let active_ws = r#"{"id": 4, "name": "4", "monitor": "DP-1"}"#;
        let monitors_normal = r#"[
            {"name":"eDP-1","focused":false,"activeWorkspace":{"id":1},"specialWorkspace":{"id":-98,"name":"special:scratch"}},
            {"name":"DP-1","focused":true,"activeWorkspace":{"id":4},"specialWorkspace":{"id":0,"name":""}}
        ]"#;
        // Focused monitor has no special workspace (unfocused monitor's special workspace ignored)
        assert_eq!(
            parse_hyprland_active_workspace(Some(active_ws), Some(monitors_normal)),
            Some("hypr:4".to_string())
        );

        // Newer Hyprland 0.57+ empty specialWorkspace omits `id`
        let monitors_v57_empty = r#"[
            {"name":"MacBook","focused":true,"activeWorkspace":{"id":11,"name":"11"},"specialWorkspace":{"address":"","type":"","name":""}}
        ]"#;
        assert_eq!(
            parse_hyprland_active_workspace(
                Some(r#"{"id": 11, "name": "11"}"#),
                Some(monitors_v57_empty)
            ),
            Some("hypr:11".to_string())
        );

        // Active special workspace with numeric id != 0 takes precedence over activeworkspace
        let monitors_special_id = r#"[
            {"name":"DP-1","focused":true,"activeWorkspace":{"id":4},"specialWorkspace":{"id":-99,"name":"special:magic"}}
        ]"#;
        assert_eq!(
            parse_hyprland_active_workspace(Some(active_ws), Some(monitors_special_id)),
            Some("hypr:special:-99".to_string())
        );

        // Active special workspace with omitted id and non-empty name
        let monitors_special_name = r#"[
            {"name":"DP-1","focused":true,"activeWorkspace":{"id":4},"specialWorkspace":{"address":"1","type":"special","name":"special:magic"}}
        ]"#;
        assert_eq!(
            parse_hyprland_active_workspace(Some(active_ws), Some(monitors_special_name)),
            Some("hypr:special:magic".to_string())
        );

        // Falls back to monitors activeWorkspace if activeworkspace -j fails
        assert_eq!(
            parse_hyprland_active_workspace(None, Some(monitors_normal)),
            Some("hypr:4".to_string())
        );

        // Falls back to activeworkspace -j if monitors -j fails
        assert_eq!(
            parse_hyprland_active_workspace(Some(active_ws), None),
            Some("hypr:4".to_string())
        );

        // Multi-monitor: focused monitor's activeWorkspace takes precedence over stale activeworkspace -j
        let monitors_multi = r#"[
            {"name":"QA","focused":false,"activeWorkspace":{"id":1,"name":"1"},"specialWorkspace":{"id":0,"name":""}},
            {"name":"QB","focused":true,"activeWorkspace":{"id":2,"name":"2"},"specialWorkspace":{"id":0,"name":""}}
        ]"#;
        assert_eq!(
            parse_hyprland_active_workspace(
                Some(r#"{"id": 1, "name": "1"}"#),
                Some(monitors_multi)
            ),
            Some("hypr:2".to_string())
        );

        // Hyprland 0.57.2 named activeWorkspace without numeric id
        let monitors_named_ws = r#"[
            {"name":"QA","focused":true,"activeWorkspace":{"address":"name:secret","name":"secret"},"specialWorkspace":{"address":"","type":"","name":""}}
        ]"#;
        assert_eq!(
            parse_hyprland_active_workspace(None, Some(monitors_named_ws)),
            Some("hypr:secret".to_string())
        );

        // Invalid JSON returns None
        assert_eq!(
            parse_hyprland_active_workspace(Some("{bad"), Some("{bad")),
            None
        );
    }

    #[test]
    fn parses_sway_active_workspace_from_json() {
        let sway_ws = r#"[
            {"num": 1, "name": "1:term", "focused": false},
            {"num": 4, "name": "4:web", "focused": true}
        ]"#;
        assert_eq!(
            parse_sway_active_workspace(sway_ws),
            Some("sway:4:web".to_string())
        );
        assert_eq!(parse_sway_active_workspace("[]"), None);
        assert_eq!(parse_sway_active_workspace("{bad"), None);
    }

    #[test]
    fn matches_hyprland_socket2_workspace_change_events() {
        assert!(is_workspace_change_event("workspace>>4\n"));
        assert!(is_workspace_change_event("workspacev2>>4,4\r\n"));
        assert!(is_workspace_change_event("focusedmon>>DP-1,4\n"));
        assert!(is_workspace_change_event("focusedmonv2>>DP-1,4\n"));
        assert!(is_workspace_change_event(
            "activespecial>>special:magic,DP-1\n"
        ));
        assert!(is_workspace_change_event(
            "activespecialv2>>-99,special:magic,DP-1\n"
        ));

        // Non-workspace events must NOT trigger queries
        assert!(!is_workspace_change_event("activewindow>>Alacritty,zsh\n"));
        assert!(!is_workspace_change_event(
            "openwindow>>123,4,Alacritty,zsh\n"
        ));
        assert!(!is_workspace_change_event("createworkspace>>5\n"));
        assert!(!is_workspace_change_event(""));

        // Config reload events (P1-2)
        assert!(is_config_reloaded_event("configreloaded>>\n"));
        assert!(is_config_reloaded_event("configreloaded>>\r\n"));
        assert!(!is_config_reloaded_event("workspace>>4\n"));
        assert!(!is_config_reloaded_event(""));

        assert_eq!(
            hyprland_socket2_path(Some("/run/user/1000"), Some("abc_123")),
            Some(std::path::PathBuf::from(
                "/run/user/1000/hypr/abc_123/.socket2.sock"
            ))
        );
        assert_eq!(
            hyprland_socket2_path(None, Some("abc_123")),
            Some(std::path::PathBuf::from("/tmp/hypr/abc_123/.socket2.sock"))
        );
        assert_eq!(hyprland_socket2_path(Some("/run/user/1000"), None), None);
        assert_eq!(
            hyprland_socket2_path(Some("/run/user/1000"), Some("   ")),
            None
        );
    }
}
