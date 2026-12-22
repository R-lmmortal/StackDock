use super::*;

fn go_service(root: &Path, command: &str) -> Service {
    let db = Database::open_in_memory().unwrap();
    test_service(&db, root, "go", command, "")
}

fn write_at(path: &Path, time: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "").unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn go_build_actions_reuse_the_run_target_and_keep_binaries_out_of_the_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let discard = if cfg!(windows) { "NUL" } else { "/dev/null" };
    for (command, target) in [
        ("go run .", "."),
        ("go run ./cmd/api -port 8080", "./cmd/api"),
        (
            "go run -tags dev -race ./cmd/api",
            "-tags dev -race ./cmd/api",
        ),
        (
            "go run -ldflags=\"-X main.v=1\" ./cmd/api",
            "\"-ldflags=-X main.v=1\" ./cmd/api",
        ),
        ("go run -exec sudo .", "."),
        ("go run main.go routes.go serve", "main.go routes.go"),
        ("air", "./..."),
        ("go run example.com/tool@latest", "./..."),
    ] {
        let svc = go_service(tmp.path(), command);
        assert_eq!(
            derive_build_command(&svc, "prebuild"),
            Some(format!("go build -o {discard} {target}")),
            "{command}"
        );
        assert_eq!(
            derive_build_command(&svc, "package"),
            Some(format!("go build -o bin/ {target}")),
            "{command}"
        );
    }

    let mut svc = go_service(tmp.path(), "go run .");
    assert_eq!(
        derive_build_command(&svc, "refresh_deps").as_deref(),
        Some("go mod download")
    );
    svc.pre_command = "go generate ./...".into();
    assert_eq!(
        derive_build_command(&svc, "prebuild").as_deref(),
        Some("go generate ./...")
    );
}

#[test]
fn go_launcher_prefers_the_registered_sdk() {
    let tmp = tempfile::tempdir().unwrap();
    let sdk = tmp.path().join("go1.24.1");
    fs::create_dir_all(sdk.join("bin")).unwrap();
    let toolchain = Toolchain {
        id: "go-1".into(),
        kind: "go".into(),
        name: "Go 1.24.1".into(),
        version: "1.24.1".into(),
        home_path: sdk.to_string_lossy().into_owned(),
        is_default: true,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let secrets = InMemorySecretStore::new();
    let svc = go_service(tmp.path(), "go run .");
    let launch = || -> HashMap<String, String> {
        let tools = std::slice::from_ref(&toolchain);
        prepare_service_launch(&svc, None, tools, &secrets, true, None, tmp.path())
            .unwrap()
            .env_overrides
            .into_iter()
            .collect()
    };

    let env = launch();
    let first = env::split_paths(&env["PATH"]).next().unwrap();
    assert_eq!(first, sdk.join("bin"));
    assert!(
        !env.contains_key("GOROOT"),
        "an incomplete SDK must not be forced as GOROOT"
    );

    fs::create_dir_all(sdk.join("src/runtime")).unwrap();
    assert_eq!(launch()["GOROOT"], sdk.to_string_lossy());
}

#[test]
fn go_changes_ignore_tests_sibling_commands_and_hot_reload_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let started = SystemTime::now() - Duration::from_secs(3600);
    let old = started - Duration::from_secs(60);
    let new = started + Duration::from_secs(60);
    for file in ["go.mod", "cmd/api/main.go", "internal/user/user.go"] {
        write_at(&root.join(file), old);
    }
    for file in [
        "cmd/worker/main.go",
        "internal/user/user_test.go",
        "vendor/x/x.go",
        "sdk/client.go",
        "sdk/go.mod",
    ] {
        write_at(&root.join(file), new);
    }

    let svc = go_service(root, "go run ./cmd/api");
    let kind = |svc: &Service| {
        let direct = detect_service_staleness(svc, started);
        assert_eq!(changes::ChangeCache::default().check(svc, started), direct);
        direct.map(|(kind, _)| kind)
    };
    assert_eq!(kind(&svc), None);

    write_at(&root.join("internal/user/user.go"), new);
    assert_eq!(kind(&svc), Some("source"));
    assert_eq!(kind(&go_service(root, "air")), None);

    write_at(&root.join("go.sum"), new);
    assert_eq!(kind(&svc), Some("deps"));
    assert_eq!(kind(&go_service(root, "air")), Some("deps"));
}

#[test]
fn go_output_levels_and_addresses_are_recognized() {
    for (line, level) in [
        ("2026/01/02 15:04:05 server started", "info"),
        ("2026/01/02 15:04:05 INFO listening addr=:8080", "info"),
        (
            "2026/01/02 15:04:05 listen tcp :8080: bind: address already in use",
            "warn",
        ),
        ("2026/01/02 15:04:05 [emerg] 1#1: no config", "warn"),
        ("time=2026-01-02 level=INFO msg=\"no ERROR here\"", "info"),
        ("time=2026-01-02 level=error msg=boom", "error"),
        (r#"{"level":"info","ts":1,"msg":"ready"}"#, "info"),
        (r#"{"time":"x","level":"WARN","msg":"slow"}"#, "warn"),
        (
            "2026-01-02T15:04:05Z\tINFO\tserver/main.go:20\tready",
            "info",
        ),
        (
            "2026-01-02T15:04:05Z\tERROR\tserver/main.go:20\tboom",
            "error",
        ),
        ("go: downloading github.com/gin-gonic/gin v1.10.0", "info"),
        ("panic: runtime error: index out of range", "error"),
        ("cmd/api/main.go:12:5: undefined: foo", "error"),
        ("something else", "warn"),
    ] {
        assert_eq!(classify_log_level("stderr", line), level, "{line}");
    }

    for (line, port) in [
        ("[GIN-debug] Listening and serving HTTP on :8080", 8080),
        ("⇨ http server started on [::]:1323", 1323),
        ("level=INFO msg=listening addr=:9000", 9000),
        (r#"{"msg":"up","addr":"0.0.0.0:9001"}"#, 9001),
    ] {
        let (urls, ports) = extract_urls_and_ports(line);
        assert_eq!(ports, [port], "{line}");
        assert_eq!(urls, [format!("http://localhost:{port}")], "{line}");
    }
    assert!(extract_urls_and_ports("job started at 10:30").1.is_empty());
}
