pub mod annotations;
pub mod capture;
pub mod commands;
pub mod config;
pub mod llm;
pub mod platform;

use std::time::Duration;

use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    Manager, RunEvent, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::annotations::DemoScene;
use crate::commands::{
    advance_guide_step, apply_annotation_batch, cancel_prompt, clear_annotations,
    discover_local_models, dismiss_annotation, emit_overlay, emit_status, get_config,
    get_overlay_snapshot, get_runtime_state, load_demo_scene, nudge_prompt_bar,
    open_settings_window, poll_guide_screen_change, quit_app, run_vision_turn, select_model,
    set_capture_mode, set_overlay_dragging, set_overlay_hit_regions, set_overlay_interactive,
    stop_guide, submit_prompt, toggle_guide_pause, toggle_prompt_bar, update_config, ManagedState,
};
use crate::config::load_config;

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_bar = MenuItem::with_id(
        app,
        "toggle-bar",
        "Show / Hide Prompt Bar",
        true,
        None::<&str>,
    )?;
    let demo_ui = MenuItem::with_id(
        app,
        "demo-ui",
        "Demo: UI Arrow Walkthrough",
        true,
        None::<&str>,
    )?;
    let demo_math = MenuItem::with_id(
        app,
        "demo-math",
        "Demo: PDF Math Derivation",
        true,
        None::<&str>,
    )?;
    let clear_item = MenuItem::with_id(
        app,
        "clear-overlay",
        "Clear Screen Overlay",
        true,
        None::<&str>,
    )?;
    let interact_item = MenuItem::with_id(
        app,
        "toggle-interact",
        "Toggle Overlay Interaction",
        true,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(app, "open-settings", "Settings...", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Overmark", true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_bar,
            &sep1,
            &demo_ui,
            &demo_math,
            &clear_item,
            &interact_item,
            &sep2,
            &settings_item,
            &quit_item,
        ],
    )?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    TrayIconBuilder::with_id("overmark-tray")
        .icon(icon)
        .tooltip("Overmark")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle-bar" => {
                let _ = toggle_prompt_bar(app.clone());
            }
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
            }
            "clear-overlay" => {
                let state = app.state::<ManagedState>();
                let _ = clear_annotations(app.clone(), state);
            }
            "toggle-interact" => {
                let state = app.state::<ManagedState>();
                let next = !state
                    .annotations
                    .lock()
                    .expect("annotations lock poisoned")
                    .is_interactive();
                let _ = set_overlay_interactive(app.clone(), state, next);
            }
            "open-settings" => {
                let _ = open_settings_window(app.clone());
            }
            "quit" => {
                quit_app(app.clone());
            }
            _ => {}
        })
        .build(app)?;

    Ok(())
}

fn setup_shortcuts(app: &tauri::App) {
    // Global X11 key grabs do not apply to native Wayland compositors; Linux Wayland users
    // bind compositor shortcuts directly to `overmark --toggle-bar` / `--clear` / `--toggle-interact`.
    if platform::is_wayland_session() {
        return;
    }

    let config = app
        .state::<ManagedState>()
        .config
        .lock()
        .expect("config lock poisoned")
        .clone();

    let shortcuts = [
        (config.shortcut_toggle_bar, "toggle-bar"),
        (config.shortcut_clear_overlay, "clear-overlay"),
        (config.shortcut_toggle_interact, "toggle-interact"),
    ];

    for (accelerator, action) in shortcuts {
        let action_name = action.to_string();
        let _ = app.global_shortcut().on_shortcut(
            accelerator.as_str(),
            move |app, _shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                match action_name.as_str() {
                    "toggle-bar" => {
                        let _ = toggle_prompt_bar(app.clone());
                    }
                    "clear-overlay" => {
                        let state = app.state::<ManagedState>();
                        let _ = clear_annotations(app.clone(), state);
                    }
                    "toggle-interact" => {
                        let state = app.state::<ManagedState>();
                        let next = !state
                            .annotations
                            .lock()
                            .expect("annotations lock poisoned")
                            .is_interactive();
                        let _ = set_overlay_interactive(app.clone(), state, next);
                    }
                    _ => {}
                }
            },
        );
    }
}

/// Lightweight 40ms cursor hit-tester for macOS & Windows so floating lightboard notes and arrow
/// labels become immediately draggable on hover while the rest of the screen remains click-through.
/// On Linux (Wayland & X11), exact per-widget `cairo::Region` input shapes handle this natively.
#[cfg(not(target_os = "linux"))]
fn spawn_overlay_hit_tester(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(40));
        loop {
            interval.tick().await;

            let Some(overlay) = app.get_webview_window("overlay") else {
                continue;
            };
            let state = app.state::<ManagedState>();

            let manual_interactive = state
                .annotations
                .lock()
                .expect("annotations lock poisoned")
                .is_interactive();
            let dragging = *state
                .overlay_dragging
                .lock()
                .expect("overlay_dragging lock poisoned");

            let should_ignore = if manual_interactive || dragging {
                false
            } else {
                let regions = state
                    .hit_regions
                    .lock()
                    .expect("hit_regions lock poisoned")
                    .clone();
                if regions.is_empty() {
                    true
                } else {
                    match (
                        overlay.cursor_position(),
                        overlay.outer_position(),
                        overlay.scale_factor(),
                    ) {
                        (Ok(cursor), Ok(win_pos), Ok(scale)) if scale > 0.0 => {
                            let rel_x = (cursor.x - f64::from(win_pos.x)) / scale;
                            let rel_y = (cursor.y - f64::from(win_pos.y)) / scale;
                            !regions
                                .iter()
                                .any(|r| r.contains_with_pad(rel_x, rel_y, 6.0))
                        }
                        _ => true,
                    }
                }
            };

            let mut last = state
                .last_ignore_cursor
                .lock()
                .expect("last_ignore_cursor lock poisoned");
            if *last != should_ignore
                && platform::set_overlay_click_through(&overlay, !should_ignore).is_ok()
            {
                *last = should_ignore;
            }
        }
    });
}

/// Background pixel-diff watcher for active Guide walkthroughs.
/// Zero overhead in Ask mode; when Guide is waiting for the user to finish a step,
/// detects settled screen changes and automatically advances to the next step.
fn spawn_guide_watcher(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let interval_ms = app
                .state::<ManagedState>()
                .config
                .lock()
                .expect("config lock poisoned")
                .watch_interval_ms
                .clamp(500, 3000);
            tokio::time::sleep(Duration::from_millis(interval_ms)).await;

            let state = app.state::<ManagedState>();
            if poll_guide_screen_change(&app, &state).await {
                let _ = run_vision_turn(
                    &app,
                    &state,
                    "Automatische Prüfung nach Bildschirmänderung: Falls der Schritt erledigt ist, zeige den nächsten Schritt.".into(),
                    true,
                )
                .await;
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn silence_appindicator_deprecation_warning() {
    let _ = glib::log_set_handler(
        Some("libayatana-appindicator"),
        glib::LogLevels::LEVEL_WARNING,
        false,
        false,
        |_domain, _level, _msg| {},
    );
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_options(true);
}

pub fn run_with_options(show_prompt_bar: bool) {
    #[cfg(target_os = "linux")]
    silence_appindicator_deprecation_warning();

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            crate::llm::codex::cleanup_orphaned_staging_dirs();
            let cfg = load_config(app.handle());
            let exclude_from_capture = cfg.exclude_overlay_from_capture;
            app.manage(ManagedState::new(cfg));

            if let Some(overlay) = app.get_webview_window("overlay") {
                platform::configure_overlay_window(&overlay, exclude_from_capture);
                let _ = overlay.show();
                let _ = platform::sync_overlay_input_regions(&overlay, false, false, &[]);
            }
            if let Some(bar) = app.get_webview_window("prompt-bar") {
                platform::configure_prompt_bar_window(&bar, exclude_from_capture);
                if show_prompt_bar {
                    let _ = bar.show();
                }
            }
            if let Some(settings) = app.get_webview_window("settings") {
                let settings_clone = settings.clone();
                settings.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = settings_clone.hide();
                    }
                });
            }

            setup_tray(app)?;
            setup_shortcuts(app);
            spawn_guide_watcher(app.handle().clone());
            #[cfg(target_os = "linux")]
            platform::ipc_control::spawn_ipc_server(app.handle().clone());
            #[cfg(not(target_os = "linux"))]
            spawn_overlay_hit_tester(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_overlay_snapshot,
            get_runtime_state,
            apply_annotation_batch,
            load_demo_scene,
            dismiss_annotation,
            clear_annotations,
            set_overlay_interactive,
            set_overlay_hit_regions,
            set_overlay_dragging,
            nudge_prompt_bar,
            set_capture_mode,
            get_config,
            update_config,
            select_model,
            discover_local_models,
            open_settings_window,
            quit_app,
            toggle_prompt_bar,
            submit_prompt,
            cancel_prompt,
            advance_guide_step,
            toggle_guide_pause,
            stop_guide,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Overmark")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                if let Some(state) = app.try_state::<ManagedState>() {
                    state.invalidate_active_turn();
                }
                #[cfg(target_os = "linux")]
                platform::ipc_control::cleanup_socket();
                crate::llm::codex::cleanup_orphaned_staging_dirs();
            }
        });
}
