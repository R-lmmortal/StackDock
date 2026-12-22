#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "macos")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        if let Err(err) = stackdock_lib::mcp::stdio() {
            eprintln!("MCP: {err}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    stackdock_lib::console_ctrl::run_helper_if_requested();
    stackdock_lib::run();
}
