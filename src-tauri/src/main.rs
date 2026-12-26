#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use overmark_lib::platform::ipc_control::{
    handle_cli_or_single_instance, is_click_notify_flag, notify_click_fire_and_forget, CliAction,
};

fn main() {
    if std::env::args().skip(1).any(|a| is_click_notify_flag(&a)) {
        notify_click_fire_and_forget();
        std::process::exit(0);
    }

    match handle_cli_or_single_instance() {
        CliAction::Exit(code) => std::process::exit(code),
        CliAction::StartDaemon { open_settings } => {
            overmark_lib::run_with_options(open_settings);
        }
    }
}
