//! Probing one directory to identify a JDK / Maven / Gradle / Node / Python / Go install.

use super::*;

pub(super) fn normalize_home_dir(path: &Path) -> PathBuf {
    let resolved_owned;
    let effective = if path.is_file() {
        // Keep virtualenv layouts intact (`venv/bin/python3` is a symlink to the base interpreter),
        // while following package-manager symlinks like `/opt/homebrew/bin/mvn` or `/usr/local/bin/python3`.
        let parent_dir = path.parent().unwrap_or(path);
        let grand_parent = parent_dir.parent().unwrap_or(parent_dir);
        let in_venv = [parent_dir, grand_parent]
            .iter()
            .any(|dir| dir.join("pyvenv.cfg").is_file() || is_conda_env(dir));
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
    // Homebrew Maven / Gradle / Go Cellar formulas wrap `libexec/bin/{mvn,gradle,go}` from `bin/`.
    let brew_libexec = base.join("libexec");
    if brew_libexec.join("bin").join("mvn").is_file()
        || brew_libexec.join("bin").join("gradle").is_file()
        || brew_libexec.join("bin").join("go").is_file()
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
    if kind == "adb" {
        return android::probe(raw_path);
    }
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
                (false, Some(ref f)) => format!("Python {version} ({f})"),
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
        "go" => {
            let go_bin = go_executable_in_dir(&home)?;
            // Prefer the static VERSION file: running `go version` next to a go.mod may switch to,
            // or even download, another toolchain.
            let version = read_go_version_file(&home)
                .or_else(|| {
                    run_hidden_command(&go_bin, &["version"])
                        .and_then(|o| parse_go_version_output(&o))
                })
                .unwrap_or_default();
            let name = if version.is_empty() {
                "Go".to_string()
            } else {
                format!("Go {version}")
            };
            Some(ToolchainUpsertIn {
                id: None,
                kind: "go".into(),
                name,
                version,
                home_path: home_str,
                is_default: None,
            })
        }
        _ => None,
    }
}
