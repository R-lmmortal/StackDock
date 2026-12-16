//! Delivers Ctrl+C to the hidden console owned by a managed service process tree.
//!
//! A process can only signal the console it is attached to, and attaching is process-wide state,
//! so the work is done by a short-lived copy of our own executable instead of the GUI process.

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use windows_sys::Win32::System::Console::{
    AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler, CTRL_C_EVENT,
};

const HELPER_PID_ENV: &str = "STACKDOCK_INTERNAL_CTRL_C_PID";
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Must be called first in `main`. When this process was launched as the Ctrl+C helper,
/// sends the signal and exits; otherwise returns immediately.
pub fn run_helper_if_requested() {
    let Ok(raw) = std::env::var(HELPER_PID_ENV) else {
        return;
    };
    let sent = raw.parse().map(signal_console_of).unwrap_or(false);
    std::process::exit(if sent { 0 } else { 1 });
}

/// Signals every process sharing a console with `pid`, blocking until the signal is sent.
/// Returns `false` when it could not be sent, so waiting for a clean exit is pointless.
pub fn send_ctrl_c(pid: u32) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = Command::new(exe);
    // Under `cargo test` the current executable is the libtest harness, which has no `main` of ours.
    #[cfg(test)]
    cmd.args(["--exact", "console_ctrl::tests::ctrl_c_helper_entry"]);
    cmd.env(HELPER_PID_ENV, pid.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// "Ignore Ctrl+C" is inherited by child processes. Clears it so managed services can receive
/// the signal even when StackDock itself was launched from a process that ignores it.
pub fn allow_ctrl_c_in_children() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        SetConsoleCtrlHandler(None, 0);
    });
}

fn signal_console_of(pid: u32) -> bool {
    unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return false;
        }
        // The helper is attached too; ignore our own signal so we can report success.
        SetConsoleCtrlHandler(None, 1);
        // Group 0 = every process attached to this console.
        GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0
    }
}

#[cfg(test)]
mod tests {
    /// Entry point used by `send_ctrl_c` under `cargo test`; a no-op in a normal test run.
    #[test]
    fn ctrl_c_helper_entry() {
        super::run_helper_if_requested();
    }
}
