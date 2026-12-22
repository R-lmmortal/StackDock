use super::{run_hidden_command, ToolchainUpsertIn};
use std::env;
use std::path::{Path, PathBuf};

const ADB: &str = if cfg!(windows) { "adb.exe" } else { "adb" };

fn has_adb(dir: &Path) -> bool {
    let Ok(meta) = dir.join(ADB).metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

/// Accept an SDK, its platform-tools directory, or an individual executable.
pub(crate) fn bin_dir(input: &Path) -> Option<PathBuf> {
    if !input.is_absolute() {
        return None;
    }
    let dir = if input.file_name()? == ADB && input.is_file() {
        input.parent()?
    } else {
        input
    };
    if has_adb(dir) {
        return Some(dir.to_path_buf());
    }
    let tools = dir.join("platform-tools");
    has_adb(&tools).then_some(tools)
}

/// Launch only checks files. Version processes are reserved for explicit scans.
pub(crate) fn candidates() -> impl Iterator<Item = PathBuf> {
    let mut roots: Vec<_> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect();
    #[cfg(windows)]
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("Android/Sdk"));
    }
    if let Some(user) = directories::UserDirs::new() {
        let home = user.home_dir();
        #[cfg(target_os = "macos")]
        roots.push(home.join("Library/Android/sdk"));
        #[cfg(windows)]
        roots.push(home.join("AppData/Local/Android/Sdk"));
        roots.push(home.join("Android/Sdk"));
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<_> = env::split_paths(&path).collect();
    roots.into_iter().filter_map(|p| bin_dir(&p)).chain(
        dirs.into_iter()
            .filter(|dir| dir.is_absolute() && has_adb(dir)),
    )
}

pub(super) fn probe(input: &Path) -> Option<ToolchainUpsertIn> {
    let bin = bin_dir(input)?;
    let output = run_hidden_command(&bin.join(ADB), &["version"])?;
    let header = output
        .lines()
        .find_map(|s| s.strip_prefix("Android Debug Bridge version "))?;
    let version = output
        .lines()
        .find_map(|s| s.strip_prefix("Version "))
        .unwrap_or(header)
        .trim();
    if version.is_empty() {
        return None;
    }
    Some(ToolchainUpsertIn {
        id: None,
        kind: "adb".into(),
        name: "Android Debug Bridge".into(),
        version: version.into(),
        home_path: bin.to_string_lossy().into_owned(),
        is_default: None,
    })
}
