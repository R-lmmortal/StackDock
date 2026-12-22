#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    stackdock_lib::console_ctrl::run_helper_if_requested();
    #[cfg(target_os = "macos")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--script-host")) {
        match stackdock_lib::process::retained::run_host() {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("Script host: {e}");
                std::process::exit(1);
            }
        }
    }
    stackdock_lib::run();
}
