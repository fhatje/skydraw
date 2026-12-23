#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    if let Some(code) = overmark_lib::platform::ipc_control::handle_cli_or_single_instance() {
        std::process::exit(code);
    }

    #[cfg(not(target_os = "linux"))]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.iter().any(|a| a == "-h" || a == "--help") {
            println!(
                "Overmark — desktop screen annotation companion\n\
                 \n\
                 USAGE:\n\
                   overmark [OPTIONS]\n\
                 \n\
                 OPTIONS:\n\
                   --no-bar      Start overlay & tray with Prompt Bar hidden\n\
                   -h, --help    Show this help message\n\
                 \n\
                 NOTE:\n\
                   --mcp and socket CLI control flags are currently supported on Linux only."
            );
            std::process::exit(0);
        }
        if args.iter().any(|a| a == "--mcp") {
            eprintln!(
                "Overmark --mcp is currently only supported on Linux (requires the Unix domain socket daemon)."
            );
            std::process::exit(1);
        }
    }

    let show_prompt_bar = !std::env::args().skip(1).any(|arg| arg == "--no-bar");
    overmark_lib::run_with_options(show_prompt_bar);
}
