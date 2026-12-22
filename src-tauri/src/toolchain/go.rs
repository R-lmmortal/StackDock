//! Go SDK lookup.

use super::*;

/// `<home>/bin/go`. Shim directories (scoop, asdf, goenv) have no `bin/` and are rejected here.
pub(super) fn go_executable_in_dir(home: &Path) -> Option<PathBuf> {
    let exe = home
        .join("bin")
        .join(if cfg!(windows) { "go.exe" } else { "go" });
    exe.is_file().then_some(exe)
}

pub(super) fn read_go_version_file(home: &Path) -> Option<String> {
    let raw = fs::read_to_string(home.join("VERSION")).ok()?;
    parse_go_version_output(raw.lines().next()?)
}

/// `GOROOT` for a registered SDK. A stale system-wide `GOROOT` would otherwise make the selected
/// `go` binary use another release's compiler. Returns `None` when `home` is not a full SDK tree
/// (e.g. a prefix that only links `bin/go`), so Go can locate its own root.
pub fn go_root_env(home: &Path) -> Option<String> {
    home.join("src")
        .join("runtime")
        .is_dir()
        .then(|| home.to_string_lossy().into_owned())
}
