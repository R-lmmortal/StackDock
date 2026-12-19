use super::*;
const GRADLE_INIT_SCRIPT: &str = include_str!("../gradle_run.init.gradle");

/// Writes the Gradle init script into StackDock's own data directory (never the user's project).
pub(super) fn ensure_gradle_init_script(support_dir: &Path) -> AppResult<PathBuf> {
    let path = support_dir.join("gradle-run.init.gradle");
    if fs::read_to_string(&path).ok().as_deref() != Some(GRADLE_INIT_SCRIPT) {
        fs::create_dir_all(support_dir)
            .and_then(|_| fs::write(&path, GRADLE_INIT_SCRIPT))
            .map_err(|e| {
                AppError::Internal(crate::tf!(
                    "写入 Gradle 初始化脚本失败：{e}",
                    "Failed to write Gradle init script: {e}"
                ))
            })?;
    }
    Ok(path)
}

/// Where Gradle writes the command that runs a service's application; see `gradle_run.init.gradle`.
pub(super) fn gradle_launch_script(support_dir: &Path, service_id: &str) -> PathBuf {
    let ext = if cfg!(windows) { "cmd" } else { "sh" };
    support_dir
        .join("gradle-launch")
        .join(format!("{service_id}.{ext}"))
}

pub(super) fn remove_gradle_launch_files(script: &Path) -> AppResult<()> {
    let mut args = script.as_os_str().to_owned();
    args.push(".args");
    for path in [script, Path::new(&args)] {
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(AppError::Internal(crate::tf!(
                    "清理旧的启动脚本失败（{}）：{e}",
                    "Failed to clean stale launch script ({}): {e}",
                    path.display()
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

/// True when the command runs an application task whose JVM is forked by Gradle.
pub(super) fn is_gradle_run_command(command: &str) -> bool {
    command.split_whitespace().any(|token| {
        matches!(
            token.rsplit(':').next(),
            Some("bootRun" | "bootTestRun" | "run")
        )
    })
}

/// An explicit choice in the user's command wins over ours.
pub(super) fn has_gradle_daemon_flag(command: &str) -> bool {
    command
        .split_whitespace()
        .any(|token| matches!(token, "--daemon" | "--no-daemon" | "--foreground"))
}

/// Splits a JVM argument string on whitespace, keeping quoted sections together.
pub(super) fn split_jvm_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            None => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}
