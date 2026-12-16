#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    stackdock_lib::console_ctrl::run_helper_if_requested();
    stackdock_lib::run();
}
