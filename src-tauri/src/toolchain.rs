use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::models::{Project, Service, Toolchain, ToolchainUpsertIn};
use crate::process::probe::run as run_hidden_command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionSource {
    ServiceOverride,
    ProjectDefault,
    GlobalDefault,
    SystemPath,
}

#[derive(Debug, Clone)]
pub struct ResolvedToolchain {
    pub toolchain: Option<Toolchain>,
    pub source: ResolutionSource,
}

impl ResolvedToolchain {
    pub fn display_label(&self) -> Option<String> {
        self.toolchain.as_ref().map(|tc| {
            if tc.version.is_empty() || tc.name.contains(&tc.version) {
                tc.name.clone()
            } else {
                format!("{} ({})", tc.name, tc.version)
            }
        })
    }
}

/// Strictly resolves the effective JDK according to:
/// `service.jdk_id` > `project.default_jdk_id` > global default (`kind='jdk' && is_default`) > system PATH.
pub fn resolve_effective_jdk(
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> ResolvedToolchain {
    if let Some(ref svc_jdk_id) = service.jdk_id {
        if let Some(tc) = toolchains
            .iter()
            .find(|t| t.kind == "jdk" && &t.id == svc_jdk_id)
        {
            return ResolvedToolchain {
                toolchain: Some(tc.clone()),
                source: ResolutionSource::ServiceOverride,
            };
        }
    }

    if let Some(proj) = project {
        if let Some(ref proj_jdk_id) = proj.default_jdk_id {
            if let Some(tc) = toolchains
                .iter()
                .find(|t| t.kind == "jdk" && &t.id == proj_jdk_id)
            {
                return ResolvedToolchain {
                    toolchain: Some(tc.clone()),
                    source: ResolutionSource::ProjectDefault,
                };
            }
        }
    }

    if let Some(tc) = toolchains.iter().find(|t| t.kind == "jdk" && t.is_default) {
        return ResolvedToolchain {
            toolchain: Some(tc.clone()),
            source: ResolutionSource::GlobalDefault,
        };
    }

    ResolvedToolchain {
        toolchain: None,
        source: ResolutionSource::SystemPath,
    }
}

/// Resolves project-level or global default Maven / Gradle / Node toolchain.
pub fn resolve_build_toolchain(
    kind: &str,
    project: Option<&Project>,
    toolchains: &[Toolchain],
) -> ResolvedToolchain {
    let proj_override_id = project.and_then(|p| match kind {
        "maven" => p.default_maven_id.as_deref(),
        "gradle" => p.default_gradle_id.as_deref(),
        _ => None,
    });

    if let Some(pid) = proj_override_id {
        if let Some(tc) = toolchains.iter().find(|t| t.kind == kind && t.id == pid) {
            return ResolvedToolchain {
                toolchain: Some(tc.clone()),
                source: ResolutionSource::ProjectDefault,
            };
        }
    }

    if let Some(tc) = toolchains.iter().find(|t| t.kind == kind && t.is_default) {
        return ResolvedToolchain {
            toolchain: Some(tc.clone()),
            source: ResolutionSource::GlobalDefault,
        };
    }

    ResolvedToolchain {
        toolchain: None,
        source: ResolutionSource::SystemPath,
    }
}

// -----------------------------------------------------------------------------
// Version Parsers
// -----------------------------------------------------------------------------

pub fn parse_java_version_output(output: &str) -> Option<String> {
    static RE_QUOTED: OnceLock<Regex> = OnceLock::new();
    let re = RE_QUOTED.get_or_init(|| {
        Regex::new(r#"(?i)(?:java|openjdk)\s+version\s+"([^"]+)""#).expect("valid regex")
    });
    if let Some(caps) = re.captures(output) {
        return Some(caps[1].trim().to_string());
    }

    // Fallback for `openjdk 21.0.5 2024-10-15` without quotes
    static RE_UNQUOTED: OnceLock<Regex> = OnceLock::new();
    let re2 = RE_UNQUOTED.get_or_init(|| {
        Regex::new(r#"(?i)(?:java|openjdk)\s+([0-9]+(?:\.[0-9]+)*(?:_[0-9]+)?)"#)
            .expect("valid regex")
    });
    re2.captures(output).map(|c| c[1].trim().to_string())
}

pub fn extract_java_major_version(version: &str) -> Option<u32> {
    let clean = version.trim();
    if let Some(rest) = clean.strip_prefix("1.") {
        return rest
            .split(['.', '_', '-', '+'])
            .next()
            .and_then(|p| p.parse::<u32>().ok());
    }
    clean
        .split(['.', '_', '-', '+'])
        .next()
        .and_then(|p| p.parse::<u32>().ok())
}

fn detect_jdk_vendor(output: &str, home_path: &Path) -> Option<String> {
    let lower_out = output.to_ascii_lowercase();
    let lower_dir = home_path.to_string_lossy().to_ascii_lowercase();
    let hay = format!("{lower_out} {lower_dir}");
    if hay.contains("temurin") || hay.contains("adoptium") {
        Some("Temurin".into())
    } else if hay.contains("corretto") || hay.contains("amazon") {
        Some("Corretto".into())
    } else if hay.contains("zulu") || hay.contains("azul") {
        Some("Zulu".into())
    } else if hay.contains("graal") {
        Some("GraalVM".into())
    } else if hay.contains("liberica") || hay.contains("bellsoft") {
        Some("Liberica".into())
    } else if hay.contains("microsoft") {
        Some("Microsoft".into())
    } else if hay.contains("jetbrains") || hay.contains("jbr") {
        Some("JetBrains".into())
    } else if hay.contains("oracle") || hay.contains("hotspot") && !hay.contains("openjdk") {
        Some("Oracle".into())
    } else if hay.contains("openjdk") {
        Some("OpenJDK".into())
    } else {
        None
    }
}

pub fn parse_maven_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"Apache Maven\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s(]*)").unwrap()
    });
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_gradle_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE
        .get_or_init(|| Regex::new(r"(?m)^Gradle\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s]*)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_node_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"v?([0-9]+\.[0-9]+\.[0-9]+)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

pub fn parse_python_version_output(output: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re =
        RE.get_or_init(|| Regex::new(r"(?i)Python\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?[^\s]*)").unwrap());
    re.captures(output).map(|c| c[1].trim().to_string())
}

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

fn detect_python_flavor(home_path: &Path) -> Option<&'static str> {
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

fn normalize_home_dir(path: &Path) -> PathBuf {
    let resolved_owned;
    let effective = if path.is_file() {
        // Keep virtualenv layouts intact (`venv/bin/python3` is a symlink to the base interpreter),
        // while following package-manager symlinks like `/opt/homebrew/bin/mvn` or `/usr/local/bin/python3`.
        let parent_dir = path.parent().unwrap_or(path);
        let grand_parent = parent_dir.parent().unwrap_or(parent_dir);
        let in_venv =
            parent_dir.join("pyvenv.cfg").is_file() || grand_parent.join("pyvenv.cfg").is_file();
        if !in_venv {
            resolved_owned = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            resolved_owned.as_path()
        } else {
            path
        }
    } else {
        path
    };

    let p = if effective.is_file() {
        effective.parent().unwrap_or(effective)
    } else {
        effective
    };
    let is_bin_or_scripts = p
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("bin") || s.eq_ignore_ascii_case("scripts"))
        .unwrap_or(false);
    let base = if is_bin_or_scripts {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    // macOS JDK bundle Contents/Home (direct or Homebrew libexec/openjdk.jdk/Contents/Home)
    let mac_home = base.join("Contents").join("Home");
    if mac_home.is_dir() {
        return mac_home;
    }
    let brew_jdk_home = base
        .join("libexec")
        .join("openjdk.jdk")
        .join("Contents")
        .join("Home");
    if brew_jdk_home.is_dir() {
        return brew_jdk_home;
    }
    // Homebrew Maven / Gradle Cellar formulas wrap `libexec/bin/{mvn,gradle}` from `bin/`.
    let brew_libexec = base.join("libexec");
    if brew_libexec.join("bin").join("mvn").is_file()
        || brew_libexec.join("bin").join("gradle").is_file()
    {
        return brew_libexec;
    }
    base.to_path_buf()
}

fn read_jdk_release_file(home: &Path) -> (Option<String>, Option<String>) {
    let release_path = home.join("release");
    let Ok(content) = fs::read_to_string(release_path) else {
        return (None, None);
    };
    let mut ver = None;
    let mut implementor = None;
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("JAVA_VERSION=") {
            ver = Some(v.trim().trim_matches('"').to_string());
        } else if let Some(v) = line.strip_prefix("IMPLEMENTOR=") {
            implementor = Some(v.trim().trim_matches('"').to_string());
        }
    }
    (ver, implementor)
}

fn find_jar_version(lib_dir: &Path, prefix: &str) -> Option<String> {
    let entries = fs::read_dir(lib_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(rest) = name.strip_prefix(prefix) {
            if let Some(ver) = rest.strip_suffix(".jar") {
                if ver
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false)
                {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}

pub fn probe_toolchain_path(kind: &str, raw_path: &Path) -> Option<ToolchainUpsertIn> {
    let home = normalize_home_dir(raw_path);
    if !home.is_dir() {
        return None;
    }
    let home_str = home.to_string_lossy().to_string();

    match kind {
        "jdk" => {
            #[cfg(target_os = "macos")]
            {
                // `/usr/bin/java` is Apple's stub launcher, not a real JDK installation.
                if home == Path::new("/usr") {
                    return None;
                }
            }
            #[cfg(windows)]
            let java_bin = home.join("bin").join("java.exe");
            #[cfg(not(windows))]
            let java_bin = home.join("bin").join("java");

            if !java_bin.is_file() {
                return None;
            }
            let (rel_ver, rel_impl) = read_jdk_release_file(&home);
            let out = if rel_ver.is_some() {
                String::new()
            } else {
                run_hidden_command(&java_bin, &["-version"]).unwrap_or_default()
            };
            let version = parse_java_version_output(&out)
                .or(rel_ver)
                .unwrap_or_default();
            let vendor_hint = format!("{out} {}", rel_impl.unwrap_or_default());
            let vendor = detect_jdk_vendor(&vendor_hint, &home);
            let major = extract_java_major_version(&version);

            let name = match (major, vendor) {
                (Some(m), Some(v)) => format!("JDK {m} ({v})"),
                (Some(m), None) => format!("JDK {m}"),
                (None, Some(v)) => format!("JDK ({v})"),
                (None, None) => home
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("JDK")
                    .to_string(),
            };

            Some(ToolchainUpsertIn {
                id: None,
                kind: "jdk".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        "maven" => {
            #[cfg(windows)]
            let mvn_bin = {
                let cmd = home.join("bin").join("mvn.cmd");
                if cmd.is_file() {
                    cmd
                } else {
                    home.join("bin").join("mvn.bat")
                }
            };
            #[cfg(not(windows))]
            let mvn_bin = home.join("bin").join("mvn");

            if !mvn_bin.is_file() {
                return None;
            }
            let version = find_jar_version(&home.join("lib"), "maven-core-")
                .or_else(|| {
                    run_hidden_command(&mvn_bin, &["-version"])
                        .and_then(|o| parse_maven_version_output(&o))
                })
                .unwrap_or_default();
            let name = if version.is_empty() {
                "Maven".to_string()
            } else {
                format!("Maven {version}")
            };
            Some(ToolchainUpsertIn {
                id: None,
                kind: "maven".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        "gradle" => {
            #[cfg(windows)]
            let gradle_bin = home.join("bin").join("gradle.bat");
            #[cfg(not(windows))]
            let gradle_bin = home.join("bin").join("gradle");

            if !gradle_bin.is_file() {
                return None;
            }
            let version = find_jar_version(&home.join("lib"), "gradle-core-")
                .or_else(|| {
                    run_hidden_command(&gradle_bin, &["-version"])
                        .and_then(|o| parse_gradle_version_output(&o))
                })
                .unwrap_or_default();
            let name = if version.is_empty() {
                "Gradle".to_string()
            } else {
                format!("Gradle {version}")
            };
            Some(ToolchainUpsertIn {
                id: None,
                kind: "gradle".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        "node" => {
            #[cfg(windows)]
            let node_bin = {
                let direct = home.join("node.exe");
                if direct.is_file() {
                    direct
                } else {
                    home.join("bin").join("node.exe")
                }
            };
            #[cfg(not(windows))]
            let node_bin = {
                let in_bin = home.join("bin").join("node");
                if in_bin.is_file() {
                    in_bin
                } else {
                    home.join("node")
                }
            };

            if !node_bin.is_file() {
                return None;
            }
            let version = run_hidden_command(&node_bin, &["-v"])
                .and_then(|o| parse_node_version_output(&o))
                .unwrap_or_default();
            let name = if version.is_empty() {
                "Node.js".to_string()
            } else {
                format!("Node.js v{version}")
            };
            Some(ToolchainUpsertIn {
                id: None,
                kind: "node".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        "python" => {
            let py_bin = python_executable_in_dir(&home)?;
            let version = run_hidden_command(&py_bin, &["--version"])
                .and_then(|o| parse_python_version_output(&o))
                .unwrap_or_default();
            let flavor = detect_python_flavor(&home);
            let name = match (version.is_empty(), flavor) {
                (false, Some(f)) => format!("Python {version} ({f})"),
                (false, None) => format!("Python {version}"),
                (true, Some(f)) => format!("Python ({f})"),
                (true, None) => "Python".to_string(),
            };
            Some(ToolchainUpsertIn {
                id: None,
                kind: "python".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        _ => None,
    }
}

fn push_subdirs(parent: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.push(p);
        }
    }
}

fn find_in_path(exe_names: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(path_var) = env::var_os("PATH") else {
        return found;
    };
    for dir in env::split_paths(&path_var) {
        for exe in exe_names {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found
}

fn dedup_key(kind: &str, home_path: &str) -> String {
    let canonical = fs::canonicalize(home_path)
        .map(|p| {
            let s = p.to_string_lossy().to_string();
            s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
        })
        .unwrap_or_else(|_| home_path.to_string());
    #[cfg(windows)]
    {
        format!("{kind}::{}", canonical.to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        format!("{kind}::{canonical}")
    }
}

#[cfg(target_os = "macos")]
fn push_matching_subdirs(
    parent: &Path,
    prefix: &str,
    suffix: Option<&str>,
    out: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with(prefix) {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(suf) = suffix {
            let sub = path.join(suf);
            if sub.is_dir() {
                out.push(sub);
            }
        } else {
            out.push(path);
        }
    }
}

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
    ] {
        push_unique(PathBuf::from(sys_dir));
    }

    if let Some(user_dirs) = directories::UserDirs::new() {
        let home = user_dirs.home_dir();
        for rel in [
            "Library/pnpm",
            ".local/bin",
            ".cargo/bin",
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

/// Scans standard system locations, environment variables, PATH, and JetBrains `.jdks`
/// to auto-discover locally installed JDK / Maven / Gradle / Node toolchains.
pub fn detect_local_toolchains() -> Vec<ToolchainUpsertIn> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    let mut try_add = |kind: &str, path: &Path| {
        let home = normalize_home_dir(path);
        if !home.is_dir() || !seen.insert(dedup_key(kind, &home.to_string_lossy())) {
            return;
        }
        if let Some(mut item) = probe_toolchain_path(kind, &home) {
            // Strip Windows extended path prefix if present
            if let Some(stripped) = item.home_path.strip_prefix(r"\\?\") {
                item.home_path = stripped.to_string();
            }
            results.push(item);
        }
    };

    let user_home = directories::UserDirs::new().map(|u| u.home_dir().to_path_buf());

    // 1. JDK discovery
    let mut jdk_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(jh) = env::var("JAVA_HOME") {
        if !jh.trim().is_empty() {
            jdk_candidates.push(PathBuf::from(jh));
        }
    }
    #[cfg(windows)]
    {
        jdk_candidates.extend(find_in_path(&["java.exe"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".jdks"), &mut jdk_candidates);
            push_subdirs(
                &home.join(".sdkman").join("candidates").join("java"),
                &mut jdk_candidates,
            );
            let scoop_apps = home.join("scoop").join("apps");
            if let Ok(entries) = fs::read_dir(&scoop_apps) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.contains("jdk")
                        || name.contains("temurin")
                        || name.contains("corretto")
                        || name.contains("zulu")
                    {
                        jdk_candidates.push(entry.path().join("current"));
                    }
                }
            }
        }
        for root in [
            r"C:\Program Files\Java",
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\AdoptOpenJDK",
            r"C:\Program Files\Amazon Corretto",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Zulu",
            r"C:\Program Files\BellSoft",
            r"C:\Java",
            r"D:\Java",
            r"D:\JDK",
            r"E:\Java",
            r"C:\jdks",
            r"D:\jdks",
        ] {
            push_subdirs(Path::new(root), &mut jdk_candidates);
        }
    }
    #[cfg(not(windows))]
    {
        jdk_candidates.extend(find_in_path(&["java"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".jdks"), &mut jdk_candidates);
            push_subdirs(&home.join(".sdkman/candidates/java"), &mut jdk_candidates);
            push_subdirs(
                &home.join(".local/share/mise/installs/java"),
                &mut jdk_candidates,
            );
            push_subdirs(&home.join(".asdf/installs/java"), &mut jdk_candidates);
            push_subdirs(&home.join(".jabba/jdk"), &mut jdk_candidates);
            #[cfg(target_os = "macos")]
            push_subdirs(
                &home.join("Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
        }
        #[cfg(target_os = "macos")]
        {
            push_subdirs(
                Path::new("/Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(
                    Path::new(opt_root),
                    "openjdk",
                    Some("libexec/openjdk.jdk"),
                    &mut jdk_candidates,
                );
            }
            for cellar_root in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
                let mut formulas = Vec::new();
                push_matching_subdirs(Path::new(cellar_root), "openjdk", None, &mut formulas);
                for f in formulas {
                    push_subdirs(&f, &mut jdk_candidates);
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            push_subdirs(
                Path::new("/Library/Java/JavaVirtualMachines"),
                &mut jdk_candidates,
            );
            push_subdirs(Path::new("/usr/lib/jvm"), &mut jdk_candidates);
        }
    }

    for p in jdk_candidates {
        try_add("jdk", &p);
    }

    // 2. Maven discovery
    let mut maven_candidates: Vec<PathBuf> = Vec::new();
    for var in ["MAVEN_HOME", "M2_HOME"] {
        if let Ok(v) = env::var(var) {
            if !v.trim().is_empty() {
                maven_candidates.push(PathBuf::from(v));
            }
        }
    }
    #[cfg(windows)]
    {
        maven_candidates.extend(find_in_path(&["mvn.cmd", "mvn.bat"]));
        if let Some(ref home) = user_home {
            maven_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("maven")
                    .join("current"),
            );
        }
        for root in [
            r"C:\Program Files\Apache",
            r"C:\Maven",
            r"D:\Maven",
            r"C:\apache-maven",
            r"D:\apache-maven",
        ] {
            let p = Path::new(root);
            maven_candidates.push(p.to_path_buf());
            push_subdirs(p, &mut maven_candidates);
        }
        // JetBrains bundled Maven
        if let Ok(entries) = fs::read_dir(r"C:\Program Files\JetBrains") {
            for entry in entries.flatten() {
                maven_candidates.push(
                    entry
                        .path()
                        .join("plugins")
                        .join("maven")
                        .join("lib")
                        .join("maven3"),
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for p in [
                "/opt/homebrew/opt/maven/libexec",
                "/usr/local/opt/maven/libexec",
            ] {
                maven_candidates.push(PathBuf::from(p));
            }
            for cellar in ["/opt/homebrew/Cellar/maven", "/usr/local/Cellar/maven"] {
                let mut vers = Vec::new();
                push_subdirs(Path::new(cellar), &mut vers);
                for v in vers {
                    maven_candidates.push(v.join("libexec"));
                }
            }
            let mut app_roots = vec![PathBuf::from("/Applications")];
            if let Some(ref home) = user_home {
                app_roots.push(home.join("Applications"));
            }
            for app_root in app_roots {
                push_matching_subdirs(
                    &app_root,
                    "intellij idea",
                    Some("Contents/plugins/maven/lib/maven3"),
                    &mut maven_candidates,
                );
            }
        }
        maven_candidates.extend(find_in_path(&["mvn"]));
        if let Some(ref home) = user_home {
            push_subdirs(
                &home.join(".sdkman/candidates/maven"),
                &mut maven_candidates,
            );
            push_subdirs(
                &home.join(".local/share/mise/installs/maven"),
                &mut maven_candidates,
            );
            push_subdirs(&home.join(".asdf/installs/maven"), &mut maven_candidates);
        }
    }

    for p in maven_candidates {
        try_add("maven", &p);
    }

    // 3. Gradle discovery
    let mut gradle_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = env::var("GRADLE_HOME") {
        if !v.trim().is_empty() {
            gradle_candidates.push(PathBuf::from(v));
        }
    }
    #[cfg(windows)]
    {
        gradle_candidates.extend(find_in_path(&["gradle.bat"]));
        if let Some(ref home) = user_home {
            gradle_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("gradle")
                    .join("current"),
            );
        }
        for root in [r"C:\Gradle", r"D:\Gradle", r"C:\Program Files\Gradle"] {
            let p = Path::new(root);
            gradle_candidates.push(p.to_path_buf());
            push_subdirs(p, &mut gradle_candidates);
        }
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        {
            for p in [
                "/opt/homebrew/opt/gradle/libexec",
                "/usr/local/opt/gradle/libexec",
            ] {
                gradle_candidates.push(PathBuf::from(p));
            }
            for cellar in ["/opt/homebrew/Cellar/gradle", "/usr/local/Cellar/gradle"] {
                let mut vers = Vec::new();
                push_subdirs(Path::new(cellar), &mut vers);
                for v in vers {
                    gradle_candidates.push(v.join("libexec"));
                }
            }
        }
        gradle_candidates.extend(find_in_path(&["gradle"]));
        if let Some(ref home) = user_home {
            push_subdirs(
                &home.join(".sdkman/candidates/gradle"),
                &mut gradle_candidates,
            );
            push_subdirs(
                &home.join(".local/share/mise/installs/gradle"),
                &mut gradle_candidates,
            );
            push_subdirs(&home.join(".asdf/installs/gradle"), &mut gradle_candidates);
        }
    }

    for p in gradle_candidates {
        try_add("gradle", &p);
    }

    // 4. Node discovery
    let mut node_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        node_candidates.extend(find_in_path(&["node.exe"]));
        node_candidates.push(PathBuf::from(r"C:\Program Files\nodejs"));
        if let Ok(nvm) = env::var("NVM_HOME") {
            push_subdirs(Path::new(&nvm), &mut node_candidates);
        }
        if let Ok(appdata) = env::var("APPDATA") {
            push_subdirs(&Path::new(&appdata).join("nvm"), &mut node_candidates);
        }
    }
    #[cfg(not(windows))]
    {
        node_candidates.extend(find_in_path(&["node"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".nvm/versions/node"), &mut node_candidates);
            push_subdirs(&home.join(".volta/tools/image/node"), &mut node_candidates);
            push_subdirs(
                &home.join(".local/share/mise/installs/node"),
                &mut node_candidates,
            );
            push_subdirs(&home.join(".asdf/installs/nodejs"), &mut node_candidates);
            for fnm_base in [
                home.join("Library/Application Support/fnm/node-versions"),
                home.join(".local/share/fnm/node-versions"),
            ] {
                let mut vers = Vec::new();
                push_subdirs(&fnm_base, &mut vers);
                for v in vers {
                    node_candidates.push(v.join("installation"));
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(Path::new(opt_root), "node", None, &mut node_candidates);
            }
            for cellar_root in ["/opt/homebrew/Cellar", "/usr/local/Cellar"] {
                let mut formulas = Vec::new();
                push_matching_subdirs(Path::new(cellar_root), "node", None, &mut formulas);
                for f in formulas {
                    push_subdirs(&f, &mut node_candidates);
                }
            }
            node_candidates.push(PathBuf::from("/usr/local"));
        }
    }

    for p in node_candidates {
        try_add("node", &p);
    }

    // 5. Python discovery (system installs, uv, pyenv, conda, scoop — skipping WindowsApps stub)
    let mut python_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        python_candidates.extend(find_in_path(&["python.exe", "python3.exe"]));
        if let Ok(local_app) = env::var("LOCALAPPDATA") {
            let local_p = Path::new(&local_app);
            push_subdirs(
                &local_p.join("Programs").join("Python"),
                &mut python_candidates,
            );
            push_subdirs(&local_p.join("uv").join("python"), &mut python_candidates);
        }
        if let Ok(appdata) = env::var("APPDATA") {
            push_subdirs(
                &Path::new(&appdata).join("uv").join("python"),
                &mut python_candidates,
            );
        }
        if let Some(ref home) = user_home {
            push_subdirs(
                &home.join(".pyenv").join("pyenv-win").join("versions"),
                &mut python_candidates,
            );
            python_candidates.push(
                home.join("scoop")
                    .join("apps")
                    .join("python")
                    .join("current"),
            );
            for conda_dir in ["miniconda3", "anaconda3", "miniforge3"] {
                let c = home.join(conda_dir);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
        for root in [r"C:\Program Files", r"C:\", r"D:\"] {
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.starts_with("python") && entry.path().is_dir() {
                        python_candidates.push(entry.path());
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        python_candidates.extend(find_in_path(&["python3", "python"]));
        if let Some(ref home) = user_home {
            push_subdirs(&home.join(".pyenv/versions"), &mut python_candidates);
            push_subdirs(&home.join(".local/share/uv/python"), &mut python_candidates);
            push_subdirs(
                &home.join(".local/share/mise/installs/python"),
                &mut python_candidates,
            );
            push_subdirs(&home.join(".asdf/installs/python"), &mut python_candidates);
            for conda_dir in ["miniconda3", "anaconda3", "miniforge3", "mambaforge"] {
                let c = home.join(conda_dir);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
        #[cfg(target_os = "macos")]
        {
            for fw_root in [
                "/Library/Frameworks/Python.framework/Versions",
                "/opt/homebrew/Frameworks/Python.framework/Versions",
                "/usr/local/Frameworks/Python.framework/Versions",
            ] {
                push_subdirs(Path::new(fw_root), &mut python_candidates);
            }
            for opt_root in ["/opt/homebrew/opt", "/usr/local/opt"] {
                push_matching_subdirs(
                    Path::new(opt_root),
                    "python@",
                    Some("libexec"),
                    &mut python_candidates,
                );
            }
            for sys_conda in [
                "/opt/homebrew/Caskroom/miniforge/base",
                "/opt/homebrew/Caskroom/miniconda/base",
                "/opt/miniconda3",
                "/opt/anaconda3",
            ] {
                let c = PathBuf::from(sys_conda);
                python_candidates.push(c.clone());
                push_subdirs(&c.join("envs"), &mut python_candidates);
            }
        }
    }

    for p in python_candidates {
        try_add("python", &p);
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_tc(id: &str, kind: &str, name: &str, version: &str, is_default: bool) -> Toolchain {
        Toolchain {
            id: id.into(),
            kind: kind.into(),
            name: name.into(),
            version: version.into(),
            home_path: format!(r"C:\tools\{id}"),
            is_default,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn mk_project(default_jdk_id: Option<&str>) -> Project {
        Project {
            id: "p1".into(),
            name: "Demo".into(),
            root_dir: r"E:\demo".into(),
            default_jdk_id: default_jdk_id.map(str::to_string),
            default_maven_id: None,
            default_gradle_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn mk_service(jdk_id: Option<&str>) -> Service {
        Service {
            id: "s1".into(),
            project_id: "p1".into(),
            name: "api".into(),
            kind: "java_maven".into(),
            root_dir: r"E:\demo".into(),
            working_dir: r"E:\demo".into(),
            module_name: String::new(),
            command: "mvnw.cmd spring-boot:run".into(),
            pre_command: String::new(),
            jdk_id: jdk_id.map(str::to_string),
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: None,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn parses_java_8_17_21_and_build_tool_versions() {
        let j8 =
            "java version \"1.8.0_392\"\nJava(TM) SE Runtime Environment (build 1.8.0_392-b08)";
        let v8 = parse_java_version_output(j8).unwrap();
        assert_eq!(v8, "1.8.0_392");
        assert_eq!(extract_java_major_version(&v8), Some(8));

        let j17 = "openjdk version \"17.0.12\" 2024-07-16 LTS\nOpenJDK Runtime Environment Temurin-17.0.12+7";
        let v17 = parse_java_version_output(j17).unwrap();
        assert_eq!(v17, "17.0.12");
        assert_eq!(extract_java_major_version(&v17), Some(17));

        let j21 = "openjdk version \"21.0.5\" 2024-10-15 LTS\nOpenJDK 64-Bit Server VM Corretto-21.0.5.11.1";
        let v21 = parse_java_version_output(j21).unwrap();
        assert_eq!(v21, "21.0.5");
        assert_eq!(extract_java_major_version(&v21), Some(21));

        assert_eq!(
            parse_maven_version_output("Apache Maven 3.9.9 (8e8979bf)\nMaven home: C:\\mvn"),
            Some("3.9.9".into())
        );
        assert_eq!(
            parse_gradle_version_output("------------------------------------------------------------\nGradle 8.10.2\n------------------------------------------------------------"),
            Some("8.10.2".into())
        );
        assert_eq!(
            parse_node_version_output("v22.11.0\r\n"),
            Some("22.11.0".into())
        );
        assert_eq!(
            parse_python_version_output("Python 3.12.7\r\n"),
            Some("3.12.7".into())
        );

        let tmp = tempfile::tempdir().unwrap();
        let venv = tmp.path().join(".venv");
        #[cfg(windows)]
        {
            fs::create_dir_all(venv.join("Scripts")).unwrap();
            fs::write(venv.join("Scripts/python.exe"), b"").unwrap();
        }
        #[cfg(not(windows))]
        {
            fs::create_dir_all(venv.join("bin")).unwrap();
            fs::write(venv.join("bin/python3"), b"").unwrap();
        }
        assert_eq!(find_local_python_venv(tmp.path(), tmp.path()), Some(venv));
    }

    #[test]
    fn resolves_jdk_with_strict_three_tier_priority() {
        let jdk8 = mk_tc("jdk8", "jdk", "JDK 8", "1.8.0_392", false);
        let jdk17 = mk_tc("jdk17", "jdk", "JDK 17", "17.0.12", false);
        let jdk21 = mk_tc("jdk21", "jdk", "JDK 21", "21.0.5", true);
        let tcs = vec![jdk8.clone(), jdk17.clone(), jdk21.clone()];

        // 1. Service override wins over project default and global default
        let proj = mk_project(Some("jdk17"));
        let svc_override = mk_service(Some("jdk8"));
        let r1 = resolve_effective_jdk(&svc_override, Some(&proj), &tcs);
        assert_eq!(r1.source, ResolutionSource::ServiceOverride);
        assert_eq!(r1.toolchain.unwrap().id, "jdk8");

        // 2. Project default wins over global default when service has no override
        let svc_inherit = mk_service(None);
        let r2 = resolve_effective_jdk(&svc_inherit, Some(&proj), &tcs);
        assert_eq!(r2.source, ResolutionSource::ProjectDefault);
        assert_eq!(r2.toolchain.unwrap().id, "jdk17");

        // 3. Global default used when neither service nor project sets JDK
        let proj_none = mk_project(None);
        let r3 = resolve_effective_jdk(&svc_inherit, Some(&proj_none), &tcs);
        assert_eq!(r3.source, ResolutionSource::GlobalDefault);
        assert_eq!(r3.toolchain.unwrap().id, "jdk21");

        // 4. Fallback to SystemPath when no global default exists
        let tcs_no_default = vec![jdk8, jdk17];
        let r4 = resolve_effective_jdk(&svc_inherit, Some(&proj_none), &tcs_no_default);
        assert_eq!(r4.source, ResolutionSource::SystemPath);
        assert!(r4.toolchain.is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_jdk_normalization_handles_bundles_homebrew_and_skips_apple_stub() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle_home = tmp
            .path()
            .join("temurin-21.jdk")
            .join("Contents")
            .join("Home");
        fs::create_dir_all(bundle_home.join("bin")).unwrap();
        fs::write(bundle_home.join("bin/java"), b"").unwrap();
        fs::write(
            bundle_home.join("release"),
            "JAVA_VERSION=\"21.0.5\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\n",
        )
        .unwrap();

        let probed = probe_toolchain_path("jdk", &tmp.path().join("temurin-21.jdk")).unwrap();
        assert_eq!(probed.version, "21.0.5");
        assert_eq!(PathBuf::from(&probed.home_path), bundle_home);

        let brew_root = tmp.path().join("openjdk@17");
        let brew_home = brew_root
            .join("libexec")
            .join("openjdk.jdk")
            .join("Contents")
            .join("Home");
        fs::create_dir_all(brew_home.join("bin")).unwrap();
        fs::write(brew_home.join("bin/java"), b"").unwrap();
        fs::write(brew_home.join("release"), "JAVA_VERSION=\"17.0.12\"\n").unwrap();

        let probed_brew = probe_toolchain_path("jdk", &brew_root).unwrap();
        assert_eq!(probed_brew.version, "17.0.12");
        assert_eq!(PathBuf::from(&probed_brew.home_path), brew_home);

        assert!(
            probe_toolchain_path("jdk", Path::new("/usr")).is_none(),
            "/usr/bin/java Apple stub must not be registered as a JDK"
        );
    }
}
