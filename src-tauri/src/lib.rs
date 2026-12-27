pub mod annotations;
pub mod capture;
pub mod commands;
pub mod config;
pub mod platform;

#[cfg(not(target_os = "linux"))]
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
    clear_annotations, dismiss_annotation, dismiss_click_target, get_config, get_overlay_snapshot,
    get_runtime_state, load_demo_scene, open_settings_window, quit_app, set_overlay_dragging,
    set_overlay_hit_regions, set_overlay_interactive, update_config, ManagedState,
};
use crate::config::load_config;

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let clear_item = MenuItem::with_id(app, "clear-overlay", "Clear Overlay", true, None::<&str>)?;
    let interact_item = MenuItem::with_id(
        app,
        "toggle-interact",
        "Toggle Interaction",
        true,
        None::<&str>,
    )?;
    let demo_ui = MenuItem::with_id(app, "demo-ui", "Demo: UI Walkthrough", true, None::<&str>)?;
    let demo_math = MenuItem::with_id(
        app,
        "demo-math",
        "Demo: Math Derivation",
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
            &clear_item,
            &interact_item,
            &sep1,
            &demo_ui,
            &demo_math,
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
            "demo-ui" => {
                let state = app.state::<ManagedState>();
                let _ = load_demo_scene(app.clone(), state, DemoScene::UiWalkthrough);
            }
            "demo-math" => {
                let state = app.state::<ManagedState>();
                let _ = load_demo_scene(app.clone(), state, DemoScene::PdfMathDerivation);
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
    // bind compositor shortcuts directly to `overmark --clear` and `overmark --toggle-interact`.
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
        (config.shortcut_clear_overlay, "clear-overlay"),
        (config.shortcut_toggle_interact, "toggle-interact"),
    ];

    for (accelerator, action) in shortcuts {
        let accel = accelerator.trim();
        if accel.is_empty() {
            continue;
        }
        let action_name = action.to_string();
        if let Err(err) = app
            .global_shortcut()
            .on_shortcut(accel, move |app, _shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                match action_name.as_str() {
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
            })
        {
            eprintln!("overmark: failed to register global shortcut '{accel}' ({action}): {err}");
        }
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

#[cfg(unix)]
fn spawn_unix_signal_handler(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};

        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => Some(s),
            Err(err) => {
                eprintln!("overmark: failed to register SIGTERM handler: {err}");
                None
            }
        };
        let mut sigint = match signal(SignalKind::interrupt()) {
            Ok(s) => Some(s),
            Err(err) => {
                eprintln!("overmark: failed to register SIGINT handler: {err}");
                None
            }
        };

        let term_fut = async {
            match sigterm.as_mut() {
                Some(s) => s.recv().await,
                None => std::future::pending().await,
            }
        };
        let int_fut = async {
            match sigint.as_mut() {
                Some(s) => s.recv().await,
                None => std::future::pending().await,
            }
        };

        tokio::select! {
            _ = term_fut => {},
            _ = int_fut => {},
        }

        let _ = tokio::task::spawn_blocking(|| {
            platform::cleanup_click_to_dismiss_monitor();
            platform::ipc_control::cleanup_ipc();
        })
        .await;
        app.exit(0);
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
    run_with_options(false);
}

pub fn run_with_options(open_settings: bool) {
    #[cfg(target_os = "linux")]
    silence_appindicator_deprecation_warning();

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let cfg = load_config(app.handle());
            let exclude_from_capture = cfg.exclude_overlay_from_capture;
            let initial_ws = platform::active_workspace_id();
            let state = ManagedState::new(cfg);
            if let Some(ws) = initial_ws {
                state
                    .annotations
                    .lock()
                    .expect("annotations lock poisoned")
                    .set_active_workspace(Some(ws));
            }
            app.manage(state);

            if let Some(overlay) = app.get_webview_window("overlay") {
                platform::configure_overlay_window(&overlay, exclude_from_capture);
                // On macOS, `configure_overlay_window` performs the full
                // `level(25) -> set_size -> set_position -> show -> set_position -> click_through`
                // sequence on one main-thread turn so `show()` never races ahead of window setup.
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = overlay.show();
                    let _ = platform::sync_overlay_input_regions(&overlay, false, false, &[]);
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
                if open_settings {
                    let _ = settings.show();
                    let _ = settings.set_focus();
                }
            }

            setup_tray(app)?;
            setup_shortcuts(app);
            platform::cleanup_stale_hyprland_click_binds();
            #[cfg(unix)]
            spawn_unix_signal_handler(app.handle().clone());
            platform::ipc_control::spawn_ipc_server(app.handle().clone());
            platform::start_workspace_watcher(app.handle().clone());
            #[cfg(not(target_os = "linux"))]
            spawn_overlay_hit_tester(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_overlay_snapshot,
            get_runtime_state,
            get_config,
            update_config,
            load_demo_scene,
            clear_annotations,
            dismiss_annotation,
            dismiss_click_target,
            set_overlay_interactive,
            set_overlay_hit_regions,
            set_overlay_dragging,
            open_settings_window,
            quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Overmark")
        .run(|_app, event| {
            if matches!(event, RunEvent::Exit) {
                platform::cleanup_click_to_dismiss_monitor();
                platform::ipc_control::cleanup_ipc();
            }
        });
}
