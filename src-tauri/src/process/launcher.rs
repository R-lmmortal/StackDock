use std::collections::BTreeMap;

use super::*;
use crate::toolchain::android;

#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub command_line: String,
    pub working_dir: PathBuf,
    pub env_overrides: Vec<(String, String)>,
    pub resolved_jdk_label: Option<String>,
    /// Node.js, Python or Go in use, shown when the service starts.
    pub runtime_label: Option<String>,
    /// Runs before `command_line` in the same shell.
    pub shell_setup: String,
}

fn normalize_home_dir(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut s = trimmed;
    while s.len() > 1 && (s.ends_with('/') || s.ends_with('\\')) {
        // Keep Windows drive root like `C:\` or `C:/`.
        if s.len() == 3 && s.as_bytes()[1] == b':' {
            break;
        }
        s = &s[..s.len() - 1];
    }
    s.to_string()
}

#[cfg_attr(windows, allow(dead_code))]
pub(super) fn escape_posix_double_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            '\r' | '\n' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn escape_windows_double_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut backslashes = 0usize;
    for ch in raw.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            '\r' | '\n' => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(' ');
            }
            other => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(other);
            }
        }
    }
    // Double any trailing backslashes so they do not escape the closing double quote.
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out
}

pub(super) fn escape_double_quoted_arg(raw: &str) -> String {
    #[cfg(windows)]
    {
        escape_windows_double_quoted(raw)
    }
    #[cfg(not(windows))]
    {
        escape_posix_double_quoted(raw)
    }
}

pub(super) fn insert_env_case_aware(
    env_map: &mut BTreeMap<String, String>,
    key: impl Into<String>,
    value: String,
    case_insensitive: bool,
) {
    let key = key.into();
    if case_insensitive {
        let stale: Vec<String> = env_map
            .keys()
            .filter(|existing| existing.eq_ignore_ascii_case(&key) && *existing != &key)
            .cloned()
            .collect();
        for old in stale {
            env_map.remove(&old);
        }
    }
    env_map.insert(key, value);
}

fn insert_env(env_map: &mut BTreeMap<String, String>, key: impl Into<String>, value: String) {
    insert_env_case_aware(env_map, key, value, cfg!(windows));
}

/// cmd.exe `/C` expands `%VAR%` even inside double quotes, and command-line mode does
/// not treat `%%` as an escape. Injected values therefore go through the child
/// environment: cmd substitutes `%NAME%` once and does not re-expand `%` inside the value.
pub(super) fn append_injected_shell_value(
    command_line: &mut String,
    env_map: &mut BTreeMap<String, String>,
    windows: bool,
    env_key: &str,
    env_value: impl Into<String>,
    unix_fragment: &str,
    windows_fragment: &str,
) {
    if windows {
        insert_env_case_aware(env_map, env_key, env_value.into(), true);
        command_line.push_str(windows_fragment);
    } else {
        command_line.push_str(unix_fragment);
    }
}

pub(super) fn join_paths_resilient(paths: &[PathBuf]) -> Option<String> {
    if let Ok(joined) = env::join_paths(paths) {
        return Some(joined.to_string_lossy().into_owned());
    }
    let valid: Vec<&PathBuf> = paths
        .iter()
        .filter(|p| {
            let ok = env::join_paths(std::iter::once(*p)).is_ok();
            if !ok {
                warn!(
                    path = %p.display(),
                    "skipping invalid PATH entry while preparing service environment"
                );
            }
            ok
        })
        .collect();
    if valid.is_empty() {
        return None;
    }
    env::join_paths(valid)
        .ok()
        .map(|joined| joined.to_string_lossy().into_owned())
}

fn expand_secret_placeholders(raw: &str, secrets: &dyn SecretStore) -> String {
    static RE_SECRET: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE_SECRET.get_or_init(|| Regex::new(r"\{\{secret:([A-Za-z0-9_.:-]+)\}\}").unwrap());
    re.replace_all(raw, |caps: &regex::Captures| {
        let key = &caps[1];
        secrets.get(key).unwrap_or_else(|| caps[0].to_string())
    })
    .into_owned()
}

fn add_android_tools(
    toolchains: &[Toolchain],
    vars: &mut BTreeMap<String, String>,
    paths: &mut Vec<PathBuf>,
) {
    let configured = |key: &str| {
        vars.iter().find_map(|(k, value)| {
            (k == key || (cfg!(windows) && k.eq_ignore_ascii_case(key))).then_some(value)
        })
    };
    let home = configured("ANDROID_HOME");
    let sdk = configured("ANDROID_SDK_ROOT");
    let bin = if let Some(root) = home.or(sdk) {
        // An explicit SDK should not accidentally pick up a different installation.
        android::bin_dir(Path::new(root))
    } else {
        toolchains
            .iter()
            .find(|tc| tc.kind == "adb" && tc.is_default)
            .and_then(|tc| android::bin_dir(Path::new(&tc.home_path)))
            .or_else(|| android::candidates().next())
    };
    let Some(bin) = bin else {
        return;
    };
    // Standalone installations (e.g. Homebrew) need PATH, but are not an SDK.
    if bin.ends_with("platform-tools") {
        if let Some(root) = bin.parent() {
            let missing = [
                ("ANDROID_HOME", home.is_none()),
                ("ANDROID_SDK_ROOT", sdk.is_none()),
            ];
            for (key, unset) in missing {
                if unset {
                    insert_env(vars, key, root.to_string_lossy().into_owned());
                }
            }
        }
    }
    paths.push(bin);
}

pub fn prepare_service_launch(
    service: &Service,
    project: Option<&Project>,
    toolchains: &[Toolchain],
    secrets: &dyn SecretStore,
    java_default_utf8: bool,
    command_override: Option<&str>,
    support_dir: &Path,
) -> AppResult<PreparedLaunch> {
    let working_dir = PathBuf::from(&service.working_dir);
    if !working_dir.is_dir() {
        return Err(AppError::BadRequest(crate::tf!(
            "工作目录不存在：{}",
            "Working directory does not exist: {}",
            service.working_dir
        )));
    }

    let is_java = service.kind.starts_with("java_");
    let mut env_map: BTreeMap<String, String> = BTreeMap::new();
    let mut prepend_paths: Vec<PathBuf> = Vec::new();
    let mut resolved_jdk_label: Option<String> = None;
    let mut runtime_label: Option<String> = None;
    let mut shell_setup = String::new();

    // 1. Resolve JDK (3-tier priority: service > project > global default > system PATH)
    if is_java {
        let jdk_res = resolve_effective_jdk(service, project, toolchains);
        resolved_jdk_label = jdk_res.display_label();
        if let Some(ref jdk) = jdk_res.toolchain {
            let normalized = normalize_home_dir(&jdk.home_path);
            let jdk_home = PathBuf::from(&normalized);
            insert_env(&mut env_map, "JAVA_HOME", normalized);
            let bin = jdk_home.join("bin");
            if bin.is_dir() {
                prepend_paths.push(bin);
            }
        }
    }

    // 2. Resolve Maven / Gradle / Node / Python / Go toolchains
    match service.kind.as_str() {
        "java_maven" => {
            let mvn_res = resolve_build_toolchain("maven", project, toolchains);
            if let Some(ref tc) = mvn_res.toolchain {
                let normalized = normalize_home_dir(&tc.home_path);
                insert_env(&mut env_map, "MAVEN_HOME", normalized.clone());
                insert_env(&mut env_map, "M2_HOME", normalized.clone());
                let bin = PathBuf::from(&normalized).join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                }
            }
        }
        "java_gradle" => {
            let gr_res = resolve_build_toolchain("gradle", project, toolchains);
            if let Some(ref tc) = gr_res.toolchain {
                let normalized = normalize_home_dir(&tc.home_path);
                insert_env(&mut env_map, "GRADLE_HOME", normalized.clone());
                let bin = PathBuf::from(&normalized).join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                }
            }
        }
        "node" => {
            let node_res = resolve_runtime("node", service, project, toolchains);
            runtime_label = node_res.display_label();
            if let Some(ref tc) = node_res.toolchain {
                let home = PathBuf::from(normalize_home_dir(&tc.home_path));
                let bin = home.join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                } else if home.is_dir() {
                    prepend_paths.push(home);
                }
            }
        }
        "python" | "custom" => {
            let homes = crate::toolchain::python_homes_for_command(
                service,
                project,
                toolchains,
                command_override.unwrap_or(&service.command),
            );
            for python in &homes {
                prepend_paths.extend(crate::toolchain::python_path_dirs(&python.home));
            }
            if let Some(python) = homes.first() {
                let home = &python.home;
                if python.chosen && crate::toolchain::python_executable_in_dir(home).is_none() {
                    return Err(AppError::BadRequest(crate::tf!(
                        "未找到 Python 解释器：{}。请为服务或项目重新选择 Python 环境",
                        "Python interpreter not found in {}. Choose another Python environment for the service or project",
                        home.display()
                    )));
                }
                runtime_label = Some(python.label.clone());
                if crate::toolchain::is_conda_env(home) {
                    for (key, value) in crate::toolchain::conda_env_vars(home) {
                        insert_env(&mut env_map, key, value);
                    }
                    shell_setup = crate::toolchain::conda_activation(home);
                } else if python.is_venv {
                    insert_env(
                        &mut env_map,
                        "VIRTUAL_ENV",
                        home.to_string_lossy().into_owned(),
                    );
                }
            }
        }
        "go" => {
            let go_res = resolve_runtime("go", service, project, toolchains);
            runtime_label = go_res.display_label();
            if let Some(ref tc) = go_res.toolchain {
                let home = PathBuf::from(normalize_home_dir(&tc.home_path));
                if let Some(goroot) = crate::toolchain::go_root_env(&home) {
                    insert_env(&mut env_map, "GOROOT", goroot);
                }
                let bin = home.join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                }
            }
        }
        _ => {}
    }

    // 3. Default ANSI colors & encoding ergonomics
    if service.kind == "node" {
        insert_env(&mut env_map, "FORCE_COLOR", "1".into());
    } else if service.kind == "python" {
        insert_env(&mut env_map, "PYTHONUNBUFFERED", "1".into());
        insert_env(&mut env_map, "PYTHONUTF8", "1".into());
        insert_env(&mut env_map, "PYTHONIOENCODING", "utf-8".into());
        insert_env(&mut env_map, "FORCE_COLOR", "1".into());
        insert_env(&mut env_map, "CLICOLOR_FORCE", "1".into());
    } else if is_java {
        insert_env(&mut env_map, "SPRING_OUTPUT_ANSI_ENABLED", "ALWAYS".into());
    }

    // 4. Build effective JVM args & Spring profile injection (only for main run command, not custom prebuild)
    let mut command_line = command_override
        .unwrap_or(&service.command)
        .trim()
        .to_string();

    if is_java {
        let mut jvm_args = service.jvm_args.trim().to_string();
        if java_default_utf8 && !jvm_args.contains("-Dfile.encoding=") {
            if jvm_args.is_empty() {
                jvm_args = "-Dfile.encoding=UTF-8".to_string();
            } else {
                jvm_args = format!("-Dfile.encoding=UTF-8 {jvm_args}");
            }
        }

        let profile = service.spring_profile.trim();
        if command_override.is_none() && !profile.is_empty() {
            insert_env(&mut env_map, "SPRING_PROFILES_ACTIVE", profile.to_string());
        }

        match service.kind.as_str() {
            "java_maven" => {
                if java_default_utf8 {
                    let cur = env::var("MAVEN_OPTS").unwrap_or_default();
                    if !cur.contains("-Dfile.encoding=") {
                        let merged = if cur.trim().is_empty() {
                            "-Dfile.encoding=UTF-8".to_string()
                        } else {
                            format!("{cur} -Dfile.encoding=UTF-8")
                        };
                        insert_env(&mut env_map, "MAVEN_OPTS", merged);
                    }
                }
                if command_override.is_none() && command_line.contains("spring-boot:run") {
                    if !jvm_args.is_empty()
                        && !command_line.contains("spring-boot.run.jvmArguments")
                    {
                        let escaped = escape_double_quoted_arg(&jvm_args);
                        append_injected_shell_value(
                            &mut command_line,
                            &mut env_map,
                            cfg!(windows),
                            "STACKDOCK_JVM_ARGUMENTS",
                            escaped.clone(),
                            &format!(" \"-Dspring-boot.run.jvmArguments={escaped}\""),
                            " \"-Dspring-boot.run.jvmArguments=%STACKDOCK_JVM_ARGUMENTS%\"",
                        );
                    }
                    if !profile.is_empty() && !command_line.contains("spring-boot.run.profiles") {
                        let escaped = escape_double_quoted_arg(profile);
                        append_injected_shell_value(
                            &mut command_line,
                            &mut env_map,
                            cfg!(windows),
                            "STACKDOCK_SPRING_PROFILES",
                            escaped.clone(),
                            &format!(" \"-Dspring-boot.run.profiles={escaped}\""),
                            " \"-Dspring-boot.run.profiles=%STACKDOCK_SPRING_PROFILES%\"",
                        );
                    }
                } else if !jvm_args.is_empty() {
                    let cur = env_map
                        .get("MAVEN_OPTS")
                        .cloned()
                        .or_else(|| env::var("MAVEN_OPTS").ok())
                        .unwrap_or_default();
                    let extra = if cur.contains("-Dfile.encoding=") {
                        jvm_args
                            .strip_prefix("-Dfile.encoding=UTF-8")
                            .map(str::trim)
                            .unwrap_or(jvm_args.as_str())
                    } else {
                        jvm_args.as_str()
                    };
                    if !extra.is_empty() {
                        let merged = if cur.trim().is_empty() {
                            extra.to_string()
                        } else {
                            format!("{cur} {extra}")
                        };
                        insert_env(&mut env_map, "MAVEN_OPTS", merged);
                    }
                }
            }
            "java_gradle" => {
                let runs_app = command_override.is_none() && is_gradle_run_command(&command_line);
                // GRADLE_OPTS only affects Gradle itself, so application JVM args take another route.
                let gradle_args = if !runs_app {
                    jvm_args.as_str()
                } else if java_default_utf8 {
                    "-Dfile.encoding=UTF-8"
                } else {
                    ""
                };
                if !gradle_args.is_empty() {
                    let cur = env::var("GRADLE_OPTS").unwrap_or_default();
                    let extra = if cur.contains("-Dfile.encoding=") {
                        gradle_args
                            .strip_prefix("-Dfile.encoding=UTF-8")
                            .map(str::trim)
                            .unwrap_or(gradle_args)
                    } else {
                        gradle_args
                    };
                    if !extra.is_empty() {
                        let merged = if cur.trim().is_empty() {
                            extra.to_string()
                        } else {
                            format!("{cur} {extra}")
                        };
                        insert_env(&mut env_map, "GRADLE_OPTS", merged);
                    }
                }
                if command_override.is_none()
                    && command_line.contains("bootRun")
                    && !profile.is_empty()
                    && !command_line.contains("spring.profiles.active")
                {
                    let escaped = escape_double_quoted_arg(profile);
                    append_injected_shell_value(
                        &mut command_line,
                        &mut env_map,
                        cfg!(windows),
                        "STACKDOCK_SPRING_PROFILES",
                        escaped.clone(),
                        &format!(" --args=\"--spring.profiles.active={escaped}\""),
                        " --args=\"--spring.profiles.active=%STACKDOCK_SPRING_PROFILES%\"",
                    );
                }
                // A shared daemon, possibly started by an IDE, would fork the application outside this
                // service's process tree: not stopped, measured or recognized as ours.
                if runs_app && !has_gradle_daemon_flag(&command_line) {
                    command_line.push_str(" --no-daemon");
                }
                let app_args = split_jvm_args(&jvm_args);
                let exports_launch = runs_app;
                if exports_launch || (runs_app && !app_args.is_empty()) {
                    let script = ensure_gradle_init_script(support_dir)?;
                    let escaped_script = escape_double_quoted_arg(&script.to_string_lossy());
                    append_injected_shell_value(
                        &mut command_line,
                        &mut env_map,
                        cfg!(windows),
                        "STACKDOCK_GRADLE_INIT_SCRIPT",
                        escaped_script.clone(),
                        &format!(" --init-script \"{escaped_script}\""),
                        " --init-script \"%STACKDOCK_GRADLE_INIT_SCRIPT%\"",
                    );
                }
                if runs_app && !app_args.is_empty() {
                    insert_env(&mut env_map, "STACKDOCK_APP_JVM_ARGS", app_args.join("\n"));
                }
                if exports_launch {
                    // Gradle only builds; the application then runs directly in our process tree.
                    // Without a script, Gradle has already run the application itself.
                    let launch = gradle_launch_script(support_dir, &service.id);
                    #[cfg(windows)]
                    command_line.push_str(
                        " && if exist \"%STACKDOCK_LAUNCH_SCRIPT%\" call \"%STACKDOCK_LAUNCH_SCRIPT%\"",
                    );
                    #[cfg(not(windows))]
                    command_line.push_str(
                        " && if [ -f \"$STACKDOCK_LAUNCH_SCRIPT\" ]; then exec /bin/sh \"$STACKDOCK_LAUNCH_SCRIPT\"; fi",
                    );
                    insert_env(
                        &mut env_map,
                        "STACKDOCK_LAUNCH_SCRIPT",
                        launch.to_string_lossy().into_owned(),
                    );
                }
            }
            "java_jar" if command_override.is_none() => {
                let has_jar_flag = command_line.find(" -jar ");
                let mut extra = Vec::new();
                if !jvm_args.is_empty() {
                    if cfg!(windows) && has_jar_flag.is_some() {
                        insert_env(&mut env_map, "STACKDOCK_JAR_JVM_ARGS", jvm_args.clone());
                        extra.push("%STACKDOCK_JAR_JVM_ARGS%".into());
                    } else {
                        extra.push(jvm_args);
                    }
                }
                if !profile.is_empty() && !command_line.contains("spring.profiles.active") {
                    if cfg!(windows) && has_jar_flag.is_some() {
                        let escaped = escape_double_quoted_arg(profile);
                        insert_env(&mut env_map, "STACKDOCK_SPRING_PROFILES", escaped);
                        extra.push(
                            "\"-Dspring.profiles.active=%STACKDOCK_SPRING_PROFILES%\"".into(),
                        );
                    } else {
                        let needs_quote = profile.chars().any(|c| {
                            c.is_whitespace()
                                || matches!(
                                    c,
                                    '"' | '\''
                                        | '$'
                                        | '`'
                                        | '&'
                                        | '|'
                                        | ';'
                                        | '('
                                        | ')'
                                        | '<'
                                        | '>'
                                        | ','
                                        | '%'
                                        | '^'
                                        | '!'
                                )
                        });
                        if needs_quote {
                            let escaped = escape_double_quoted_arg(profile);
                            extra.push(format!("\"-Dspring.profiles.active={escaped}\""));
                        } else {
                            extra.push(format!("-Dspring.profiles.active={profile}"));
                        }
                    }
                }
                if !extra.is_empty() {
                    let extra_str = extra.join(" ");
                    if let Some(idx) = has_jar_flag {
                        let (head, tail) = command_line.split_at(idx);
                        command_line = format!("{head} {extra_str}{tail}");
                    } else {
                        insert_env(&mut env_map, "JAVA_TOOL_OPTIONS", extra_str);
                    }
                }
            }
            _ => {}
        }
    }

    // 5. User-defined env_json overrides (with {{secret:KEY}} expansion)
    let mut explicit_path = false;
    let env_trimmed = service.env_json.trim();
    if !env_trimmed.is_empty() {
        match serde_json::from_str::<Value>(env_trimmed) {
            Ok(Value::Object(map)) => {
                for (k, v) in map {
                    let key = k.trim();
                    if key.is_empty() {
                        continue;
                    }
                    let raw_val = match v {
                        Value::String(s) => s,
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    let expanded = expand_secret_placeholders(&raw_val, secrets);
                    explicit_path |=
                        key == "PATH" || (cfg!(windows) && key.eq_ignore_ascii_case("PATH"));
                    insert_env(&mut env_map, key.to_string(), expanded);
                }
            }
            Ok(_) => {
                warn!(
                    service_id = %service.id,
                    "ignoring non-object env_json during service launch"
                );
            }
            Err(err) => {
                warn!(
                    service_id = %service.id,
                    error = %err,
                    "ignoring malformed env_json during service launch"
                );
            }
        }
    }

    // 6. Read the effective SDK selection before building the child PATH.
    if matches!(service.kind.as_str(), "python" | "custom") {
        add_android_tools(toolchains, &mut env_map, &mut prepend_paths);
    }
    if !explicit_path && !prepend_paths.is_empty() {
        if let Some(existing) = env::var_os("PATH") {
            prepend_paths.extend(env::split_paths(&existing));
        }
        if let Some(joined) = join_paths_resilient(&prepend_paths) {
            insert_env(&mut env_map, "PATH", joined);
        }
    }

    Ok(PreparedLaunch {
        command_line,
        working_dir,
        env_overrides: env_map.into_iter().collect(),
        resolved_jdk_label,
        runtime_label,
        shell_setup,
    })
}
