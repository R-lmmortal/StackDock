use super::*;
#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub command_line: String,
    pub working_dir: PathBuf,
    pub env_overrides: Vec<(String, String)>,
    pub resolved_jdk_label: Option<String>,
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
    let mut env_map: HashMap<String, String> = HashMap::new();
    let mut prepend_paths: Vec<PathBuf> = Vec::new();
    let mut resolved_jdk_label: Option<String> = None;

    // 1. Resolve JDK (3-tier priority: service > project > global default > system PATH)
    if is_java {
        let jdk_res = resolve_effective_jdk(service, project, toolchains);
        resolved_jdk_label = jdk_res.display_label();
        if let Some(ref jdk) = jdk_res.toolchain {
            let jdk_home = PathBuf::from(&jdk.home_path);
            env_map.insert("JAVA_HOME".into(), jdk.home_path.clone());
            let bin = jdk_home.join("bin");
            if bin.is_dir() {
                prepend_paths.push(bin);
            }
        }
    }

    // 2. Resolve Maven / Gradle / Node build toolchains
    match service.kind.as_str() {
        "java_maven" => {
            let mvn_res = resolve_build_toolchain("maven", project, toolchains);
            if let Some(ref tc) = mvn_res.toolchain {
                env_map.insert("MAVEN_HOME".into(), tc.home_path.clone());
                env_map.insert("M2_HOME".into(), tc.home_path.clone());
                let bin = PathBuf::from(&tc.home_path).join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                }
            }
        }
        "java_gradle" => {
            let gr_res = resolve_build_toolchain("gradle", project, toolchains);
            if let Some(ref tc) = gr_res.toolchain {
                env_map.insert("GRADLE_HOME".into(), tc.home_path.clone());
                let bin = PathBuf::from(&tc.home_path).join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                }
            }
        }
        "node" => {
            let node_res = resolve_build_toolchain("node", project, toolchains);
            if let Some(ref tc) = node_res.toolchain {
                let home = PathBuf::from(&tc.home_path);
                let bin = home.join("bin");
                if bin.is_dir() {
                    prepend_paths.push(bin);
                } else if home.is_dir() {
                    prepend_paths.push(home);
                }
            }
        }
        "python" => {
            // 1) Project-local virtualenv (.venv / venv / .conda) takes highest priority.
            if let Some(venv) =
                crate::toolchain::find_local_python_venv(&working_dir, Path::new(&service.root_dir))
            {
                env_map.insert("VIRTUAL_ENV".into(), venv.to_string_lossy().into_owned());
                #[cfg(windows)]
                let venv_bin = venv.join("Scripts");
                #[cfg(not(windows))]
                let venv_bin = venv.join("bin");
                if venv_bin.is_dir() {
                    prepend_paths.push(venv_bin);
                }
                prepend_paths.push(venv);
            }
            // 2) Global default registered Python toolchain follows after any local venv.
            let py_res = resolve_build_toolchain("python", project, toolchains);
            if let Some(ref tc) = py_res.toolchain {
                let home = PathBuf::from(&tc.home_path);
                #[cfg(windows)]
                let scripts = home.join("Scripts");
                #[cfg(not(windows))]
                let scripts = home.join("bin");
                if scripts.is_dir() {
                    prepend_paths.push(scripts);
                }
                if home.is_dir() {
                    prepend_paths.push(home);
                }
            }
        }
        _ => {}
    }

    // 3. Build child PATH (prepend tool bins ahead of existing PATH)
    if !prepend_paths.is_empty() {
        let mut all_paths = prepend_paths;
        if let Some(existing) = env::var_os("PATH") {
            all_paths.extend(env::split_paths(&existing));
        }
        if let Ok(joined) = env::join_paths(&all_paths) {
            env_map.insert("PATH".into(), joined.to_string_lossy().into_owned());
        }
    }

    // 4. Default ANSI colors & encoding ergonomics
    if service.kind == "node" {
        env_map.insert("FORCE_COLOR".into(), "1".into());
    } else if service.kind == "python" {
        env_map.insert("PYTHONUNBUFFERED".into(), "1".into());
        env_map.insert("PYTHONUTF8".into(), "1".into());
        env_map.insert("PYTHONIOENCODING".into(), "utf-8".into());
        env_map.insert("FORCE_COLOR".into(), "1".into());
        env_map.insert("CLICOLOR_FORCE".into(), "1".into());
    } else if is_java {
        env_map.insert("SPRING_OUTPUT_ANSI_ENABLED".into(), "ALWAYS".into());
    }

    // 5. Build effective JVM args & Spring profile injection (only for main run command, not custom prebuild)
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
            env_map.insert("SPRING_PROFILES_ACTIVE".into(), profile.to_string());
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
                        env_map.insert("MAVEN_OPTS".into(), merged);
                    }
                }
                if command_override.is_none() && command_line.contains("spring-boot:run") {
                    if !jvm_args.is_empty()
                        && !command_line.contains("spring-boot.run.jvmArguments")
                    {
                        command_line
                            .push_str(&format!(" \"-Dspring-boot.run.jvmArguments={jvm_args}\""));
                    }
                    if !profile.is_empty() && !command_line.contains("spring-boot.run.profiles") {
                        command_line.push_str(&format!(" -Dspring-boot.run.profiles={profile}"));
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
                        env_map.insert("MAVEN_OPTS".into(), merged);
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
                    let merged = if cur.trim().is_empty() {
                        gradle_args.to_string()
                    } else {
                        format!("{cur} {gradle_args}")
                    };
                    env_map.insert("GRADLE_OPTS".into(), merged);
                }
                if command_override.is_none()
                    && command_line.contains("bootRun")
                    && !profile.is_empty()
                    && !command_line.contains("spring.profiles.active")
                {
                    command_line
                        .push_str(&format!(" --args=\"--spring.profiles.active={profile}\""));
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
                    command_line.push_str(&format!(" --init-script \"{}\"", script.display()));
                }
                if runs_app && !app_args.is_empty() {
                    env_map.insert("STACKDOCK_APP_JVM_ARGS".into(), app_args.join("\n"));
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
                    env_map.insert(
                        "STACKDOCK_LAUNCH_SCRIPT".into(),
                        launch.to_string_lossy().into_owned(),
                    );
                }
            }
            "java_jar" if command_override.is_none() => {
                let mut extra = Vec::new();
                if !jvm_args.is_empty() {
                    extra.push(jvm_args);
                }
                if !profile.is_empty() && !command_line.contains("spring.profiles.active") {
                    extra.push(format!("-Dspring.profiles.active={profile}"));
                }
                if !extra.is_empty() {
                    let extra_str = extra.join(" ");
                    if let Some(idx) = command_line.find(" -jar ") {
                        let (head, tail) = command_line.split_at(idx);
                        command_line = format!("{head} {extra_str}{tail}");
                    } else {
                        env_map.insert("JAVA_TOOL_OPTIONS".into(), extra_str);
                    }
                }
            }
            _ => {}
        }
    }

    // 6. User-defined env_json overrides (with {{secret:KEY}} expansion)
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
                    env_map.insert(key.to_string(), expanded);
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

    Ok(PreparedLaunch {
        command_line,
        working_dir,
        env_overrides: env_map.into_iter().collect(),
        resolved_jdk_label,
    })
}
