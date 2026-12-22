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

/// Directories to put on PATH so that `home`'s interpreter and its scripts are found first.
pub fn python_path_dirs(home: &Path) -> Vec<PathBuf> {
    if is_conda_env(home) {
        return conda::conda_path_dirs(home);
    }
    let scripts = home.join("Scripts");
    let bin = if cfg!(windows) && scripts.is_dir() {
        scripts
    } else {
        home.join("bin")
    };
    [bin, home.to_path_buf()]
        .into_iter()
        .filter(|dir| dir.is_dir())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonHome {
    pub home: PathBuf,
    pub label: String,
    /// Picked for this service or project, so falling back to another interpreter is a mistake.
    pub chosen: bool,
    pub is_venv: bool,
}

/// A command using a specific interpreter bypasses PATH. Keep the path as written:
/// resolving symlinks can turn an environment's Python into its base interpreter.
pub(crate) fn explicit_python_home(command: &str) -> Option<PythonHome> {
    #[cfg(not(unix))]
    {
        let _ = command;
        None
    }
    #[cfg(unix)]
    {
        let mut words = shlex::Shlex::new(command);
        let first = words.next()?;
        let exe = PathBuf::from(if first == "exec" {
            words.next()?
        } else {
            first
        });
        let suffix = exe.file_name()?.to_str()?.strip_prefix("python")?;
        if !exe.is_absolute()
            || (!suffix.is_empty()
                && !suffix
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit())))
            || !exe.is_file()
        {
            return None;
        }
        let bin = exe.parent()?;
        let home = bin.parent()?;
        if !bin.ends_with("bin") {
            return None;
        }
        let conda = conda_env_name(home);
        if conda.is_none() && !home.join("pyvenv.cfg").is_file() {
            return None;
        }
        Some(PythonHome {
            home: home.into(),
            chosen: false, // The exact executable was checked above.
            is_venv: conda.is_none(),
            label: match conda {
                Some(name) => format!("Python (Conda: {name})"),
                None => format!("Python ({})", home.file_name()?.to_string_lossy()),
            },
        })
    }
}

/// For commands without an explicit environment: `service.runtime_id` > virtual environment inside
/// the project > project default > global default. The defaults stay available behind a virtual
/// environment because they often hold tools such as `uv` and `poetry`.
pub fn resolve_python_homes(
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> Vec<PythonHome> {
    python_homes_for_command(service, project, toolchains, &service.command)
}

pub(crate) fn python_homes_for_command(
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
    command: &str,
) -> Vec<PythonHome> {
    if let Some(home) = explicit_python_home(command) {
        return vec![home];
    }
    if service.kind != "python" {
        return Vec::new();
    }
    let resolved = resolve_runtime("python", service, project, toolchains);
    let label = resolved.display_label().unwrap_or_default();
    let overridden = resolved.source == ResolutionSource::ServiceOverride;
    let chosen = overridden || resolved.source == ResolutionSource::ProjectDefault;
    let selected = resolved.toolchain.map(|tc| {
        // Collecting the components drops a trailing separator.
        let home: PathBuf = Path::new(tc.home_path.trim()).components().collect();
        PythonHome {
            is_venv: home.join("pyvenv.cfg").is_file(),
            home,
            label,
            chosen,
        }
    });
    let local = if overridden {
        None
    } else {
        find_local_python_venv(
            Path::new(&service.working_dir),
            Path::new(&service.root_dir),
        )
    };
    let local = local.map(|home| PythonHome {
        label: format!(
            "Python ({})",
            home.file_name().unwrap_or_default().to_string_lossy()
        ),
        is_venv: !is_conda_env(&home),
        home,
        chosen: false,
    });
    local.into_iter().chain(selected).collect()
}

pub(super) fn detect_python_flavor(home_path: &Path) -> Option<String> {
    if let Some(name) = conda_env_name(home_path) {
        return Some(format!("Conda: {name}"));
    }
    let lower = home_path.to_string_lossy().to_ascii_lowercase();
    let flavor = if lower.contains("uv") {
        Some("uv")
    } else if lower.contains("pyenv") {
        Some("pyenv")
    } else if lower.contains("/homebrew/") || lower.contains("/cellar/") {
        Some("Homebrew")
    } else if home_path.join("pyvenv.cfg").is_file() {
        Some("venv")
    } else {
        None
    };
    flavor.map(str::to_string)
}
