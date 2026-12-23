use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::annotations::{
    build_demo_scene, AnnotationBatch, AnnotationStore, CaptureMode, DemoScene, OverlaySnapshot,
    SessionMemory, SessionStatus,
};
use crate::capture::{
    capture_luma_thumbnail, capture_primary_monitor, compute_frame_diff, compute_roi_diff,
    CaptureOptions,
};
use crate::config::{
    normalize_optional_base_url, save_config, AppConfig, AuthKind, ProviderKind, VisionSpeedProfile,
};
use crate::llm::{self, LocalModelInfo, PromptContext};
pub use crate::platform::HitRect;
use crate::platform::{self, PlatformCapabilities};

pub const EVENT_OVERLAY_UPDATE: &str = "overmark:overlay-update";
pub const EVENT_STATUS_UPDATE: &str = "overmark:status-update";
pub const EVENT_OVERLAY_CAPTURE_MASK: &str = "overmark:overlay-capture-mask";

#[derive(Debug, Clone, Serialize)]
pub struct AppRuntimeState {
    pub capture_mode: CaptureMode,
    pub capture_active: bool,
    pub busy: bool,
    pub mic_active: bool,
    pub overlay_interactive: bool,
    pub annotation_count: usize,
    pub configured_provider: ProviderKind,
    pub configured_model: String,
    pub active_model: Option<String>,
    pub status_message: Option<String>,
    pub last_error: Option<String>,
    pub session: SessionStatus,
    pub platform: PlatformCapabilities,
}

pub struct ManagedState {
    pub annotations: Mutex<AnnotationStore>,
    pub memory: Mutex<SessionMemory>,
    pub config: Mutex<AppConfig>,
    pub capture_mode: Mutex<CaptureMode>,
    pub capture_active: Mutex<bool>,
    pub busy: Mutex<bool>,
    pub mic_active: Mutex<bool>,
    pub active_model: Mutex<Option<String>>,
    pub status_message: Mutex<Option<String>>,
    pub last_error: Mutex<Option<String>>,
    pub hit_regions: Mutex<Vec<HitRect>>,
    pub overlay_dragging: Mutex<bool>,
    pub last_ignore_cursor: Mutex<bool>,
    pub active_turn_cancel: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    pub capture_lock: tokio::sync::Mutex<()>,
    pub turn_generation: AtomicU64,
}

impl ManagedState {
    pub fn new(config: AppConfig) -> Self {
        let default_mode = config.default_capture_mode;
        Self {
            annotations: Mutex::new(AnnotationStore::default()),
            memory: Mutex::new(SessionMemory::default()),
            config: Mutex::new(config),
            capture_mode: Mutex::new(default_mode),
            capture_active: Mutex::new(false),
            busy: Mutex::new(false),
            mic_active: Mutex::new(false),
            active_model: Mutex::new(None),
            status_message: Mutex::new(None),
            last_error: Mutex::new(None),
            hit_regions: Mutex::new(Vec::new()),
            overlay_dragging: Mutex::new(false),
            last_ignore_cursor: Mutex::new(true),
            active_turn_cancel: Mutex::new(None),
            capture_lock: tokio::sync::Mutex::new(()),
            turn_generation: AtomicU64::new(0),
        }
    }

    /// Bumps the turn generation counter and triggers cancellation for any in-flight vision turn.
    pub fn invalidate_active_turn(&self) -> bool {
        self.turn_generation.fetch_add(1, Ordering::SeqCst);
        let cancel_tx = self
            .active_turn_cancel
            .lock()
            .expect("active_turn_cancel lock poisoned")
            .take();
        if let Some(tx) = cancel_tx {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }

    pub fn runtime_state(&self) -> AppRuntimeState {
        let snap = self
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .snapshot();
        let session = self.memory.lock().expect("memory lock poisoned").status();
        let (configured_provider, configured_model) = {
            let cfg = self.config.lock().expect("config lock poisoned");
            (cfg.llm_provider.clone(), cfg.llm_model.clone())
        };
        AppRuntimeState {
            capture_mode: *self
                .capture_mode
                .lock()
                .expect("capture_mode lock poisoned"),
            capture_active: *self
                .capture_active
                .lock()
                .expect("capture_active lock poisoned"),
            busy: *self.busy.lock().expect("busy lock poisoned"),
            mic_active: *self.mic_active.lock().expect("mic_active lock poisoned"),
            overlay_interactive: snap.interactive,
            annotation_count: snap.annotations.len(),
            configured_provider,
            configured_model,
            active_model: self
                .active_model
                .lock()
                .expect("active_model lock poisoned")
                .clone(),
            status_message: self
                .status_message
                .lock()
                .expect("status_message lock poisoned")
                .clone(),
            last_error: self
                .last_error
                .lock()
                .expect("last_error lock poisoned")
                .clone(),
            session,
            platform: platform::capabilities(),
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
pub fn apply_annotation_batch(
    app: AppHandle,
    state: State<'_, ManagedState>,
    batch: AnnotationBatch,
) -> OverlaySnapshot {
    apply_annotation_batch_inner(&app, &state, batch)
}

pub fn apply_annotation_batch_inner(
    app: &AppHandle,
    state: &ManagedState,
    batch: AnnotationBatch,
) -> OverlaySnapshot {
    let snapshot = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .apply_batch(batch);
    emit_overlay(app, &snapshot);
    emit_status(app, state);
    snapshot
}

#[tauri::command]
pub fn load_demo_scene(
    app: AppHandle,
    state: State<'_, ManagedState>,
    scene: DemoScene,
) -> OverlaySnapshot {
    *state.last_error.lock().expect("last_error lock poisoned") = None;
    let batch = build_demo_scene(scene);
    apply_annotation_batch(app, state, batch)
}

#[tauri::command]
pub fn dismiss_annotation(
    app: AppHandle,
    state: State<'_, ManagedState>,
    id: String,
) -> OverlaySnapshot {
    let snapshot = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .dismiss(&id);
    emit_overlay(&app, &snapshot);
    emit_status(&app, &state);
    snapshot
}

#[tauri::command]
pub fn clear_annotations(app: AppHandle, state: State<'_, ManagedState>) -> OverlaySnapshot {
    state.invalidate_active_turn();
    let snapshot = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .clear();
    state
        .hit_regions
        .lock()
        .expect("hit_regions lock poisoned")
        .clear();
    *state
        .overlay_dragging
        .lock()
        .expect("overlay_dragging lock poisoned") = false;
    state.memory.lock().expect("memory lock poisoned").clear();
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") = false;
    if let Some(overlay) = app.get_webview_window("overlay") {
        let interactive = state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .is_interactive();
        let _ = platform::sync_overlay_input_regions(&overlay, interactive, false, &[]);
        *state
            .last_ignore_cursor
            .lock()
            .expect("last_ignore_cursor lock poisoned") = !interactive;
    }
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = None;
    *state.last_error.lock().expect("last_error lock poisoned") = None;
    emit_overlay(&app, &snapshot);
    emit_status(&app, &state);
    snapshot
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
pub fn nudge_prompt_bar(app: AppHandle, dx: i32, dy: i32) -> Result<(), String> {
    if let Some(bar) = app.get_webview_window("prompt-bar") {
        platform::nudge_prompt_bar(&bar, dx, dy)?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_capture_mode(
    app: AppHandle,
    state: State<'_, ManagedState>,
    mode: CaptureMode,
) -> AppRuntimeState {
    let prev_mode = {
        let mut guard = state
            .capture_mode
            .lock()
            .expect("capture_mode lock poisoned");
        let prev = *guard;
        *guard = mode;
        prev
    };
    let (was_guide_active, guide_active, guide_paused) = {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        let was_active = mem.guide.active;
        if mode != CaptureMode::Guide {
            mem.stop_guide();
        }
        (was_active, mem.guide.active, mem.guide.paused)
    };
    if mode != CaptureMode::Guide && (prev_mode == CaptureMode::Guide || was_guide_active) {
        state.invalidate_active_turn();
    }
    let busy = *state.busy.lock().expect("busy lock poisoned");
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") =
        busy || (mode == CaptureMode::Guide && guide_active && !guide_paused);
    emit_status(&app, &state);
    state.runtime_state()
}

/// Pauses or resumes Guide auto-advance without wiping the walkthrough state.
#[tauri::command]
pub fn toggle_guide_pause(app: AppHandle, state: State<'_, ManagedState>) -> AppRuntimeState {
    let (guide_active, now_paused, current_instr) = {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        if !mem.guide.active {
            return state.runtime_state();
        }
        let next_paused = !mem.guide.paused;
        mem.set_guide_paused(next_paused);
        (
            mem.guide.active,
            mem.guide.paused,
            mem.guide.current_instruction.clone(),
        )
    };
    let mode = *state
        .capture_mode
        .lock()
        .expect("capture_mode lock poisoned");
    let busy = *state.busy.lock().expect("busy lock poisoned");
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") =
        busy || (mode == CaptureMode::Guide && guide_active && !now_paused);
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some(if now_paused {
        "Guide pausiert".into()
    } else {
        current_instr.unwrap_or_else(|| "Guide fortgesetzt".into())
    });
    emit_status(&app, &state);
    state.runtime_state()
}

/// Stops the active Guide loop cleanly without wiping Ask conversation history.
#[tauri::command]
pub fn stop_guide(app: AppHandle, state: State<'_, ManagedState>) -> AppRuntimeState {
    state.invalidate_active_turn();
    {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        mem.stop_guide();
    }
    let busy = *state.busy.lock().expect("busy lock poisoned");
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") = busy;
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some("Guide beendet".into());
    emit_status(&app, &state);
    state.runtime_state()
}

/// Immediately cancels an in-flight vision capture / LLM turn.
#[tauri::command]
pub fn cancel_prompt(app: AppHandle, state: State<'_, ManagedState>) -> AppRuntimeState {
    if state.invalidate_active_turn() {
        *state.last_error.lock().expect("last_error lock poisoned") = None;
        *state
            .status_message
            .lock()
            .expect("status_message lock poisoned") = Some("Abgebrochen".into());
        emit_status(&app, &state);
    }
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
    mut config: AppConfig,
) -> Result<AppConfig, String> {
    config.llm_base_url = normalize_optional_base_url(config.llm_base_url.as_deref())?;
    save_config(&app, &config)?;
    *state.config.lock().expect("config lock poisoned") = config.clone();

    let exclude = config.exclude_overlay_from_capture;
    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::update_capture_exclusion(&overlay, exclude);
    }
    if let Some(bar) = app.get_webview_window("prompt-bar") {
        platform::update_capture_exclusion(&bar, exclude);
    }

    emit_status(&app, &state);
    Ok(config)
}

#[tauri::command]
pub async fn discover_local_models(
    state: State<'_, ManagedState>,
) -> Result<Vec<LocalModelInfo>, String> {
    let custom_url = state
        .config
        .lock()
        .expect("config lock poisoned")
        .llm_base_url
        .clone();
    Ok(llm::discover_local_models(custom_url.as_deref()).await)
}

#[tauri::command]
pub fn select_model(
    app: AppHandle,
    state: State<'_, ManagedState>,
    provider: ProviderKind,
    model: String,
    base_url: Option<String>,
) -> Result<AppRuntimeState, String> {
    let validated_base_url = if provider == ProviderKind::CodexCli {
        None
    } else {
        normalize_optional_base_url(base_url.as_deref())?
    };
    let updated_cfg = {
        let mut cfg = state.config.lock().expect("config lock poisoned");
        cfg.llm_provider = provider.clone();
        cfg.llm_model = model;
        if matches!(
            provider,
            ProviderKind::CodexCli | ProviderKind::Ollama | ProviderKind::OpenAiCompatible
        ) {
            cfg.llm_auth = AuthKind::LocalNoAuth;
        }
        if provider == ProviderKind::CodexCli {
            cfg.llm_base_url = None;
        } else if validated_base_url.is_some() {
            cfg.llm_base_url = validated_base_url;
        }
        cfg.clone()
    };
    save_config(&app, &updated_cfg)?;
    emit_status(&app, &state);
    Ok(state.runtime_state())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    if let Some(state) = app.try_state::<ManagedState>() {
        state.invalidate_active_turn();
    }
    #[cfg(target_os = "linux")]
    platform::ipc_control::cleanup_socket();
    app.exit(0);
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
pub fn toggle_prompt_bar(app: AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("prompt-bar") {
        let visible = win.is_visible().unwrap_or(true);
        if visible {
            win.hide().map_err(|e| e.to_string())?;
            return Ok(false);
        }
        platform::sync_window_to_focused_monitor(&win);
        win.show().map_err(|e| e.to_string())?;
        win.set_focus().map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

/// Captures the active display, sends screenshot + prompt + session memory to the configured
/// Vision LLM (Codex CLI / local Ollama / LM Studio), and draws the returned annotations.
#[tauri::command]
pub async fn submit_prompt(
    app: AppHandle,
    state: State<'_, ManagedState>,
    prompt: String,
) -> Result<OverlaySnapshot, String> {
    let trimmed = prompt.trim().to_string();
    if trimmed.is_empty() {
        return Ok(get_overlay_snapshot(state));
    }

    // Explicit slash shortcuts remain available for instant offline UI previews
    if trimmed.eq_ignore_ascii_case("/demo math") {
        return Ok(load_demo_scene(app, state, DemoScene::PdfMathDerivation));
    }
    if trimmed.eq_ignore_ascii_case("/demo ui") {
        return Ok(load_demo_scene(app, state, DemoScene::UiWalkthrough));
    }

    run_vision_turn(&app, &state, trimmed, false).await
}

/// Manually checks the current screen and advances the active Guide walkthrough to the next step.
#[tauri::command]
pub async fn advance_guide_step(
    app: AppHandle,
    state: State<'_, ManagedState>,
) -> Result<OverlaySnapshot, String> {
    let active = state
        .memory
        .lock()
        .expect("memory lock poisoned")
        .guide
        .active;
    if !active {
        return Ok(get_overlay_snapshot(state));
    }
    run_vision_turn(
        &app,
        &state,
        "Prüfe meinen aktuellen Bildschirm: Falls ich den Schritt erledigt habe, zeige den nächsten Schritt.".into(),
        false,
    )
    .await
}

/// Shared execution pipeline for both manual prompts (Ask & Guide) and automatic Guide step checks.
pub async fn run_vision_turn(
    app: &AppHandle,
    state: &ManagedState,
    user_request: String,
    is_auto_advance: bool,
) -> Result<OverlaySnapshot, String> {
    {
        let mut busy = state.busy.lock().expect("busy lock poisoned");
        if *busy {
            drop(busy);
            return Ok(state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .snapshot());
        }
        *busy = true;
    }

    let my_gen = state.turn_generation.load(Ordering::SeqCst);
    let mut cancel_rx = {
        let (tx, rx) = tokio::sync::oneshot::channel();
        *state
            .active_turn_cancel
            .lock()
            .expect("active_turn_cancel lock poisoned") = Some(tx);
        rx
    };

    if state.turn_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(finish_cancelled(app, state));
    }

    let cfg = state.config.lock().expect("config lock poisoned").clone();
    let mode = *state
        .capture_mode
        .lock()
        .expect("capture_mode lock poisoned");

    // Privacy gate: verify no protected app from `excluded_apps` is visible BEFORE mutating
    // GuideState or clearing existing annotations, and allow immediate cancellation.
    let excluded_apps = cfg.excluded_apps.clone();
    let privacy_handle =
        tokio::task::spawn_blocking(move || platform::detect_visible_excluded_app(&excluded_apps));
    let privacy_result = tokio::select! {
        biased;
        _ = &mut cancel_rx => {
            return Ok(finish_cancelled(app, state));
        }
        res = privacy_handle => res,
    };

    if state.turn_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(finish_cancelled(app, state));
    }

    let privacy_error = match privacy_result {
        Ok(Ok(None)) => None,
        Ok(Ok(Some(app_name))) => Some(format!(
            "Screenshot blockiert: Geschützte App sichtbar ({app_name})"
        )),
        Ok(Err(err_msg)) => Some(err_msg),
        Err(join_err) => Some(format!(
            "Screenshot blockiert: Fensterprüfung fehlgeschlagen ({join_err})"
        )),
    };
    if let Some(msg) = privacy_error {
        if mode == CaptureMode::Guide {
            let mut mem = state.memory.lock().expect("memory lock poisoned");
            if mem.guide.active {
                mem.guide.waiting_for_change = true;
            }
        }
        finish_with_error(app, state, msg.clone());
        return Err(msg);
    }

    // Update Guide session lifecycle before capturing so PromptContext sees the active goal/step.
    let (memory_turns, guide_snapshot) = {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        if mode == CaptureMode::Guide {
            if !is_auto_advance && (!mem.guide.active || mem.guide.done) {
                mem.start_guide(user_request.clone());
            }
            mem.guide.waiting_for_change = false;
            mem.guide.baseline_thumb = None;
            mem.guide.pending_change_thumb = None;
        } else {
            mem.stop_guide();
        }
        (
            mem.turns().to_vec(),
            if mode == CaptureMode::Guide {
                Some(mem.guide.clone())
            } else {
                None
            },
        )
    };

    let existing = state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .snapshot()
        .annotations;

    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") = true;
    *state.last_error.lock().expect("last_error lock poisoned") = None;
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some(if is_auto_advance {
        "Guide: Bildschirmänderung erkannt — prüfe Schritt...".into()
    } else {
        "Bildschirm wird aufgenommen...".into()
    });
    emit_status(app, state);

    let capture_opts = match cfg.vision_speed {
        VisionSpeedProfile::Fast => CaptureOptions {
            max_width: 1280,
            jpeg_quality: 78,
            draw_coordinate_grid: cfg.send_coordinate_grid,
        },
        VisionSpeedProfile::Accurate => CaptureOptions {
            max_width: 1600,
            jpeg_quality: 86,
            draw_coordinate_grid: cfg.send_coordinate_grid,
        },
    };

    // In Guide mode (or when replacing existing drawings), keep stale annotations off-screen
    // while thinking so outdated arrows never flash back onto a new screen!
    let should_hide_overlay_until_reply =
        !existing.is_empty() && (mode == CaptureMode::Guide || is_auto_advance);

    if should_hide_overlay_until_reply {
        // Clear stale visuals immediately so the new screen stays clean while analyzing.
        let cleared = state
            .annotations
            .lock()
            .expect("annotations lock poisoned")
            .clear();
        state
            .hit_regions
            .lock()
            .expect("hit_regions lock poisoned")
            .clear();
        if let Some(overlay) = app.get_webview_window("overlay") {
            let _ = platform::sync_overlay_input_regions(&overlay, false, false, &[]);
        }
        emit_overlay(app, &cleared);
    }

    // Serialize screen capture with IPC/MCP captures and use instant DOM masking on Linux
    // instead of `ov.hide()` so Hyprland's `fadeLayersOut` never causes ~40% alpha ghosting.
    let (capture_result, masked_overlay) = {
        let _capture_guard = tokio::select! {
            biased;
            _ = &mut cancel_rx => {
                return Ok(finish_cancelled(app, state));
            }
            guard = state.capture_lock.lock() => guard,
        };

        if state.turn_generation.load(Ordering::SeqCst) != my_gen {
            return Ok(finish_cancelled(app, state));
        }

        #[cfg(target_os = "linux")]
        let masked_ov = if cfg.exclude_overlay_from_capture && !existing.is_empty() {
            emit_overlay_capture_mask(app, true);
            tokio::select! {
                biased;
                _ = &mut cancel_rx => {
                    emit_overlay_capture_mask(app, false);
                    return Ok(finish_cancelled(app, state));
                }
                _ = tokio::time::sleep(Duration::from_millis(65)) => {}
            }
            true
        } else {
            false
        };

        #[cfg(not(target_os = "linux"))]
        let masked_ov = false;

        let capture_handle =
            tokio::task::spawn_blocking(move || capture_primary_monitor(&capture_opts));
        let res = tokio::select! {
            biased;
            _ = &mut cancel_rx => {
                if masked_ov {
                    emit_overlay_capture_mask(app, false);
                }
                return Ok(finish_cancelled(app, state));
            }
            res = capture_handle => {
                res.map_err(|e| e.to_string())
                    .and_then(|inner| inner.map_err(|e| e.to_string()))
            }
        };
        (res, masked_ov)
    };

    let frame = match capture_result {
        Ok(f) => f,
        Err(err) => {
            if masked_overlay {
                emit_overlay_capture_mask(app, false);
            }
            if mode == CaptureMode::Guide {
                let mut mem = state.memory.lock().expect("memory lock poisoned");
                if mem.guide.active {
                    mem.guide.waiting_for_change = true;
                }
            }
            finish_with_error(app, state, err.clone());
            return Err(err);
        }
    };

    if state.turn_generation.load(Ordering::SeqCst) != my_gen {
        if masked_overlay {
            emit_overlay_capture_mask(app, false);
        }
        return Ok(finish_cancelled(app, state));
    }

    let model_hint = if cfg.llm_model.eq_ignore_ascii_case("auto") {
        "Vision LLM".to_string()
    } else {
        cfg.llm_model.clone()
    };
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = Some(if mode == CaptureMode::Guide {
        let step = guide_snapshot.as_ref().map(|g| g.current_step).unwrap_or(1);
        format!("Guide (Schritt {step}) analysiert mit {model_hint}...")
    } else {
        format!("Analysiere mit {model_hint}...")
    });
    emit_status(app, state);

    let ctx = PromptContext {
        mode,
        user_request: &user_request,
        current_annotations: &existing,
        memory_turns: &memory_turns,
        guide: guide_snapshot.as_ref(),
        has_grid: cfg.send_coordinate_grid,
        is_auto_advance,
    };

    let vision_result = tokio::select! {
        biased;
        _ = &mut cancel_rx => {
            if masked_overlay {
                emit_overlay_capture_mask(app, false);
            }
            return Ok(finish_cancelled(app, state));
        }
        res = llm::analyze_screen(&cfg, &frame, &ctx) => res,
    };

    *state
        .active_turn_cancel
        .lock()
        .expect("active_turn_cancel lock poisoned") = None;

    // Abort cleanly if clear_annotations / stop_guide / set_capture_mode / cancel_prompt
    // invalidated this turn while the model was running.
    if state.turn_generation.load(Ordering::SeqCst) != my_gen {
        if masked_overlay {
            emit_overlay_capture_mask(app, false);
        }
        return Ok(finish_cancelled(app, state));
    }

    match vision_result {
        Ok(res) => {
            let (guide_still_active, guide_paused) = {
                let mut mem = state.memory.lock().expect("memory lock poisoned");
                mem.record_turn(mode, &user_request, &res.batch);
                (mem.guide.active, mem.guide.paused)
            };

            let summary_status = res
                .batch
                .next_instruction
                .clone()
                .or_else(|| res.batch.summary.clone())
                .unwrap_or_else(|| format!("Annotiert von {}", res.model_used));
            *state
                .active_model
                .lock()
                .expect("active_model lock poisoned") = Some(res.model_used);
            *state
                .status_message
                .lock()
                .expect("status_message lock poisoned") = Some(summary_status);
            *state
                .capture_active
                .lock()
                .expect("capture_active lock poisoned") =
                mode == CaptureMode::Guide && guide_still_active && !guide_paused;

            if let Some(overlay) = app.get_webview_window("overlay") {
                platform::sync_window_to_focused_monitor(&overlay);
            }

            state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .set_surface_tone(frame.surface_tone);
            let snap = apply_annotation_batch_inner(app, state, res.batch);

            // Unmask overlay AFTER React has received the fresh batch so stale arrows never flash,
            // keeping `busy = true` until visibility is fully restored!
            if masked_overlay {
                tokio::time::sleep(Duration::from_millis(35)).await;
                emit_overlay_capture_mask(app, false);
            }

            *state.busy.lock().expect("busy lock poisoned") = false;
            emit_status(app, state);

            // Capture a post-render baseline thumbnail after 950 ms (once sw-draw / sw-handwrite
            // animations have finished) for flicker-free Guide auto-advance diffing.
            if mode == CaptureMode::Guide && guide_still_active {
                tokio::time::sleep(Duration::from_millis(950)).await;
                let still_valid = {
                    let same_gen = state.turn_generation.load(Ordering::SeqCst) == my_gen;
                    let busy = *state.busy.lock().expect("busy lock poisoned");
                    let cur_mode = *state
                        .capture_mode
                        .lock()
                        .expect("capture_mode lock poisoned");
                    let guide_active = state
                        .memory
                        .lock()
                        .expect("memory lock poisoned")
                        .guide
                        .active;
                    same_gen && !busy && cur_mode == CaptureMode::Guide && guide_active
                };
                if still_valid {
                    let excluded = state
                        .config
                        .lock()
                        .expect("config lock poisoned")
                        .excluded_apps
                        .clone();
                    let privacy_ok = matches!(
                        tokio::task::spawn_blocking(move || {
                            platform::detect_visible_excluded_app(&excluded)
                        })
                        .await,
                        Ok(Ok(None))
                    );
                    if privacy_ok {
                        if let Ok(Ok(thumb)) =
                            tokio::task::spawn_blocking(capture_luma_thumbnail).await
                        {
                            let same_gen = state.turn_generation.load(Ordering::SeqCst) == my_gen;
                            let busy = *state.busy.lock().expect("busy lock poisoned");
                            if same_gen && !busy {
                                let mut mem = state.memory.lock().expect("memory lock poisoned");
                                if mem.guide.active {
                                    mem.guide.baseline_thumb = Some(thumb);
                                    mem.guide.pending_change_thumb = None;
                                    mem.guide.waiting_for_change = true;
                                }
                            }
                        }
                    }
                }
            }

            Ok(snap)
        }
        Err(err) => {
            if masked_overlay {
                emit_overlay_capture_mask(app, false);
            }
            // If Guide was active, re-enable waiting so a transient error doesn't brick the loop.
            if mode == CaptureMode::Guide {
                let mut mem = state.memory.lock().expect("memory lock poisoned");
                if mem.guide.active {
                    mem.guide.waiting_for_change = true;
                }
            }
            let msg = err.to_string();
            finish_with_error(app, state, msg.clone());
            Err(msg)
        }
    }
}

/// Evaluates one background tick of the Guide pixel-diff auto-advance watcher.
/// Returns `true` when the screen changed significantly and has settled so the next step should run.
pub async fn poll_guide_screen_change(app: &AppHandle, state: &ManagedState) -> bool {
    const GUIDE_COOLDOWN: Duration = Duration::from_secs(2);
    const ROI_DIFF_THRESHOLD: f32 = 0.03;

    let gen_before = state.turn_generation.load(Ordering::SeqCst);

    let mode = *state
        .capture_mode
        .lock()
        .expect("capture_mode lock poisoned");
    let busy = *state.busy.lock().expect("busy lock poisoned");
    if mode != CaptureMode::Guide || busy {
        return false;
    }

    let (diff_threshold, excluded_apps) = {
        let cfg = state.config.lock().expect("config lock poisoned");
        (
            cfg.diff_threshold.clamp(0.015, 0.25),
            cfg.excluded_apps.clone(),
        )
    };

    let (baseline, target_roi) = {
        let mem = state.memory.lock().expect("memory lock poisoned");
        if !mem.guide.active || mem.guide.paused || !mem.guide.waiting_for_change {
            return false;
        }
        if let Some(last_at) = mem.guide.last_advance_at {
            if last_at.elapsed() < GUIDE_COOLDOWN {
                return false;
            }
        }
        (mem.guide.baseline_thumb.clone(), mem.guide.target_roi)
    };

    let privacy_res =
        tokio::task::spawn_blocking(move || platform::detect_visible_excluded_app(&excluded_apps))
            .await;
    let privacy_error = match privacy_res {
        Ok(Ok(None)) => None,
        Ok(Ok(Some(app_name))) => Some(format!(
            "Screenshot blockiert: Geschützte App sichtbar ({app_name})"
        )),
        Ok(Err(err_msg)) => Some(err_msg),
        Err(join_err) => Some(format!(
            "Screenshot blockiert: Fensterprüfung fehlgeschlagen ({join_err})"
        )),
    };
    if let Some(msg) = privacy_error {
        let changed = {
            let mut status = state
                .status_message
                .lock()
                .expect("status_message lock poisoned");
            if status.as_deref() != Some(msg.as_str()) {
                *status = Some(msg);
                true
            } else {
                false
            }
        };
        if changed {
            emit_status(app, state);
        }
        return false;
    }

    // If a previously blocked status banner was shown, clear it once the protected app is gone.
    let was_blocked = state
        .status_message
        .lock()
        .expect("status_message lock poisoned")
        .as_deref()
        .is_some_and(|s| s.starts_with("Screenshot blockiert:"));
    if was_blocked {
        let instr = state
            .memory
            .lock()
            .expect("memory lock poisoned")
            .guide
            .current_instruction
            .clone();
        let updated = {
            let mut status = state
                .status_message
                .lock()
                .expect("status_message lock poisoned");
            if status
                .as_deref()
                .is_some_and(|s| s.starts_with("Screenshot blockiert:"))
            {
                *status = instr;
                true
            } else {
                false
            }
        };
        if updated {
            emit_status(app, state);
        }
    }

    let Ok(Ok(current)) = tokio::task::spawn_blocking(capture_luma_thumbnail).await else {
        return false;
    };

    if state.turn_generation.load(Ordering::SeqCst) != gen_before
        || *state.busy.lock().expect("busy lock poisoned")
    {
        return false;
    }

    // Lazy baseline recovery: if the post-render 950ms baseline was skipped (e.g. due to a
    // transient error or excluded app), capture it now so Guide never wedges permanently.
    let Some(baseline) = baseline else {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        if mem.guide.active
            && !mem.guide.paused
            && mem.guide.waiting_for_change
            && mem.guide.baseline_thumb.is_none()
        {
            mem.guide.baseline_thumb = Some(current);
            mem.guide.pending_change_thumb = None;
        }
        return false;
    };

    let global_diff = compute_frame_diff(&baseline, &current);
    let roi_diff = target_roi
        .map(|roi| compute_roi_diff(&baseline, &current, roi))
        .unwrap_or(0.0);

    let mut mem = state.memory.lock().expect("memory lock poisoned");
    if !mem.guide.active || mem.guide.paused || !mem.guide.waiting_for_change {
        return false;
    }

    if global_diff < diff_threshold && roi_diff < ROI_DIFF_THRESHOLD {
        mem.guide.pending_change_thumb = None;
        return false;
    }

    match mem.guide.pending_change_thumb.take() {
        None => {
            // First detection of change — wait one tick to let animations/scrolling settle.
            mem.guide.pending_change_thumb = Some(current);
            false
        }
        Some(prev) => {
            let settle_diff = compute_frame_diff(&prev, &current);
            let roi_settle = target_roi
                .map(|roi| compute_roi_diff(&prev, &current, roi))
                .unwrap_or(0.0);
            if settle_diff < 0.015 && roi_settle < 0.025 {
                // Screen changed and has now settled -> advance Guide!
                mem.guide.waiting_for_change = false;
                true
            } else {
                // Still animating/scrolling -> keep waiting.
                mem.guide.pending_change_thumb = Some(current);
                false
            }
        }
    }
}

fn finish_cancelled(app: &AppHandle, state: &ManagedState) -> OverlaySnapshot {
    *state
        .active_turn_cancel
        .lock()
        .expect("active_turn_cancel lock poisoned") = None;
    *state.busy.lock().expect("busy lock poisoned") = false;
    let mode = *state
        .capture_mode
        .lock()
        .expect("capture_mode lock poisoned");
    let (guide_active, guide_paused) = {
        let mut mem = state.memory.lock().expect("memory lock poisoned");
        if mode == CaptureMode::Guide && mem.guide.active {
            mem.guide.waiting_for_change = true;
        }
        (mem.guide.active, mem.guide.paused)
    };
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") =
        mode == CaptureMode::Guide && guide_active && !guide_paused;
    *state.last_error.lock().expect("last_error lock poisoned") = None;
    {
        let mut status = state
            .status_message
            .lock()
            .expect("status_message lock poisoned");
        if status.is_some() && status.as_deref() != Some("Guide beendet") {
            *status = Some("Abgebrochen".into());
        }
    }
    emit_status(app, state);
    state
        .annotations
        .lock()
        .expect("annotations lock poisoned")
        .snapshot()
}

fn finish_with_error(app: &AppHandle, state: &ManagedState, message: String) {
    *state
        .active_turn_cancel
        .lock()
        .expect("active_turn_cancel lock poisoned") = None;
    *state.busy.lock().expect("busy lock poisoned") = false;
    let mode = *state
        .capture_mode
        .lock()
        .expect("capture_mode lock poisoned");
    let (guide_active, guide_paused) = {
        let mem = state.memory.lock().expect("memory lock poisoned");
        (mem.guide.active, mem.guide.paused)
    };
    *state
        .capture_active
        .lock()
        .expect("capture_active lock poisoned") =
        mode == CaptureMode::Guide && guide_active && !guide_paused;
    *state
        .status_message
        .lock()
        .expect("status_message lock poisoned") = None;
    *state.last_error.lock().expect("last_error lock poisoned") = Some(message);
    emit_status(app, state);
}
