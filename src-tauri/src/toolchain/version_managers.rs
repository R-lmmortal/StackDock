//! Versions installed by version managers (vfox, nvm, fnm, Volta, mise, asdf, SDKMAN!, jabba).
//!
//! The environment only ever shows the version that is active, so their install directories are
//! listed directly. Locations are the same on every platform unless a manager says otherwise, and
//! directories that do not exist are simply skipped.

use super::*;

pub(super) struct ManagerEnv<'a> {
    pub home: Option<&'a Path>,
    pub var: &'a dyn Fn(&str) -> Option<PathBuf>,
    pub system_conda_roots: &'a [&'a str],
}

impl ManagerEnv<'_> {
    /// Possible data directories of one manager: its own variable first, then the defaults.
    fn roots(&self, var: &str, in_home: &[&str], in_app_data: &[&str]) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = (self.var)(var).into_iter().collect();
        roots.extend(
            self.home
                .iter()
                .flat_map(|h| in_home.iter().map(|d| h.join(d))),
        );
        for base in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(base) = (self.var)(base) {
                roots.extend(in_app_data.iter().map(|d| base.join(d)));
            }
        }
        roots
    }
}

/// Install directories of every managed version that may hold a toolchain of `kind`.
pub(super) fn managed_candidates(kind: &str, env: &ManagerEnv) -> Vec<PathBuf> {
    let mut out = vfox_runtimes(env);

    let (mise, asdf) = match kind {
        "jdk" => ("java", "java"),
        "node" => ("node", "nodejs"),
        "go" => ("go", "golang"),
        other => (other, other),
    };
    for root in env.roots("MISE_DATA_DIR", &[".local/share/mise"], &["mise"]) {
        out.extend(versions(&root.join("installs").join(mise)));
    }
    for root in env.roots("ASDF_DATA_DIR", &[".asdf"], &[]) {
        for version in versions(&root.join("installs").join(asdf)) {
            // The Go plugin nests the SDK one level deeper.
            out.push(if kind == "go" {
                version.join("go")
            } else {
                version
            });
        }
    }
    if matches!(kind, "jdk" | "maven" | "gradle") {
        for root in env.roots("SDKMAN_DIR", &[".sdkman"], &[]) {
            out.extend(versions(&root.join("candidates").join(mise)));
        }
    }
    match kind {
        "jdk" => {
            for root in env.roots("JABBA_HOME", &[".jabba"], &[]) {
                out.extend(versions(&root.join("jdk")));
            }
        }
        "node" => out.extend(node_versions(env)),
        "python" => {
            for root in env.roots(
                "UV_PYTHON_INSTALL_DIR",
                &[".local/share/uv/python"],
                &["uv/python"],
            ) {
                out.extend(versions(&root));
            }
            out.extend(conda::conda_candidates(env));
        }
        _ => {}
    }
    out
}

fn node_versions(env: &ManagerEnv) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in env.roots("NVM_DIR", &[".nvm", ".config/nvm"], &[]) {
        out.extend(versions(&root.join("versions/node")));
    }
    // nvm-windows keeps versions next to its executable unless settings.txt names another root.
    for root in env.roots("NVM_HOME", &[], &["nvm"]) {
        let moved = read_setting(&root.join("settings.txt"), "root");
        out.extend(versions(&root));
        out.extend(moved.iter().flat_map(|dir| versions(dir)));
    }
    for root in env.roots("VOLTA_HOME", &[".volta"], &["Volta"]) {
        out.extend(versions(&root.join("tools/image/node")));
    }
    let fnm_home = [
        ".local/share/fnm",
        ".fnm",
        "Library/Application Support/fnm",
    ];
    for root in env.roots("FNM_DIR", &fnm_home, &["fnm"]) {
        for version in versions(&root.join("node-versions")) {
            out.push(version.join("installation"));
        }
    }
    out
}

/// vfox unpacks to `<installs>/<sdk>/v-<version>/<name>-<version>`. The SDK directory carries the
/// plugin's local name, which users can choose, so all of them are listed and probing sorts it out.
fn vfox_runtimes(env: &ManagerEnv) -> Vec<PathBuf> {
    let mut installs = Vec::new();
    for root in env.roots("VFOX_HOME", &[".version-fox", ".vfox"], &[]) {
        if let Some(sdk_path) = read_setting(&root.join("config.yaml"), "sdkPath") {
            // vfox 1.0.2 to 1.0.7 put an extra `cache` level below a custom path.
            installs.push(sdk_path.join("cache"));
            installs.push(sdk_path);
        }
        installs.push(root.join("cache"));
    }
    installs
        .iter()
        .flat_map(|dir| versions(dir))
        .flat_map(|sdk| versions(&sdk))
        .filter(|dir| {
            let name = dir.file_name().unwrap_or_default();
            name.to_string_lossy().starts_with("v-")
        })
        .flat_map(|version| versions(&version))
        .collect()
}

/// Subdirectories in name order, links last: aliases such as `current` or `21` must not hide the
/// real directory they point to.
pub(super) fn versions(parent: &Path) -> Vec<PathBuf> {
    // Rebuilt from components so saved paths never mix `/` and `\` on Windows.
    let parent: PathBuf = parent.components().collect();
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut dirs: Vec<(bool, PathBuf)> = entries
        .flatten()
        .map(|e| (e.file_type().is_ok_and(|t| t.is_symlink()), e.path()))
        .filter(|(_, path)| path.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter().map(|(_, path)| path).collect()
}

/// Reads an absolute path from a `key: value` line, as in vfox's YAML and nvm-windows' settings.
fn read_setting(file: &Path, key: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(':'))?;
    let value = value.split(" #").next().unwrap_or_default().trim();
    let path = match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        Some(quoted) => PathBuf::from(quoted.replace(r"\\", r"\")),
        None => PathBuf::from(value.trim_matches('\'')),
    };
    path.is_absolute().then_some(path)
}
