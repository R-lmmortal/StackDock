use super::*;
use crate::models::{ProjectCreateIn, ServiceCreateIn};
use crate::secrets::InMemorySecretStore;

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
    assert!(command.contains(&format!("--init-script \"{}\"", script.display())));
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

mod graceful;
mod jobs;
mod limits;
mod module_changes;
mod ordering;

mod throughput;
