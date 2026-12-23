#[cfg(target_os = "linux")]
pub mod ipc_control;
#[cfg(target_os = "linux")]
pub mod layer_shell;
#[cfg(target_os = "linux")]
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

    pub const PROMPT_BAR_W: i32 = 790;
    pub const PROMPT_BAR_H: i32 = 146;

    pub static LAYER_SHELL_ACTIVE: AtomicBool = AtomicBool::new(false);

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

    #[derive(Debug, Clone, Copy)]
    pub struct PromptBarPlacement {
        pub margin_left: i32,
        pub margin_top: i32,
        pub monitor_w: i32,
        pub monitor_h: i32,
    }

    impl Default for PromptBarPlacement {
        fn default() -> Self {
            Self {
                margin_left: 350,
                margin_top: 14,
                monitor_w: 1920,
                monitor_h: 1080,
            }
        }
    }

    pub fn overlay_input_state() -> &'static Mutex<OverlayInputState> {
        static STATE: OnceLock<Mutex<OverlayInputState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(OverlayInputState::default()))
    }

    pub fn prompt_bar_placement() -> &'static Mutex<PromptBarPlacement> {
        static STATE: OnceLock<Mutex<PromptBarPlacement>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(PromptBarPlacement::default()))
    }

    pub fn window_monitors() -> &'static Mutex<HashMap<String, String>> {
        static STATE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn record_window_monitor(label: &str, monitor_name: Option<String>) {
        if let Some(name) = monitor_name {
            window_monitors()
                .lock()
                .expect("window_monitors poisoned")
                .insert(label.to_string(), name);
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
                    format!(
                        "Screenshot blockiert: Fensterprüfung fehlgeschlagen (hyprctl monitors: {e})"
                    )
                })?;
            if !monitors_out.status.success() {
                return Err(format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (hyprctl monitors exit {})",
                    monitors_out.status
                ));
            }
            let clients_out = Command::new("hyprctl")
                .args(["clients", "-j"])
                .output()
                .map_err(|e| {
                    format!(
                        "Screenshot blockiert: Fensterprüfung fehlgeschlagen (hyprctl clients: {e})"
                    )
                })?;
            if !clients_out.status.success() {
                return Err(format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (hyprctl clients exit {})",
                    clients_out.status
                ));
            }

            let monitors_str = std::str::from_utf8(&monitors_out.stdout).map_err(|e| {
                format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (ungültiges UTF-8 in hyprctl monitors: {e})"
                )
            })?;
            let clients_str = std::str::from_utf8(&clients_out.stdout).map_err(|e| {
                format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (ungültiges UTF-8 in hyprctl clients: {e})"
                )
            })?;

            return super::detect_hyprland_excluded_from_json(monitors_str, clients_str, excluded);
        }

        if std::env::var_os("SWAYSOCK").is_some() {
            let output = Command::new("swaymsg")
                .args(["-t", "get_tree"])
                .output()
                .map_err(|e| {
                    format!(
                        "Screenshot blockiert: Fensterprüfung fehlgeschlagen (swaymsg get_tree: {e})"
                    )
                })?;
            if !output.status.success() {
                return Err(format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (swaymsg exit {})",
                    output.status
                ));
            }
            let tree: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
                format!(
                    "Screenshot blockiert: Fensterprüfung fehlgeschlagen (ungültiges swaymsg-JSON: {e})"
                )
            })?;
            return Ok(find_excluded_in_sway_tree(&tree, excluded));
        }

        Ok(None)
    }

    pub fn excluded_apps_supported() -> bool {
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
            || std::env::var_os("SWAYSOCK").is_some()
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
/// excluded app visible on an active workspace, an open special workspace (`id != 0`), or
/// pinned across workspaces. Fails closed (`Err`) on invalid JSON.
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
        format!(
            "Screenshot blockiert: Fensterprüfung fehlgeschlagen (ungültiges monitors-JSON: {e})"
        )
    })?;
    let monitors = monitors_val.as_array().ok_or_else(|| {
        "Screenshot blockiert: Fensterprüfung fehlgeschlagen (monitors-JSON ist kein Array)"
            .to_string()
    })?;

    let clients_val: serde_json::Value = serde_json::from_str(clients_json).map_err(|e| {
        format!(
            "Screenshot blockiert: Fensterprüfung fehlgeschlagen (ungültiges clients-JSON: {e})"
        )
    })?;
    let clients = clients_val.as_array().ok_or_else(|| {
        "Screenshot blockiert: Fensterprüfung fehlgeschlagen (clients-JSON ist kein Array)"
            .to_string()
    })?;

    let mut visible_ws_ids = std::collections::HashSet::<i64>::new();
    for monitor in monitors {
        if let Some(active_id) = monitor
            .get("activeWorkspace")
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64())
        {
            visible_ws_ids.insert(active_id);
        }
        if let Some(special_id) = monitor
            .get("specialWorkspace")
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64())
        {
            if special_id != 0 {
                visible_ws_ids.insert(special_id);
            }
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
        let ws_id = client
            .get("workspace")
            .and_then(|w| w.get("id"))
            .and_then(|v| v.as_i64());
        let on_visible_ws = ws_id.is_some_and(|id| visible_ws_ids.contains(&id));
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
        {
            let mut map = linux_state::window_monitors()
                .lock()
                .expect("window_monitors poisoned");
            if map.get(&label).map(String::as_str) == Some(focused.name.as_str()) {
                return;
            }
            map.insert(label.clone(), focused.name);
        }

        let win = window.clone();
        let is_prompt_bar = label == "prompt-bar";
        let _ = window.run_on_main_thread(move || {
            use gtk::prelude::WidgetExt as _;

            let Ok(gtk_win) = win.gtk_window() else {
                return;
            };
            if !layer_shell::is_layer_window(&gtk_win) {
                return;
            }

            let (mon, mon_w, mon_h) = linux_state::resolve_gdk_monitor();
            let was_visible = gtk_win.is_visible();
            if was_visible {
                gtk_win.hide();
            }
            layer_shell::set_monitor(&gtk_win, mon.as_ref());
            if is_prompt_bar {
                let margin_left = ((mon_w - linux_state::PROMPT_BAR_W) / 2).max(8);
                let margin_top = 14;
                {
                    let mut p = linux_state::prompt_bar_placement()
                        .lock()
                        .expect("prompt_bar_placement poisoned");
                    p.margin_left = margin_left;
                    p.margin_top = margin_top;
                    p.monitor_w = mon_w;
                    p.monitor_h = mon_h;
                }
                layer_shell::set_margin(&gtk_win, layer_shell::Edge::Left, margin_left);
                layer_shell::set_margin(&gtk_win, layer_shell::Edge::Top, margin_top);
            }
            if was_visible {
                gtk_win.show();
            }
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

pub fn capabilities() -> PlatformCapabilities {
    #[cfg(target_os = "macos")]
    {
        PlatformCapabilities {
            os: "macos",
            display_server: "quartz",
            click_through_supported: true,
            capture_self_exclusion_supported: true,
            excluded_apps_supported: false,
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
            excluded_apps_supported: false,
            notes: None,
        }
    }

    #[cfg(target_os = "linux")]
    {
        let is_wayland = linux_state::is_wayland();
        let layer_active = linux_state::layer_shell_active();
        let excluded_apps_supported = linux_state::excluded_apps_supported();
        if is_wayland && layer_active {
            PlatformCapabilities {
                os: "linux",
                display_server: "wayland (layer-shell)",
                click_through_supported: true,
                capture_self_exclusion_supported: true,
                excluded_apps_supported,
                notes: Some(
                    "Native wlr-layer-shell overlay active. Bind compositor hotkeys to `overmark --toggle-bar`, `--clear`, or `--toggle-interact`.",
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
                notes: Some(note),
            }
        } else {
            PlatformCapabilities {
                os: "linux",
                display_server: "x11",
                click_through_supported: true,
                capture_self_exclusion_supported: true,
                excluded_apps_supported,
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
                    linux_state::LAYER_SHELL_ACTIVE
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    let (mon, _w, _h) = linux_state::resolve_gdk_monitor();
                    linux_state::record_window_monitor(
                        window.label(),
                        linux_state::focused_wayland_monitor().map(|m| m.name),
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
                let _ = window.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
                let _ = window.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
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
            // IMPORTANT: Elevate window level BEFORE positioning/sizing so macOS AppKit does not
            // clamp the window below the menu bar (~24-38px vertical drift).
            apply_os_overlay_flags_main_thread(&win, exclude_from_capture, 25);

            if let Ok(Some(monitor)) = win.primary_monitor() {
                let scale = monitor.scale_factor();
                let pos = monitor.position().to_logical::<f64>(scale);
                let size = monitor.size().to_logical::<f64>(scale);
                let _ = win.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
                let _ = win.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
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
            let _ = window.set_position(Position::Logical(LogicalPosition::new(pos.x, pos.y)));
            let _ = window.set_size(Size::Logical(LogicalSize::new(size.width, size.height)));
        }

        let _ = window.set_ignore_cursor_events(true);
    }
}

/// Positions the Prompt Bar centered near the top edge of the active monitor and keeps it above the overlay.
pub fn configure_prompt_bar_window(window: &WebviewWindow, exclude_from_capture: bool) {
    #[cfg(target_os = "linux")]
    {
        let _ = exclude_from_capture;
        if let Ok(gtk_win) = window.gtk_window() {
            use gtk::prelude::{GtkWindowExt as _, WidgetExt as _};

            gtk_win.set_app_paintable(true);
            gtk_win.set_decorated(false);
            gtk_win.set_skip_taskbar_hint(true);
            gtk_win.set_skip_pager_hint(true);
            gtk_win.set_accept_focus(true);
            gtk_win.set_can_focus(true);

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
                    let (mon, mon_w, mon_h) = linux_state::resolve_gdk_monitor();
                    linux_state::record_window_monitor(
                        window.label(),
                        linux_state::focused_wayland_monitor().map(|m| m.name),
                    );
                    let margin_left = ((mon_w - linux_state::PROMPT_BAR_W) / 2).max(8);
                    let margin_top = 14;

                    {
                        let mut p = linux_state::prompt_bar_placement()
                            .lock()
                            .expect("prompt_bar_placement poisoned");
                        p.margin_left = margin_left;
                        p.margin_top = margin_top;
                        p.monitor_w = mon_w;
                        p.monitor_h = mon_h;
                    }

                    layer_shell::set_namespace(&gtk_win, "overmark-prompt-bar");
                    layer_shell::set_layer(&gtk_win, layer_shell::Layer::Overlay);
                    layer_shell::set_monitor(&gtk_win, mon.as_ref());
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Top, true);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Left, true);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Right, false);
                    layer_shell::set_anchor(&gtk_win, layer_shell::Edge::Bottom, false);
                    layer_shell::set_margin(&gtk_win, layer_shell::Edge::Left, margin_left);
                    layer_shell::set_margin(&gtk_win, layer_shell::Edge::Top, margin_top);
                    // Respect top bar exclusive zone so the prompt bar sits neatly underneath it.
                    layer_shell::set_exclusive_zone(&gtk_win, 0);
                    layer_shell::set_keyboard_mode(&gtk_win, layer_shell::KeyboardMode::OnDemand);

                    gtk_win.set_size_request(linux_state::PROMPT_BAR_W, linux_state::PROMPT_BAR_H);
                    gtk_win.resize(1, 1);
                    return;
                }
            }
        }
    }

    if let Ok(Some(monitor)) = window.primary_monitor() {
        let scale = monitor.scale_factor();
        let m_pos = monitor.position().to_logical::<f64>(scale);
        let m_size = monitor.size().to_logical::<f64>(scale);
        let bar_w = 790.0;
        let x = m_pos.x + (m_size.width - bar_w) / 2.0;
        #[cfg(target_os = "macos")]
        let top_offset = 42.0;
        #[cfg(not(target_os = "macos"))]
        let top_offset = 32.0;
        let y = m_pos.y + top_offset;
        let _ = window.set_position(Position::Logical(LogicalPosition::new(x, y)));
    }

    #[cfg(not(target_os = "linux"))]
    apply_os_overlay_flags(window, exclude_from_capture, 26);
}

/// Smoothly nudges the Prompt Bar on Wayland layer-shell by updating its top/left margins.
pub fn nudge_prompt_bar(window: &WebviewWindow, dx: i32, dy: i32) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if !linux_state::layer_shell_active() {
            return Ok(());
        }
        let win = window.clone();
        window
            .run_on_main_thread(move || {
                if let Ok(gtk_win) = win.gtk_window() {
                    if !layer_shell::is_layer_window(&gtk_win) {
                        return;
                    }
                    let mut p = linux_state::prompt_bar_placement()
                        .lock()
                        .expect("prompt_bar_placement poisoned");
                    let max_left = (p.monitor_w - linux_state::PROMPT_BAR_W - 8).max(8);
                    let max_top = (p.monitor_h - linux_state::PROMPT_BAR_H - 8).max(8);
                    p.margin_left = (p.margin_left + dx).clamp(8, max_left);
                    p.margin_top = (p.margin_top + dy).clamp(4, max_top);
                    layer_shell::set_margin(&gtk_win, layer_shell::Edge::Left, p.margin_left);
                    layer_shell::set_margin(&gtk_win, layer_shell::Edge::Top, p.margin_top);
                }
            })
            .map_err(|e| e.to_string())
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, dx, dy);
        Ok(())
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

#[cfg(target_os = "macos")]
fn apply_os_overlay_flags(window: &WebviewWindow, exclude_from_capture: bool, level: isize) {
    let win = window.clone();
    let _ = window.run_on_main_thread(move || {
        apply_os_overlay_flags_main_thread(&win, exclude_from_capture, level);
    });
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
}
