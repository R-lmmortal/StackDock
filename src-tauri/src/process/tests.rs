use super::*;
use crate::models::{ProjectCreateIn, ServiceCreateIn};
use crate::secrets::InMemorySecretStore;

#[test]
fn native_python_logs_keep_explicit_levels_without_ansi_colors() {
    let pm = ProcessManager::new(200, PathBuf::new());
    pm.set_native_console(true);
    let samples = [
        (
            "2026-12-22 15:34:39.874 | INFO     | main:10 - 0 errors",
            "info",
        ),
        (
            "2026-12-22 15:34:39.874 | WARNING  | main:11 - 重试",
            "warn",
        ),
        (
            "2026-12-22 15:34:39.874 | ERROR    | main:12 - 失败",
            "error",
        ),
        ("[CRITICAL] disk full", "error"),
        ("ValueError: invalid literal", "error"),
        ("2026-12-22 15:35:00 ModuleNotFoundError: missing", "error"),
        ("Traceback (most recent call last):", "error"),
        ("[警告] 服务繁忙", "warn"),
        ("[错误] 请求失败", "error"),
        ("[信息] 任务完成，错误数 0", "info"),
        ("{\"error\":null,\"warning\":false}", "info"),
    ];
    for (line, _) in samples {
        pm.append_output("log", "stderr", line.into(), None);
    }
    let logs = pm.get_logs("log", None);
    assert_eq!(logs.len(), samples.len());
    for (entry, (line, expected)) in logs.iter().zip(samples) {
        assert_eq!(entry.text, line);
        assert_eq!(entry.level, expected, "{line}");
    }
}

#[test]
fn levels_need_a_level_marker_not_just_the_word() {
    for (line, expected) in [
        ("error[E0382]: borrow of moved value: `x`", "error"),
        ("ERROR-1001 bad token", "error"),
        ("ERROR(main): lost connection", "error"),
        ("src/a.ts(1,2): error TS2322: Type 'x'", "error"),
        ("12:00:01 ERROR: lost connection", "error"),
        ("django.db.utils.OperationalError: no such table", "error"),
        ("java.lang.IllegalStateException: closed", "error"),
        ("Uncaught TypeError: x is not a function", "error"),
        ("WARN[0000] cache is slow", "warn"),
        ("warning: unused variable: `x`", "warn"),
        ("2026-12-22 12:00:00,123 - WARNING - slow", "warn"),
        ("Build finished with no error", "info"),
        ("Found 0 error", "info"),
        ("Finished with 1 warning", "info"),
        ("Errors: 0", "info"),
        ("12:00:01 INFO last error: none", "info"),
        ("Handled ValueError: fallback used", "info"),
    ] {
        assert_eq!(classify_log_level("stdout", line), expected, "{line}");
    }
}

#[test]
fn native_stderr_keeps_colors_and_does_not_imply_a_warning() {
    let pm = ProcessManager::new(200, PathBuf::new());
    let sample = "\x1b[32m[页面完成]\x1b[0m";
    pm.append_output("log", "stderr", sample.into(), None);
    pm.set_native_console(true);
    pm.append_output("log", "stderr", sample.into(), None);
    pm.append_output("log", "stderr", "\x1b[31mERROR failed\x1b[0m".into(), None);
    let logs = pm.get_logs("log", None);
    assert_eq!(logs[0].level, "warn");
    assert_eq!(logs[1].text, sample);
    assert_eq!(logs[1].level, "info");
    assert_eq!(logs[1].stream, "stderr");
    assert_eq!(logs[2].level, "error");
}

#[test]
fn decodes_utf8_and_falls_back_to_gbk_cleanly() {
    let utf8 = "启动成功：服务监听 8080\r\n".as_bytes();
    assert_eq!(decode_output_bytes(utf8), "启动成功：服务监听 8080");

    let (gbk_bytes, _, had_errors) = encoding_rs::GBK.encode("系统找不到指定的路径\r\n");
    assert!(!had_errors);
    assert!(std::str::from_utf8(&gbk_bytes).is_err());
    assert_eq!(decode_output_bytes(&gbk_bytes), "系统找不到指定的路径");
}

#[test]
fn ring_buffer_evicts_oldest_lines_when_capacity_exceeded() {
    let mut ring = RingLogBuffer::new(3);
    ring.push("stdout", "info", "line 1".into());
    ring.push("stdout", "info", "line 2".into());
    ring.push("stdout", "info", "line 3".into());
    ring.push("stdout", "warn", "line 4".into());
    ring.push("stderr", "error", "line 5".into());

    assert_eq!(ring.len(), 3);
    let tail = ring.tail(10);
    assert_eq!(tail.len(), 3);
    assert_eq!(tail[0].seq, 3);
    assert_eq!(tail[0].text, "line 3");
    assert_eq!(tail[2].seq, 5);
    assert_eq!(tail[2].text, "line 5");
}

#[test]
fn extracts_urls_and_ports_from_vite_and_spring_logs() {
    let vite_line = "  \x1b[32m➜\x1b[0m  Local:   \x1b[36mhttp://localhost:5173/\x1b[0m";
    let (urls1, ports1) = extract_urls_and_ports(vite_line);
    assert_eq!(urls1, vec!["http://localhost:5173/"]);
    assert_eq!(ports1, vec![5173]);

    let tomcat_line =
        "2026-04-01 INFO o.s.b.w.e.t.TomcatWebServer : Tomcat started on port(s): 8081 (http)";
    let (urls2, ports2) = extract_urls_and_ports(tomcat_line);
    assert_eq!(ports2, vec![8081]);
    assert_eq!(urls2, vec!["http://localhost:8081"]);

    let netty_line = "Netty started on port 9090";
    let (urls3, ports3) = extract_urls_and_ports(netty_line);
    assert_eq!(ports3, vec![9090]);
    assert_eq!(urls3, vec!["http://localhost:9090"]);

    let all_iface = "Listening on http://0.0.0.0:3000";
    let (urls4, ports4) = extract_urls_and_ports(all_iface);
    assert_eq!(urls4, vec!["http://localhost:3000"]);
    assert_eq!(ports4, vec![3000]);
}

fn test_service(db: &Database, dir: &Path, kind: &str, command: &str, jvm_args: &str) -> Service {
    let dir = dir.to_string_lossy();
    let project = db
        .create_project(serde_json::from_value(json!({ "name": "p", "root_dir": dir })).unwrap())
        .unwrap();
    db.create_service(
        serde_json::from_value(json!({
            "project_id": project.id, "name": "svc", "kind": kind, "root_dir": dir,
            "working_dir": dir, "command": command, "jvm_args": jvm_args,
        }))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn gradle_run_passes_jvm_args_to_application_process() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let secrets = InMemorySecretStore::new();
    let svc = test_service(
        &db,
        tmp.path(),
        "java_gradle",
        "gradlew.bat :api:bootRun",
        "-Xmx512m \"-Ddemo=a b\"",
    );
    let prepare = |command_override| {
        let launch = prepare_service_launch(
            &svc,
            None,
            &[],
            &secrets,
            true,
            command_override,
            tmp.path(),
        )
        .unwrap();
        let env: HashMap<String, String> = launch.env_overrides.into_iter().collect();
        (launch.command_line, env)
    };

    let (command, env) = prepare(None);
    let script = tmp.path().join("gradle-run.init.gradle");
    assert!(script.is_file());
    if cfg!(windows) {
        assert!(command.contains("--init-script \"%STACKDOCK_GRADLE_INIT_SCRIPT%\""));
        assert_eq!(
            env["STACKDOCK_GRADLE_INIT_SCRIPT"],
            escape_windows_double_quoted(&script.to_string_lossy())
        );
    } else {
        assert!(command.contains(&format!("--init-script \"{}\"", script.display())));
    }
    assert_eq!(
        env["STACKDOCK_APP_JVM_ARGS"],
        "-Dfile.encoding=UTF-8\n-Xmx512m\n-Ddemo=a b"
    );
    assert!(!env["GRADLE_OPTS"].contains("-Xmx512m"));
    // The application must stay inside the service's own process tree.
    assert!(command.contains(":api:bootRun --no-daemon "));
    assert!(has_gradle_daemon_flag("gradlew.bat bootRun --daemon"));
    // ... and run without Gradle in between, so that it can be stopped cleanly.
    if cfg!(windows) {
        assert!(command.ends_with("call \"%STACKDOCK_LAUNCH_SCRIPT%\""));
        assert!(env["STACKDOCK_LAUNCH_SCRIPT"].ends_with(&format!("{}.cmd", svc.id)));
    } else {
        assert!(command.ends_with("exec /bin/sh \"$STACKDOCK_LAUNCH_SCRIPT\"; fi"));
        assert!(env["STACKDOCK_LAUNCH_SCRIPT"].ends_with(&format!("{}.sh", svc.id)));
    }

    // Build actions do not fork the application, so they are left alone.
    let (command, env) = prepare(Some("gradlew.bat :api:assemble"));
    assert_eq!(command, "gradlew.bat :api:assemble");
    assert!(!env.contains_key("STACKDOCK_APP_JVM_ARGS"));
}

#[test]
fn formats_and_exports_service_logs_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let pm = ProcessManager::new(100, tmp.path().to_path_buf());
    pm.append_log_line(
        "svc-log",
        "stdout",
        "\x1b[32mINFO\x1b[0m Server ready at http://localhost:8080".into(),
    );
    pm.append_log_line("svc-log", "stderr", "WARN low heap".into());

    let out_file = tmp.path().join("demo.log");
    let count = pm.export_service_logs("svc-log", &out_file, true).unwrap();
    assert_eq!(count, 2);

    let content = fs::read_to_string(&out_file).unwrap();
    assert!(content.contains("[stdout/info] INFO Server ready at http://localhost:8080"));
    assert!(content.contains("[stderr/warn] WARN low heap"));
    assert!(!content.contains("\x1b[32m"));
}

#[tokio::test]
async fn tcp_port_readiness_probe_detects_open_listener() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(is_local_tcp_port_open(port).await);
    drop(listener);
}

#[test]
fn derives_multi_module_build_commands_and_detects_jar_and_source_staleness() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("demo-app/src/main/java")).unwrap();
    fs::create_dir_all(root.join("start/build/libs")).unwrap();

    let gradle_svc = Service {
        id: "s-start".into(),
        project_id: "p1".into(),
        name: "start".into(),
        kind: "java_gradle".into(),
        root_dir: root.to_string_lossy().into_owned(),
        working_dir: root.to_string_lossy().into_owned(),
        module_name: ":start".into(),
        command: "gradlew.bat :start:bootRun".into(),
        pre_command: "gradlew.bat :start:assemble -x test".into(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(8787),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    assert_eq!(
        derive_build_command(&gradle_svc, "refresh_deps").as_deref(),
        Some("gradlew.bat :start:assemble -x test --refresh-dependencies")
    );
    assert_eq!(
        derive_build_command(&gradle_svc, "clean").as_deref(),
        Some("gradlew.bat clean :start:assemble -x test")
    );
    assert_eq!(
        derive_build_command(&gradle_svc, "package").as_deref(),
        Some("gradlew.bat :start:bootJar -x test")
    );

    let past_start = SystemTime::now() - Duration::from_secs(10);

    // 1. Sibling module source change detected
    fs::write(
        root.join("demo-app/src/main/java/OrderService.java"),
        "class OrderService {}",
    )
    .unwrap();
    let (k1, r1) = detect_service_staleness(&gradle_svc, past_start).unwrap();
    assert_eq!(k1, "source");
    assert!(r1.contains("demo-app"));

    // 2. Output JAR update detected with higher priority than source
    fs::write(root.join("start/build/libs/start-1.0.jar"), b"jar").unwrap();
    let (k2, _) = detect_service_staleness(&gradle_svc, past_start).unwrap();
    assert_eq!(k2, "jar");

    // 3. Gradle dependency manifest change detected with highest priority
    fs::write(root.join("demo-app/build.gradle"), "dependencies {}").unwrap();
    let (k3, _) = detect_service_staleness(&gradle_svc, past_start).unwrap();
    assert_eq!(k3, "deps");
}

#[test]
fn python_launcher_activates_venv_sets_utf8_and_classifies_uvicorn_stderr() {
    let tmp = tempfile::tempdir().unwrap();
    let py_dir = tmp.path().join("fastapi-svc");
    fs::create_dir_all(&py_dir).unwrap();
    let venv = py_dir.join(".venv");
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
    fs::write(py_dir.join("uv.lock"), "version = 1\n").unwrap();

    let svc = Service {
        id: "svc-py".into(),
        project_id: "proj-py".into(),
        name: "fastapi-svc".into(),
        kind: "python".into(),
        root_dir: py_dir.to_string_lossy().to_string(),
        working_dir: py_dir.to_string_lossy().to_string(),
        module_name: String::new(),
        command: "uv run uvicorn app.main:app --reload --port 8000".into(),
        pre_command: String::new(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(8000),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    let secrets = crate::secrets::InMemorySecretStore::new();
    let launch = prepare_service_launch(&svc, None, &[], &secrets, true, None, tmp.path()).unwrap();
    let envs: HashMap<String, String> = launch.env_overrides.into_iter().collect();
    assert_eq!(envs.get("PYTHONUNBUFFERED").map(String::as_str), Some("1"));
    assert_eq!(envs.get("PYTHONUTF8").map(String::as_str), Some("1"));
    assert_eq!(
        envs.get("PYTHONIOENCODING").map(String::as_str),
        Some("utf-8")
    );
    assert_eq!(
        envs.get("VIRTUAL_ENV").map(String::as_str),
        Some(venv.to_string_lossy().as_ref())
    );
    assert_eq!(
        derive_build_command(&svc, "prebuild").as_deref(),
        Some("uv sync")
    );
    assert_eq!(
        derive_build_command(&svc, "package").as_deref(),
        Some("uv build")
    );

    // Uvicorn prints INFO lines to stderr — must stay `info`, while tracebacks must become `error`.
    assert_eq!(
        classify_log_level(
            "stderr",
            "INFO:     Uvicorn running on http://127.0.0.1:8000 (Press CTRL+C to quit)"
        ),
        "info"
    );
    assert_eq!(
        classify_log_level("stderr", "Traceback (most recent call last):"),
        "error"
    );
    let (urls, ports) = extract_urls_and_ports(
        "INFO:     Uvicorn running on http://0.0.0.0:8000 (Press CTRL+C to quit)",
    );
    assert_eq!(urls, vec!["http://localhost:8000"]);
    assert_eq!(ports, vec![8000]);
}

#[test]
fn classifies_english_and_chinese_system_and_stream_log_levels() {
    // English & Chinese system failure / warning / info lines
    assert_eq!(
        classify_log_level(
            "system",
            "✖ Launch failed: Working directory does not exist"
        ),
        "error"
    );
    assert_eq!(
        classify_log_level("system", "✖ Service \"api\" crashed (exit=1)"),
        "error"
    );
    assert_eq!(
        classify_log_level("system", "✖ 启动失败：目录不存在"),
        "error"
    );
    assert_eq!(
        classify_log_level("system", "⚠ Wait timed out for port 8080"),
        "warn"
    );
    assert_eq!(
        classify_log_level("system", "■ Service \"api\" stopped"),
        "info"
    );

    // Application stdout / stderr levels
    assert_eq!(
        classify_log_level("stdout", "2026-01-01 ERROR failed"),
        "error"
    );
    assert_eq!(
        classify_log_level("stdout", "npm ERR! missing script: dev"),
        "error"
    );
    assert_eq!(
        classify_log_level("stdout", "Caused by: java.io.IOException"),
        "error"
    );
    assert_eq!(
        classify_log_level("stdout", "[WARNING] deprecated option"),
        "warn"
    );
    assert_eq!(
        classify_log_level(
            "stderr",
            "Picked up JAVA_TOOL_OPTIONS: -Dfile.encoding=UTF-8"
        ),
        "info"
    );
    assert_eq!(
        classify_log_level("stderr", "unstructured stderr notice"),
        "warn"
    );

    // IPv6 URL normalization, OSC ANSI stripping, and trailing punctuation cleanup
    let osc = "\x1b]0;dev server\x07Listening on http://[::1]:5173/api, ready.";
    assert_eq!(
        strip_ansi(osc),
        "Listening on http://[::1]:5173/api, ready."
    );
    let (urls, ports) = extract_urls_and_ports(osc);
    assert_eq!(urls, vec!["http://localhost:5173/api"]);
    assert_eq!(ports, vec![5173]);
}

#[test]
fn prepare_launch_assembles_maven_jar_jdk_secrets_and_handles_malformed_env() {
    let tmp = tempfile::tempdir().unwrap();
    let jdk_home = tmp.path().join("jdk-21");
    fs::create_dir_all(jdk_home.join("bin")).unwrap();
    let mvn_home = tmp.path().join("maven-3.9");
    fs::create_dir_all(mvn_home.join("bin")).unwrap();

    let toolchains = vec![
        Toolchain {
            id: "jdk21".into(),
            kind: "jdk".into(),
            name: "JDK 21".into(),
            version: "21.0.5".into(),
            home_path: jdk_home.to_string_lossy().into_owned(),
            is_default: true,
            created_at: String::new(),
            updated_at: String::new(),
        },
        Toolchain {
            id: "mvn39".into(),
            kind: "maven".into(),
            name: "Maven 3.9".into(),
            version: "3.9.9".into(),
            home_path: mvn_home.to_string_lossy().into_owned(),
            is_default: true,
            created_at: String::new(),
            updated_at: String::new(),
        },
    ];
    let secrets = InMemorySecretStore::new();
    secrets.set("DB_PASS", "s3cr3t").unwrap();

    let mut svc = Service {
        id: "s-mvn".into(),
        project_id: "p1".into(),
        name: "order-api".into(),
        kind: "java_maven".into(),
        root_dir: tmp.path().to_string_lossy().into_owned(),
        working_dir: tmp.path().to_string_lossy().into_owned(),
        module_name: "services/order api".into(),
        command: "\"./my tools/mvnw\" spring-boot:run".into(),
        pre_command: String::new(),
        jdk_id: Some("jdk21".into()),
        runtime_id: None,
        jvm_args: "-Xmx512m".into(),
        spring_profile: "dev".into(),
        env_json: r#"{"DB_PASS":"{{secret:DB_PASS}}","MISSING":"{{secret:NONE}}","PORT_NUM":8080}"#
            .into(),
        expected_port: Some(8080),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    let launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, tmp.path()).unwrap();
    let env: HashMap<String, String> = launch.env_overrides.into_iter().collect();
    assert_eq!(
        env.get("JAVA_HOME").map(String::as_str),
        Some(jdk_home.to_string_lossy().as_ref())
    );
    assert_eq!(
        env.get("MAVEN_HOME").map(String::as_str),
        Some(mvn_home.to_string_lossy().as_ref())
    );
    assert_eq!(
        env.get("SPRING_PROFILES_ACTIVE").map(String::as_str),
        Some("dev")
    );
    assert_eq!(env.get("DB_PASS").map(String::as_str), Some("s3cr3t"));
    assert_eq!(
        env.get("MISSING").map(String::as_str),
        Some("{{secret:NONE}}")
    );
    assert_eq!(env.get("PORT_NUM").map(String::as_str), Some("8080"));
    if cfg!(windows) {
        assert!(launch
            .command_line
            .contains("\"-Dspring-boot.run.jvmArguments=%STACKDOCK_JVM_ARGUMENTS%\""));
        assert_eq!(
            env.get("STACKDOCK_JVM_ARGUMENTS").map(String::as_str),
            Some("-Dfile.encoding=UTF-8 -Xmx512m")
        );
        assert!(launch
            .command_line
            .contains("-Dspring-boot.run.profiles=%STACKDOCK_SPRING_PROFILES%"));
        assert_eq!(
            env.get("STACKDOCK_SPRING_PROFILES").map(String::as_str),
            Some("dev")
        );
    } else {
        assert!(launch
            .command_line
            .contains("\"-Dspring-boot.run.jvmArguments=-Dfile.encoding=UTF-8 -Xmx512m\""));
        assert!(launch
            .command_line
            .contains("-Dspring-boot.run.profiles=dev"));
    }
    assert!(env["PATH"].starts_with(&jdk_home.join("bin").to_string_lossy().to_string()));

    // Prebuild must not duplicate -Dfile.encoding=UTF-8 in MAVEN_OPTS
    let prebuild = prepare_service_launch(
        &svc,
        None,
        &toolchains,
        &secrets,
        true,
        Some("mvn compile"),
        tmp.path(),
    )
    .unwrap();
    let pre_env: HashMap<String, String> = prebuild.env_overrides.into_iter().collect();
    assert_eq!(
        pre_env["MAVEN_OPTS"].matches("-Dfile.encoding=").count(),
        1,
        "MAVEN_OPTS must not duplicate -Dfile.encoding: {}",
        pre_env["MAVEN_OPTS"]
    );

    // Quoted tool path and spaced module name in derive_build_command
    assert_eq!(
        derive_build_command(&svc, "clean").as_deref(),
        Some("\"./my tools/mvnw\" clean -pl \"services/order api\" -am install -DskipTests")
    );

    // JAR service with quoted jar name containing spaces + malformed env_json resilience
    svc.kind = "java_jar".into();
    svc.command = "java -jar \"my app 1.0.jar\"".into();
    svc.env_json = "{corrupt".into();
    let jar_launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, tmp.path()).unwrap();
    if cfg!(windows) {
        let jar_env: HashMap<String, String> = jar_launch.env_overrides.iter().cloned().collect();
        assert!(jar_launch
            .command_line
            .contains("%STACKDOCK_JAR_JVM_ARGS% \"-Dspring.profiles.active=%STACKDOCK_SPRING_PROFILES%\" -jar \"my app 1.0.jar\""));
        assert_eq!(
            jar_env.get("STACKDOCK_JAR_JVM_ARGS").map(String::as_str),
            Some("-Dfile.encoding=UTF-8 -Xmx512m")
        );
        assert_eq!(
            jar_env.get("STACKDOCK_SPRING_PROFILES").map(String::as_str),
            Some("dev")
        );
    } else {
        assert!(jar_launch.command_line.contains(
            "-Dfile.encoding=UTF-8 -Xmx512m -Dspring.profiles.active=dev -jar \"my app 1.0.jar\""
        ));
    }

    let past = SystemTime::now() - Duration::from_secs(10);
    fs::write(tmp.path().join("my app 1.0.jar"), b"jar").unwrap();
    let (stale_kind, stale_reason) = detect_service_staleness(&svc, past).unwrap();
    assert_eq!(stale_kind, "jar");
    assert!(stale_reason.contains("my app 1.0.jar"));
}

#[test]
fn prepare_launch_escapes_shell_args_normalizes_homes_and_preserves_valid_path_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let jdk_home = tmp.path().join("jdk-21");
    let mvn_home = tmp.path().join("maven-3.9");
    let py_venv = tmp.path().join("registered-venv");
    let support_dir = tmp.path().join("support $HOME dir");
    fs::create_dir_all(jdk_home.join("bin")).unwrap();
    fs::create_dir_all(mvn_home.join("bin")).unwrap();
    fs::create_dir_all(py_venv.join("bin")).unwrap();
    fs::write(py_venv.join("pyvenv.cfg"), "home = /usr/bin\n").unwrap();
    fs::create_dir_all(&support_dir).unwrap();

    let toolchains = vec![
        Toolchain {
            id: "jdk-21".into(),
            kind: "jdk".into(),
            name: "JDK 21".into(),
            version: "21".into(),
            // Trailing separator must be stripped so %JAVA_HOME%\bin never gets double/trailing slash issues.
            home_path: format!("{}/", jdk_home.display()),
            is_default: true,
            created_at: String::new(),
            updated_at: String::new(),
        },
        Toolchain {
            id: "mvn-3".into(),
            kind: "maven".into(),
            name: "Maven 3".into(),
            version: "3.9".into(),
            home_path: format!("{}/", mvn_home.display()),
            is_default: true,
            created_at: String::new(),
            updated_at: String::new(),
        },
        Toolchain {
            id: "py-venv".into(),
            kind: "python".into(),
            name: "Python Venv".into(),
            version: "3.12".into(),
            home_path: format!("{}/", py_venv.display()),
            is_default: true,
            created_at: String::new(),
            updated_at: String::new(),
        },
    ];
    let secrets = InMemorySecretStore::new();

    // 1. Maven: multi-profile (`dev,local`) is quoted, inner quotes and `$` in jvm_args are escaped,
    //    and trailing slash is stripped from JAVA_HOME / MAVEN_HOME.
    let mut svc = Service {
        id: "svc-esc".into(),
        project_id: "p1".into(),
        name: "api".into(),
        kind: "java_maven".into(),
        root_dir: tmp.path().to_string_lossy().into_owned(),
        working_dir: tmp.path().to_string_lossy().into_owned(),
        module_name: "services/order$api".into(),
        command: "mvn spring-boot:run".into(),
        pre_command: String::new(),
        jdk_id: Some("jdk-21".into()),
        runtime_id: None,
        jvm_args: r#"-Xmx512m -Dapp.dir="my dir" -Dtag=$HOME"#.into(),
        spring_profile: "dev,local".into(),
        env_json: "{}".into(),
        expected_port: None,
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let mvn_launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, &support_dir)
            .unwrap();
    let mvn_env: HashMap<String, String> = mvn_launch.env_overrides.into_iter().collect();
    assert_eq!(
        mvn_env.get("JAVA_HOME").map(String::as_str),
        Some(jdk_home.to_string_lossy().as_ref())
    );
    assert_eq!(
        mvn_env.get("MAVEN_HOME").map(String::as_str),
        Some(mvn_home.to_string_lossy().as_ref())
    );
    if cfg!(windows) {
        assert!(
            mvn_launch
                .command_line
                .contains("\"-Dspring-boot.run.profiles=%STACKDOCK_SPRING_PROFILES%\""),
            "Windows profiles must be passed through the environment: {}",
            mvn_launch.command_line
        );
        assert_eq!(
            mvn_env.get("STACKDOCK_SPRING_PROFILES").map(String::as_str),
            Some("dev,local")
        );
        assert!(
            mvn_launch
                .command_line
                .contains("\"-Dspring-boot.run.jvmArguments=%STACKDOCK_JVM_ARGUMENTS%\""),
            "Windows JVM args must be passed through the environment: {}",
            mvn_launch.command_line
        );
        assert!(
            mvn_env
                .get("STACKDOCK_JVM_ARGUMENTS")
                .is_some_and(|v| v.contains(r#"\"my dir\""#)),
            "embedded quotes in jvmArguments must stay escaped in the env value: {:?}",
            mvn_env.get("STACKDOCK_JVM_ARGUMENTS")
        );
    } else {
        assert!(
            mvn_launch
                .command_line
                .contains("\"-Dspring-boot.run.profiles=dev,local\""),
            "multi-profile must be quoted to survive Windows cmd.exe comma splitting: {}",
            mvn_launch.command_line
        );
        assert!(
            mvn_launch.command_line.contains(r#"\"my dir\""#),
            "embedded quotes in jvmArguments must be escaped: {}",
            mvn_launch.command_line
        );
    }
    #[cfg(not(windows))]
    assert!(
        mvn_launch.command_line.contains(r"\$HOME"),
        "POSIX dollar sign in jvmArguments must be escaped: {}",
        mvn_launch.command_line
    );

    // derive_build_command must quote and escape module names with shell metacharacters.
    let clean_cmd = derive_build_command(&svc, "clean").unwrap();
    #[cfg(windows)]
    assert!(
        clean_cmd.contains(r#"-pl "services/order$api""#),
        "module name with $ must be quoted in -pl: {clean_cmd}"
    );
    #[cfg(not(windows))]
    assert!(
        clean_cmd.contains(r#"-pl "services/order\$api""#),
        "module name with $ must be escaped in -pl: {clean_cmd}"
    );

    // 2. Gradle: `--init-script` escapes `$` in support_dir on POSIX and quotes profile cleanly.
    svc.kind = "java_gradle".into();
    svc.command = "./gradlew bootRun".into();
    let gradle_launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, &support_dir)
            .unwrap();
    #[cfg(not(windows))]
    assert!(
        gradle_launch.command_line.contains(r"support \$HOME dir"),
        "Gradle --init-script path must escape POSIX $: {}",
        gradle_launch.command_line
    );
    if cfg!(windows) {
        let gradle_env: HashMap<String, String> =
            gradle_launch.env_overrides.iter().cloned().collect();
        assert!(gradle_launch
            .command_line
            .contains("--init-script \"%STACKDOCK_GRADLE_INIT_SCRIPT%\""));
        assert!(gradle_launch
            .command_line
            .contains("--args=\"--spring.profiles.active=%STACKDOCK_SPRING_PROFILES%\""));
        assert_eq!(
            gradle_env
                .get("STACKDOCK_SPRING_PROFILES")
                .map(String::as_str),
            Some("dev,local")
        );
        assert!(
            gradle_env
                .get("STACKDOCK_GRADLE_INIT_SCRIPT")
                .is_some_and(|p| p.contains("support $HOME dir")),
            "init-script path with spaces must be stored verbatim in the environment: {:?}",
            gradle_env.get("STACKDOCK_GRADLE_INIT_SCRIPT")
        );
    } else {
        assert!(gradle_launch
            .command_line
            .contains("--args=\"--spring.profiles.active=dev,local\""));
    }

    // 3. java_jar: multi-profile (`dev,local`) is quoted when spliced before `-jar`.
    svc.kind = "java_jar".into();
    svc.command = "java -jar app.jar".into();
    svc.jvm_args = "-Xmx256m".into();
    let jar_launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, &support_dir)
            .unwrap();
    if cfg!(windows) {
        let jar_env: HashMap<String, String> = jar_launch.env_overrides.iter().cloned().collect();
        assert!(
            jar_launch
                .command_line
                .contains("\"-Dspring.profiles.active=%STACKDOCK_SPRING_PROFILES%\" -jar app.jar"),
            "java_jar multi-profile must be quoted: {}",
            jar_launch.command_line
        );
        assert_eq!(
            jar_env.get("STACKDOCK_SPRING_PROFILES").map(String::as_str),
            Some("dev,local")
        );
    } else {
        assert!(
            jar_launch
                .command_line
                .contains("\"-Dspring.profiles.active=dev,local\" -jar app.jar"),
            "java_jar multi-profile must be quoted: {}",
            jar_launch.command_line
        );
    }

    // 4. Registered Python venv toolchain sets VIRTUAL_ENV when no local .venv exists.
    svc.kind = "python".into();
    svc.command = "python app.py".into();
    let py_launch =
        prepare_service_launch(&svc, None, &toolchains, &secrets, true, None, &support_dir)
            .unwrap();
    let py_env: HashMap<String, String> = py_launch.env_overrides.into_iter().collect();
    assert_eq!(
        py_env.get("VIRTUAL_ENV").map(String::as_str),
        Some(py_venv.to_string_lossy().as_ref())
    );

    // 5. Escaping helpers (POSIX and Windows) & resilient PATH join & case-insensitive env dedup.
    assert_eq!(
        escape_posix_double_quoted("a\"b\\c$d`e\nf"),
        r#"a\"b\\c\$d\`e f"#
    );
    assert_eq!(
        escape_windows_double_quoted(r#"C:\My App\dir\"#),
        r#"C:\My App\dir\\"#
    );
    assert_eq!(
        escape_windows_double_quoted(r#"-Dapp="a b""#),
        r#"-Dapp=\"a b\""#
    );

    let bad_entry = if cfg!(windows) {
        PathBuf::from("C:\\bad\"path")
    } else {
        PathBuf::from("/bad:path")
    };
    let joined = join_paths_resilient(&[jdk_home.join("bin"), bad_entry, mvn_home.join("bin")])
        .expect("valid PATH entries must still be joined when one entry is malformed");
    assert!(joined.contains(&jdk_home.join("bin").to_string_lossy().to_string()));
    assert!(joined.contains(&mvn_home.join("bin").to_string_lossy().to_string()));

    let mut case_env = std::collections::BTreeMap::new();
    insert_env_case_aware(&mut case_env, "JAVA_HOME", "/jdk17".into(), true);
    insert_env_case_aware(&mut case_env, "java_home", "/jdk21".into(), true);
    assert_eq!(case_env.len(), 1);
    assert_eq!(
        case_env.get("java_home").map(String::as_str),
        Some("/jdk21")
    );
}

#[test]
fn windows_cmd_injected_percent_values_are_passed_through_environment() {
    // cmd.exe /C expands %VAR% even inside quotes; %% is not an escape in command-line mode.
    let mut command_line = "mvn spring-boot:run".to_string();
    let mut env_map = std::collections::BTreeMap::new();
    append_injected_shell_value(
        &mut command_line,
        &mut env_map,
        true,
        "STACKDOCK_JVM_ARGUMENTS",
        r#"-Dapp.dir=C:\opt\%PATH%\app -Dtoken=p%TEMP%ss"#,
        " unix-unused",
        " \"-Dspring-boot.run.jvmArguments=%STACKDOCK_JVM_ARGUMENTS%\"",
    );
    assert_eq!(
        command_line,
        "mvn spring-boot:run \"-Dspring-boot.run.jvmArguments=%STACKDOCK_JVM_ARGUMENTS%\""
    );
    assert!(
        !command_line.contains("%PATH%") && !command_line.contains("%TEMP%"),
        "literal %VAR% from jvm_args must not appear on the cmd.exe command line: {command_line}"
    );
    assert_eq!(
        env_map.get("STACKDOCK_JVM_ARGUMENTS").map(String::as_str),
        Some(r#"-Dapp.dir=C:\opt\%PATH%\app -Dtoken=p%TEMP%ss"#)
    );

    let mut unix_command = "mvn spring-boot:run".to_string();
    let mut unix_env = std::collections::BTreeMap::new();
    append_injected_shell_value(
        &mut unix_command,
        &mut unix_env,
        false,
        "STACKDOCK_JVM_ARGUMENTS",
        "-Dtoken=p%TEMP%ss",
        " \"-Dspring-boot.run.jvmArguments=-Dtoken=p%TEMP%ss\"",
        " windows-unused",
    );
    assert!(unix_command.contains("%TEMP%"));
    assert!(!unix_env.contains_key("STACKDOCK_JVM_ARGUMENTS"));

    let tmp = tempfile::tempdir().unwrap();
    let support_dir = tmp.path().join("support %PATH% dir");
    fs::create_dir_all(&support_dir).unwrap();
    let secrets = InMemorySecretStore::new();
    let mut svc = Service {
        id: "svc-pct".into(),
        project_id: "p1".into(),
        name: "api".into(),
        kind: "java_maven".into(),
        root_dir: tmp.path().to_string_lossy().into_owned(),
        working_dir: tmp.path().to_string_lossy().into_owned(),
        module_name: String::new(),
        command: "mvn spring-boot:run".into(),
        pre_command: String::new(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: "-Dtoken=p%TEMP%ss -Dapp.home=%PATH%".into(),
        spring_profile: "dev%OS%".into(),
        env_json: r#"{"DB_PASS":"s3%TEMP%cret"}"#.into(),
        expected_port: None,
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let mvn_launch =
        prepare_service_launch(&svc, None, &[], &secrets, false, None, &support_dir).unwrap();
    let mvn_env: HashMap<String, String> = mvn_launch.env_overrides.into_iter().collect();
    assert_eq!(
        mvn_env.get("DB_PASS").map(String::as_str),
        Some("s3%TEMP%cret")
    );
    if cfg!(windows) {
        assert!(
            !mvn_launch.command_line.contains("%TEMP%")
                && !mvn_launch.command_line.contains("%PATH%")
                && !mvn_launch.command_line.contains("%OS%"),
            "Windows command line must not embed expandable %VAR% values: {}",
            mvn_launch.command_line
        );
        assert_eq!(
            mvn_env.get("STACKDOCK_JVM_ARGUMENTS").map(String::as_str),
            Some("-Dtoken=p%TEMP%ss -Dapp.home=%PATH%")
        );
        assert_eq!(
            mvn_env.get("STACKDOCK_SPRING_PROFILES").map(String::as_str),
            Some("dev%OS%")
        );
    } else {
        assert!(mvn_launch.command_line.contains("%TEMP%"));
        assert!(mvn_launch.command_line.contains("%PATH%"));
    }

    svc.kind = "java_gradle".into();
    svc.command = "gradlew.bat bootRun".into();
    let gradle_launch =
        prepare_service_launch(&svc, None, &[], &secrets, false, None, &support_dir).unwrap();
    let gradle_env: HashMap<String, String> = gradle_launch.env_overrides.into_iter().collect();
    if cfg!(windows) {
        assert!(
            !gradle_launch.command_line.contains("support %PATH% dir"),
            "support_dir with %VAR% must not be expanded by cmd.exe: {}",
            gradle_launch.command_line
        );
        assert!(gradle_launch
            .command_line
            .contains("--init-script \"%STACKDOCK_GRADLE_INIT_SCRIPT%\""));
        assert!(
            gradle_env
                .get("STACKDOCK_GRADLE_INIT_SCRIPT")
                .is_some_and(|p| p.contains("support %PATH% dir")),
            "init-script path must keep literal %PATH%: {:?}",
            gradle_env.get("STACKDOCK_GRADLE_INIT_SCRIPT")
        );
        assert_eq!(
            gradle_env.get("STACKDOCK_APP_JVM_ARGS").map(String::as_str),
            Some("-Dtoken=p%TEMP%ss\n-Dapp.home=%PATH%")
        );
    } else {
        assert!(gradle_launch.command_line.contains("support %PATH% dir"));
    }
}

mod branch;
mod conda;
mod go;
mod graceful;
mod jobs;
mod limits;
mod module_changes;
mod ordering;
#[cfg(unix)]
mod script_env;

mod throughput;
