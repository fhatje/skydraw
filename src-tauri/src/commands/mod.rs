use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::annotations::{
    build_demo_scene, AnnotationBatch, AnnotationStore, DemoScene, OverlaySnapshot, SurfaceTone,
};
use crate::config::{save_config, AppConfig};
pub use crate::platform::HitRect;
use crate::platform::{self, PlatformCapabilities};

pub const EVENT_OVERLAY_UPDATE: &str = "overmark:overlay-update";
pub const EVENT_STATUS_UPDATE: &str = "overmark:status-update";
pub const EVENT_OVERLAY_CAPTURE_MASK: &str = "overmark:overlay-capture-mask";

#[derive(Debug, Clone, Serialize)]
pub struct AppRuntimeState {
    pub overlay_interactive: bool,
    pub annotation_count: usize,
    pub status_message: Option<String>,
    pub platform: PlatformCapabilities,
    pub executable_path: String,
}

pub struct ManagedState {
    pub annotations: Mutex<AnnotationStore>,
    pub config: Mutex<AppConfig>,
    pub status_message: Mutex<Option<String>>,
    pub hit_regions: Mutex<Vec<HitRect>>,
    pub overlay_dragging: Mutex<bool>,
    pub last_ignore_cursor: Mutex<bool>,
    pub capture_lock: tokio::sync::Mutex<()>,
    pub executable_path: String,
}

fn resolve_executable_path() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "overmark".into())
}

impl ManagedState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            annotations: Mutex::new(AnnotationStore::default()),
            config: Mutex::new(config),
            status_message: Mutex::new(None),
            hit_regions: Mutex::new(Vec::new()),
            overlay_dragging: Mutex::new(false),
            last_ignore_cursor: Mutex::new(true),
            capture_lock: tokio::sync::Mutex::new(()),
            executable_path: resolve_executable_path(),
        }
    }

    pub fn runtime_state(&self) -> AppRuntimeState {
        // Lock ordering discipline: never hold two mutexes simultaneously.
        let (overlay_interactive, annotation_count) = {
            let store = self.annotations.lock().expect("annotations lock poisoned");
            let snap = store.snapshot();
            (snap.interactive, snap.annotations.len())
        };
        let status_message = self
            .status_message
            .lock()
            .expect("status_message lock poisoned")
            .clone();

        AppRuntimeState {
            overlay_interactive,
            annotation_count,
            status_message,
            platform: platform::capabilities(),
            executable_path: self.executable_path.clone(),
        }
    }
}

pub fn emit_overlay(app: &AppHandle, snapshot: &OverlaySnapshot) {
    let _ = app.emit(EVENT_OVERLAY_UPDATE, snapshot);
}

pub fn emit_overlay_capture_mask(app: &AppHandle, masked: bool) {
    let _ = app.emit(EVENT_OVERLAY_CAPTURE_MASK, masked);
}

pub fn emit_status(app: &AppHandle, state: &ManagedState) {
    let runtime = state.runtime_state();
    let _ = app.emit(EVENT_STATUS_UPDATE, runtime);
}

fn clear_overlay_input_regions(app: &AppHandle, state: &ManagedState, interactive: bool) {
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
        let _ = platform::sync_overlay_input_regions(&overlay, interactive, false, &[]);
        *state
            .last_ignore_cursor
            .lock()
            .expect("last_ignore_cursor lock poisoned") = !interactive;
    }
}

fn cleanup_overlay_if_empty(app: &AppHandle, state: &ManagedState, snapshot: &OverlaySnapshot) {
    if !snapshot.annotations.is_empty() {
        return;
    }
    clear_overlay_input_regions(app, state, snapshot.interactive);
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = None;
}

/// Updates the active desktop workspace in `AnnotationStore`, keeps the overlay layer synced to
/// the focused monitor, and when the workspace changed, immediately emits the filtered overlay
/// snapshot/status and synchronizes click-to-dismiss binds.
pub fn on_workspace_changed(app: &AppHandle, next_ws: Option<String>) {
    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::sync_window_to_focused_monitor(&overlay);
    }

    let state = app.state::<ManagedState>();
    let changed = {
        let mut store = state.annotations.lock().expect("annotations lock poisoned");
        if store.set_active_workspace(next_ws) {
            Some((store.snapshot(), store.has_dismiss_on_click()))
        } else {
            None
        }
    };

    let Some((snapshot, has_dismissable)) = changed else {
        return;
    };

    if snapshot.annotations.is_empty() {
        clear_overlay_input_regions(app, &state, snapshot.interactive);
    }
    emit_overlay(app, &snapshot);
    emit_status(app, &state);
    platform::sync_click_to_dismiss_monitor(app, has_dismissable);
}

/// Re-reconciles Hyprland click-to-dismiss mouse binds immediately after `hyprctl reload` wipes
/// dynamic runtime binds.
pub fn on_hyprland_config_reloaded(app: &AppHandle) {
    let state = app.state::<ManagedState>();
    let has_dismissable = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .has_dismiss_on_click();
    platform::resync_click_to_dismiss_monitor(app, has_dismissable);
}

pub fn apply_annotation_batch_with_workspace(
    app: &AppHandle,
    state: &ManagedState,
    batch: AnnotationBatch,
    surface_tone: Option<SurfaceTone>,
    detected_workspace: Option<String>,
) -> OverlaySnapshot {
    let (snapshot, has_dismissable) = {
        let mut store = state.annotations.lock().expect("annotations lock poisoned");
        if let Some(ws) = detected_workspace {
            store.set_active_workspace(Some(ws));
        }
        let target_ws = store.active_workspace().map(str::to_string);
        let snap = store.apply_batch(batch, surface_tone, target_ws);
        let has_dismissable = store.has_dismiss_on_click();
        (snap, has_dismissable)
    };
    if snapshot.annotations.is_empty() {
        clear_overlay_input_regions(app, state, snapshot.interactive);
    }
    emit_overlay(app, &snapshot);
    emit_status(app, state);
    platform::sync_click_to_dismiss_monitor(app, has_dismissable);
    snapshot
}

pub fn apply_annotation_batch_inner(
    app: &AppHandle,
    state: &ManagedState,
    batch: AnnotationBatch,
) -> OverlaySnapshot {
    let current_ws = platform::active_workspace_id();
    apply_annotation_batch_with_workspace(app, state, batch, None, current_ws)
}

/// Handles a pass-through global click at normalized `0..1000` overlay coordinates.
/// Dismisses any hit `dismiss_on_click: true` annotations (plus sibling annotations in their
/// triggered `group`s) visible on the active workspace and syncs the overlay, status, and click monitor.
pub fn dismiss_on_click_at(app: &AppHandle, norm_x: f64, norm_y: f64) -> usize {
    let state = app.state::<ManagedState>();
    let dismissed = {
        let mut store = state.annotations.lock().expect("annotations lock poisoned");
        store
            .dismiss_at(norm_x, norm_y)
            .map(|(count, snap)| (count, snap, store.has_dismiss_on_click()))
    };

    let Some((count, snapshot, has_dismissable)) = dismissed else {
        return 0;
    };

    cleanup_overlay_if_empty(app, &state, &snapshot);
    emit_overlay(app, &snapshot);
    emit_status(app, &state);
    platform::sync_click_to_dismiss_monitor(app, has_dismissable);
    count
}

/// Handles a Hyprland/Linux `notify-click` IPC event by querying the current cursor position and
/// monitor geometry off the lock, mapping to `0..1000`, and dismissing matching click targets.
#[cfg(target_os = "linux")]
pub async fn handle_notify_click(app: &AppHandle) -> usize {
    let Some((norm_x, norm_y)) =
        tokio::task::spawn_blocking(platform::query_hyprland_cursor_normalized)
            .await
            .ok()
            .flatten()
    else {
        return 0;
    };
    dismiss_on_click_at(app, norm_x, norm_y)
}

#[cfg(not(target_os = "linux"))]
pub async fn handle_notify_click(_app: &AppHandle) -> usize {
    0
}

#[tauri::command]
pub fn get_overlay_snapshot(state: State<'_, ManagedState>) -> OverlaySnapshot {
    state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .snapshot()
}

#[tauri::command]
pub fn get_runtime_state(state: State<'_, ManagedState>) -> AppRuntimeState {
    state.runtime_state()
}

#[tauri::command]
pub fn get_config(state: State<'_, ManagedState>) -> AppConfig {
    state.config.lock().expect("config lock poisoned").clone()
}

#[tauri::command]
pub fn update_config(
    app: AppHandle,
    state: State<'_, ManagedState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    save_config(&app, &config)?;
    *state.config.lock().expect("config lock poisoned") = config.clone();

    let exclude = config.exclude_overlay_from_capture;
    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::update_capture_exclusion(&overlay, exclude);
    }

    emit_status(&app, &state);
    Ok(config)
}

pub fn load_demo_scene_with_workspace(
    app: &AppHandle,
    state: &ManagedState,
    scene: DemoScene,
    detected_workspace: Option<String>,
) -> OverlaySnapshot {
    let batch = build_demo_scene(scene);
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = batch.summary.clone();
    apply_annotation_batch_with_workspace(app, state, batch, None, detected_workspace)
}

#[tauri::command]
pub fn load_demo_scene(
    app: AppHandle,
    state: State<'_, ManagedState>,
    scene: DemoScene,
) -> OverlaySnapshot {
    let current_ws = platform::active_workspace_id();
    load_demo_scene_with_workspace(&app, &state, scene, current_ws)
}

#[tauri::command]
pub fn clear_annotations(app: AppHandle, state: State<'_, ManagedState>) -> OverlaySnapshot {
    let snapshot = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .clear();
    clear_overlay_input_regions(&app, &state, snapshot.interactive);
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = None;
    emit_overlay(&app, &snapshot);
    emit_status(&app, &state);
    platform::sync_click_to_dismiss_monitor(&app, false);
    snapshot
}

#[tauri::command]
pub fn dismiss_annotation(
    app: AppHandle,
    state: State<'_, ManagedState>,
    id: String,
) -> OverlaySnapshot {
    let (snapshot, has_dismissable) = {
        let mut store = state.annotations.lock().expect("annotations lock poisoned");
        let snap = store.dismiss(&id);
        let has_dismissable = store.has_dismiss_on_click();
        (snap, has_dismissable)
    };
    cleanup_overlay_if_empty(&app, &state, &snapshot);
    emit_overlay(&app, &snapshot);
    emit_status(&app, &state);
    platform::sync_click_to_dismiss_monitor(&app, has_dismissable);
    snapshot
}

#[tauri::command]
pub fn dismiss_click_target(
    app: AppHandle,
    state: State<'_, ManagedState>,
    id: String,
) -> OverlaySnapshot {
    let (changed, snapshot, has_dismissable) = {
        let mut store = state.annotations.lock().expect("annotations lock poisoned");
        let changed = store.dismiss_annotation_or_group(&id);
        (changed, store.snapshot(), store.has_dismiss_on_click())
    };
    if changed {
        cleanup_overlay_if_empty(&app, &state, &snapshot);
        emit_overlay(&app, &snapshot);
        emit_status(&app, &state);
        platform::sync_click_to_dismiss_monitor(&app, has_dismissable);
    }
    snapshot
}

#[tauri::command]
pub fn set_overlay_interactive(
    app: AppHandle,
    state: State<'_, ManagedState>,
    interactive: bool,
) -> Result<OverlaySnapshot, String> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let dragging = *state
            .overlay_dragging
            .lock()
            .expect("overlay_dragging lock poisoned");
        let regions = state
            .hit_regions
            .lock()
            .expect("hit_regions lock poisoned")
            .clone();
        platform::sync_overlay_input_regions(&overlay, interactive, dragging, &regions)?;
        *state
            .last_ignore_cursor
            .lock()
            .expect("last_ignore_cursor lock poisoned") = !(interactive || dragging);
    }
    let snapshot = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .set_interactive(interactive);
    emit_overlay(&app, &snapshot);
    emit_status(&app, &state);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_overlay_hit_regions(
    app: AppHandle,
    state: State<'_, ManagedState>,
    regions: Vec<HitRect>,
) {
    let is_empty = regions.is_empty();
    #[cfg(target_os = "linux")]
    let linux_regions = regions.clone();
    *state.hit_regions.lock().expect("hit_regions lock poisoned") = regions;
    if let Some(overlay) = app.get_webview_window("overlay") {
        let interactive = state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .is_interactive();
        let dragging = *state
            .overlay_dragging
            .lock()
            .expect("overlay_dragging lock poisoned");

        #[cfg(target_os = "linux")]
        {
            let _ = is_empty;
            let _ = platform::sync_overlay_input_regions(
                &overlay,
                interactive,
                dragging,
                &linux_regions,
            );
        }

        // On macOS/Windows, the 40ms cursor hit-tester owns hover transitions so updating
        // hit-regions while hovering never flickers `ignoresMouseEvents` back to true.
        // Only restore click-through immediately when all hit regions are gone.
        #[cfg(not(target_os = "linux"))]
        if is_empty && !interactive && !dragging {
            let mut last = state
                .last_ignore_cursor
                .lock()
                .expect("last_ignore_cursor lock poisoned");
            if !*last && platform::set_overlay_click_through(&overlay, false).is_ok() {
                *last = true;
            }
        }
    }
}

#[tauri::command]
pub fn set_overlay_dragging(app: AppHandle, state: State<'_, ManagedState>, dragging: bool) {
    *state
        .overlay_dragging
        .lock()
        .expect("overlay_dragging lock poisoned") = dragging;
    if let Some(overlay) = app.get_webview_window("overlay") {
        let interactive = state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .is_interactive();
        let regions = state
            .hit_regions
            .lock()
            .expect("hit_regions lock poisoned")
            .clone();
        if platform::sync_overlay_input_regions(&overlay, interactive, dragging, &regions).is_ok() {
            *state
                .last_ignore_cursor
                .lock()
                .expect("last_ignore_cursor lock poisoned") = !(interactive || dragging);
        }
    }
}

#[tauri::command]
pub fn open_settings_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("settings") {
        win.show().map_err(|e| e.to_string())?;
        win.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    platform::cleanup_click_to_dismiss_monitor();
    platform::ipc_control::cleanup_ipc();
    app.exit(0);
}
