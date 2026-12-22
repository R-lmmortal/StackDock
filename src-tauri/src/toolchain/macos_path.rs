//! Restoring the login-shell `PATH` for a macOS app launched from Finder or the Dock.

use super::*;

/// Hydrates the process `PATH` when StackDock is launched as a macOS `.app` bundle from Finder/Dock,
/// where launchd provides only `/usr/bin:/bin:/usr/sbin:/sbin`.
/// Must be called early during startup before spawning background worker threads.
#[cfg(target_os = "macos")]
pub fn hydrate_macos_login_path() {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut push_unique = |dir: PathBuf| {
        if !dir.as_os_str().is_empty() && dir.is_dir() && seen.insert(dir.clone()) {
            dirs.push(dir);
        }
    };

    if let Some(existing) = env::var_os("PATH") {
        for dir in env::split_paths(&existing) {
            push_unique(dir);
        }
    }

    // Read login-shell PATH non-interactively so `.zprofile` / `.bash_profile` / `/etc/paths.d`
    // take effect without risking interactive-prompt hangs.
    let shell = env::var("SHELL")
        .ok()
        .filter(|s| !s.trim().is_empty() && Path::new(s).is_file())
        .unwrap_or_else(|| "/bin/zsh".to_string());
    if let Some(raw_path) =
        run_hidden_command(Path::new(&shell), &["-l", "-c", "printf '%s' \"$PATH\""])
    {
        let trimmed = raw_path.trim();
        if !trimmed.is_empty() {
            for dir in env::split_paths(trimmed) {
                push_unique(dir);
            }
        }
    }

    for sys_dir in [
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/usr/local/bin",
        "/usr/local/sbin",
        "/usr/local/go/bin",
    ] {
        push_unique(PathBuf::from(sys_dir));
    }

    if let Some(user_dirs) = directories::UserDirs::new() {
        let home = user_dirs.home_dir();
        for rel in [
            "Library/pnpm",
            ".local/bin",
            ".cargo/bin",
            "go/bin",
            ".bun/bin",
            ".volta/bin",
            ".pyenv/shims",
            ".asdf/shims",
            ".local/share/mise/shims",
            ".sdkman/candidates/java/current/bin",
            ".sdkman/candidates/maven/current/bin",
            ".sdkman/candidates/gradle/current/bin",
        ] {
            push_unique(home.join(rel));
        }
    }

    if let Ok(joined) = env::join_paths(&dirs) {
        env::set_var("PATH", joined);
    }
}
