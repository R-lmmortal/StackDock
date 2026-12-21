//! Python interpreter and project-local virtualenv lookup.

use super::*;

/// Locates a project-local Python virtual environment (`.venv` / `venv` / `.conda`) under
/// `working_dir` first, then `root_dir`.
pub fn find_local_python_venv(working_dir: &Path, root_dir: &Path) -> Option<PathBuf> {
    let mut roots = vec![working_dir];
    if root_dir != working_dir {
        roots.push(root_dir);
    }
    for base in roots {
        for name in [".venv", "venv", ".conda"] {
            let candidate = base.join(name);
            if python_executable_in_dir(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn python_executable_in_dir(home: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = [
        home.join("Scripts").join("python.exe"),
        home.join("python.exe"),
        home.join("bin").join("python.exe"),
    ];
    #[cfg(not(windows))]
    let candidates = [
        home.join("bin").join("python3"),
        home.join("bin").join("python"),
        home.join("python3"),
        home.join("python"),
    ];
    candidates.into_iter().find(|p| {
        if !p.is_file() {
            return false;
        }
        #[cfg(windows)]
        {
            // Skip Microsoft Store zero-byte execution alias that launches Store instead of Python.
            let lower = p.to_string_lossy().to_ascii_lowercase();
            if lower.contains(r"\microsoft\windowsapps\") {
                return false;
            }
        }
        #[cfg(target_os = "macos")]
        {
            // Skip Apple's `/usr/bin/python3` shim when Xcode Command Line Tools are not installed,
            // otherwise executing it triggers an interactive GUI install prompt.
            if (p == Path::new("/usr/bin/python3") || p == Path::new("/usr/bin/python"))
                && !Path::new("/Library/Developer/CommandLineTools/usr/bin/python3").is_file()
                && !Path::new("/Applications/Xcode.app/Contents/Developer/usr/bin/python3")
                    .is_file()
            {
                return false;
            }
        }
        true
    })
}

pub(super) fn detect_python_flavor(home_path: &Path) -> Option<&'static str> {
    let lower = home_path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("uv") {
        Some("uv")
    } else if lower.contains("conda") || lower.contains("mamba") {
        Some("Conda")
    } else if lower.contains("pyenv") {
        Some("pyenv")
    } else if lower.contains("/homebrew/") || lower.contains("/cellar/") {
        Some("Homebrew")
    } else if home_path.join("pyvenv.cfg").is_file() {
        Some("venv")
    } else {
        None
    }
}
