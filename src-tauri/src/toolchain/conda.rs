//! Conda environments (Miniconda, Anaconda, Miniforge, Mamba, Micromamba): finding them and
//! reproducing what `conda activate` does, without needing the `conda` command.

use std::collections::BTreeMap;

use super::version_managers::{versions, ManagerEnv};
use super::*;

const BASE_DIRS: [&str; 7] = [
    "miniconda3",
    "anaconda3",
    "miniforge3",
    "mambaforge",
    "micromamba",
    "miniconda",
    "anaconda",
];

/// Every conda environment, including the base ones, has a `conda-meta` directory.
pub fn is_conda_env(home: &Path) -> bool {
    home.join("conda-meta").is_dir()
}

fn in_envs_dir(home: &Path) -> bool {
    home.parent()
        .and_then(Path::file_name)
        .is_some_and(|parent| parent.eq_ignore_ascii_case("envs"))
}

/// The name `conda activate` accepts, or the directory name for environments created with a path.
pub fn conda_env_name(home: &Path) -> Option<String> {
    if !is_conda_env(home) {
        return None;
    }
    let dir_name = home.file_name()?.to_string_lossy().into_owned();
    if !in_envs_dir(home) && home.join("condabin").is_dir() {
        return Some("base".into());
    }
    Some(dir_name)
}

/// Directories activation puts on PATH, in conda's own order, ending with the `condabin` of the
/// installation so that commands such as `conda run` work. On Windows, packages load DLLs from
/// `Library\bin`, so leaving it out breaks imports such as numpy or ssl.
pub fn conda_path_dirs(home: &Path) -> Vec<PathBuf> {
    let dirs: &[&str] = if cfg!(windows) {
        &[
            "",
            r"Library\mingw-w64\bin",
            r"Library\usr\bin",
            r"Library\bin",
            "Scripts",
            "bin",
        ]
    } else {
        &["bin"]
    };
    let base = if in_envs_dir(home) {
        home.parent().and_then(Path::parent).unwrap_or(home)
    } else {
        home
    };
    dirs.iter()
        .map(|dir| match *dir {
            "" => home.to_path_buf(),
            dir => home.join(dir),
        })
        .chain([base.join("condabin")])
        .filter(|dir| dir.is_dir())
        .collect()
}

/// Variables of an activated environment, with those saved by `conda env config vars set`.
pub fn conda_env_vars(home: &Path) -> BTreeMap<String, String> {
    let prefix = home.to_string_lossy().into_owned();
    let mut vars = BTreeMap::new();
    if let Some(saved) = fs::read_to_string(home.join("conda-meta").join("state"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .as_ref()
        .and_then(|state| state.get("env_vars")?.as_object())
    {
        for (key, value) in saved {
            // Conda keeps variables that were removed again under this marker.
            match value.as_str() {
                Some(text) if text != "***unset***" => {
                    vars.insert(key.clone(), text.to_string());
                }
                _ => {}
            }
        }
    }
    let named = conda_env_name(home).filter(|name| name == "base" || in_envs_dir(home));
    vars.insert(
        "CONDA_DEFAULT_ENV".into(),
        named.unwrap_or_else(|| prefix.clone()),
    );
    vars.insert("CONDA_PREFIX".into(), prefix);
    vars
}

/// Shell code that runs the packages' own activation scripts before the service command. They set
/// variables such as GDAL_DATA. A failing script does not keep the service from starting.
pub fn conda_activation(home: &Path) -> String {
    let extension = if cfg!(windows) { "bat" } else { "sh" };
    let Ok(entries) = fs::read_dir(home.join("etc").join("conda").join("activate.d")) else {
        return String::new();
    };
    let mut scripts: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
                // Package names only use these, so nothing needs quoting for the shell.
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-+~".contains(c))
        })
        .collect();
    scripts.sort();
    scripts
        .iter()
        .map(|name| {
            if cfg!(windows) {
                format!(r#"call "%CONDA_PREFIX%\etc\conda\activate.d\{name}" >nul & "#)
            } else {
                // `command` keeps a script that fails from ending the shell.
                format!(r#"command . "$CONDA_PREFIX/etc/conda/activate.d/{name}" >/dev/null; "#)
            }
        })
        .collect()
}

/// Reads `name:` from the `environment.yml` of a project.
fn conda_env_wanted_by(dir: &Path) -> Option<String> {
    let text = ["environment.yml", "environment.yaml"]
        .iter()
        .find_map(|file| fs::read_to_string(dir.join(file)).ok())?;
    let name = text.lines().find_map(|line| line.strip_prefix("name:"))?;
    let name = name.split(" #").next().unwrap_or_default().trim();
    let name = name.trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_string())
}

/// Preselects the registered environment that each Python project names in its `environment.yml`,
/// unless the project has its own virtual environment. Names that are not registered are returned.
pub fn link_conda_envs(
    candidates: &mut [ScannedServiceCandidate],
    toolchains: &[Toolchain],
) -> Vec<String> {
    let mut unknown = Vec::new();
    for candidate in candidates.iter_mut().filter(|c| c.kind == "python") {
        let (dir, root) = (
            Path::new(&candidate.working_dir),
            Path::new(&candidate.root_dir),
        );
        if find_local_python_venv(dir, root).is_some() {
            continue;
        }
        let Some(wanted) = conda_env_wanted_by(dir).or_else(|| conda_env_wanted_by(root)) else {
            continue;
        };
        candidate.runtime_id = toolchains
            .iter()
            .find(|tc| {
                tc.kind == "python"
                    && conda_env_name(Path::new(&tc.home_path)).as_ref() == Some(&wanted)
            })
            .map(|tc| tc.id.clone());
        candidate.description =
            candidate
                .description
                .replacen("(Conda", &format!("(Conda: {wanted}"), 1);
        if candidate.runtime_id.is_none() && !unknown.contains(&wanted) {
            unknown.push(wanted);
        }
    }
    unknown
}

/// All environments on this machine. Conda records each one it creates in
/// `~/.conda/environments.txt`, which also covers installs and environments in unusual places.
pub(super) fn conda_candidates(env: &ManagerEnv) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = Vec::new();
    if let Some(home) = env.home {
        let recorded = fs::read_to_string(home.join(".conda").join("environments.txt"));
        homes.extend(
            recorded
                .unwrap_or_default()
                .lines()
                .map(|line| PathBuf::from(line.trim()))
                .filter(|path| path.is_absolute()),
        );
    }

    homes.extend(
        ["CONDA_PREFIX", "CONDA_ROOT", "MAMBA_ROOT_PREFIX"]
            .map(env.var)
            .into_iter()
            .flatten(),
    );
    // `conda` sits in `Scripts`, `condabin` or `bin` of the base environment.
    homes.extend(
        (env.var)("CONDA_EXE")
            .into_iter()
            .chain(conda_on_path(env))
            .filter_map(|exe| Some(exe.parent()?.parent()?.to_path_buf())),
    );
    let mut parents: Vec<PathBuf> = env.home.iter().map(|home| home.to_path_buf()).collect();
    parents.extend(
        ["LOCALAPPDATA", "ProgramData"]
            .map(env.var)
            .into_iter()
            .flatten(),
    );
    for parent in &parents {
        homes.extend(BASE_DIRS.iter().map(|dir| parent.join(dir)));
    }
    if let Some(home) = env.home {
        homes.push(home.join(".local/share/mamba"));
        for app in ["miniconda3", "anaconda3", "miniforge", "mambaforge"] {
            homes.push(home.join("scoop").join("apps").join(app).join("current"));
        }
    }
    if cfg!(not(windows)) {
        homes.extend(
            [
                "/opt/miniconda3",
                "/opt/anaconda3",
                "/opt/miniforge3",
                "/opt/conda",
                "/opt/homebrew/Caskroom/miniforge/base",
                "/opt/homebrew/Caskroom/miniconda/base",
                "/usr/local/Caskroom/miniforge/base",
                "/usr/local/Caskroom/miniconda/base",
            ]
            .map(PathBuf::from),
        );
    }

    let mut env_dirs: Vec<PathBuf> = homes.iter().map(|home| home.join("envs")).collect();
    for var in ["CONDA_ENVS_DIRS", "CONDA_ENVS_PATH"] {
        if let Some(list) = (env.var)(var) {
            env_dirs.extend(env::split_paths(&list));
        }
    }
    let mut configs: Vec<PathBuf> = (env.var)("CONDARC").into_iter().collect();
    if let Some(home) = env.home {
        env_dirs.push(home.join(".conda").join("envs"));
        configs.push(home.join(".condarc"));
        configs.push(home.join(".conda").join(".condarc"));
    }
    configs.extend(homes.iter().map(|home| home.join(".condarc")));
    for config in configs {
        let text = fs::read_to_string(config).unwrap_or_default();
        env_dirs.extend(condarc_env_dirs(&text, env.home));
    }

    homes.extend(env_dirs.iter().flat_map(|dir| versions(dir)));
    homes.retain(|home| is_conda_env(home));
    homes
}

fn conda_on_path(env: &ManagerEnv) -> Vec<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["conda.exe", "conda.bat"]
    } else {
        &["conda"]
    };
    let Some(path) = (env.var)("PATH") else {
        return Vec::new();
    };
    env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .filter(|exe| exe.is_file())
        // Homebrew links `conda` into its own bin directory.
        .map(|exe| fs::canonicalize(&exe).unwrap_or(exe))
        .collect()
}

/// Entries of `envs_dirs` in a `.condarc`, written as a YAML block list or as `[a, b]`.
fn condarc_env_dirs(text: &str, home: Option<&Path>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut in_list = false;
    for line in text.lines() {
        let line = line.split(" #").next().unwrap_or_default();
        let trimmed = line.trim();
        if let Some(rest) = line.strip_prefix("envs_dirs:") {
            in_list = true;
            let inline = rest.trim().trim_matches(['[', ']']);
            found.extend(inline.split(',').map(str::to_string));
        } else if in_list && trimmed.starts_with('-') {
            found.push(trimmed[1..].to_string());
        } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
            in_list = false;
        }
    }
    found
        .iter()
        .map(|entry| entry.trim().trim_matches(['"', '\'']))
        .filter_map(|entry| match (entry.strip_prefix('~'), home) {
            (Some(rest), Some(home)) => Some(home.join(rest.trim_start_matches(['/', '\\']))),
            _ => Some(PathBuf::from(entry)).filter(|path| path.is_absolute()),
        })
        .collect()
}
