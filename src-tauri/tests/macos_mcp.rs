#![cfg(target_os = "macos")]

use serde_json::{json, Value};
use stackdock_lib::{db::Database, secrets::InMemorySecretStore, state::AppState};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

// Use the packaged entry point and real IPC, without launching a WebView,
// accessing the user's keychain or changing their configuration.
#[test]
fn mcp_stdio_permissions_and_process_lifecycle() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let state = AppState::with_parts(
        db.clone(),
        Arc::new(InMemorySecretStore::new()),
        dir.path().into(),
    );
    let rpc = |method: &str, params: Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_stackdock"))
            .env("STACKDOCK_DATA_DIR", dir.path())
            .arg("--mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let request = json!({"jsonrpc":"2.0","id":3,"method":method,"params":params});
        writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(response["id"], 3);
        response["result"].clone()
    };
    let call = |name: &str, args: Value| {
        let res = rpc("tools/call", json!({"name":name,"arguments":args}));
        let text = res["content"][0]["text"].as_str().unwrap();
        if res["isError"] == true {
            Err(text.to_owned())
        } else {
            Ok(serde_json::from_str::<Value>(text).unwrap())
        }
    };
    assert_eq!(
        rpc("initialize", json!({"protocolVersion":"2025-06-18"}))["protocolVersion"],
        "2025-06-18"
    );
    assert_eq!(
        rpc("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    assert!(call("list_projects", json!({})).is_err());
    state.mcp.configure(&state, true).unwrap();
    assert_eq!(call("list_projects", json!({})).unwrap(), json!([]));

    // Services are registered in the app; clients can neither add nor edit them.
    let project = db
        .create_project(
            serde_json::from_value(json!({"name":"验证","root_dir":dir.path()})).unwrap(),
        )
        .unwrap();
    let add = |name: &str, port: Option<u16>| {
        let input = json!({"project_id":project.id,"name":name,"kind":"custom",
            "root_dir":dir.path(),"expected_port":port,
            "command":"printf '\\033[32mREADY\\033[0m\\n'; exec sleep 60"});
        db.create_service(serde_json::from_value(input).unwrap())
            .unwrap()
    };
    let demo = add("demo", None);
    let service = json!({"service_id":demo.id});
    let edit = json!({"service_id":demo.id,"command":"env"});
    assert!(call("update_service", edit).is_err());
    let listed = call("list_services", json!({})).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert!(listed[0].get("command").is_none() && listed[0].get("env_json").is_none());

    assert!(call("start_service", service.clone()).is_err());
    assert_eq!(
        call("get_status", service.clone()).unwrap()["status"],
        "stopped"
    );
    db.set_setting("mcp_control", "true").unwrap();
    let first = call("start_service", service.clone()).unwrap();
    assert!(first["pid"].is_number());
    assert!(call("start_service", service.clone()).is_err());
    let mut query = service.clone();
    query["query"] = json!("ready");
    let mut lines = vec![];
    for _ in 0..30 {
        lines = call("search_logs", query.clone())
            .unwrap()
            .as_array()
            .unwrap()
            .clone();
        if !lines.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(lines[0]["text"], "READY");
    let second = call("restart_service", service.clone()).unwrap();
    assert_ne!(first["pid"], second["pid"]);
    assert_eq!(call("stop_service", service).unwrap()["status"], "stopped");

    // While a start waits for a dependency whose port never opens, the same client still gets
    // answers.
    let database = add("database", Some(1));
    let mut flow = stackdock_lib::workflow::Workflow::default();
    flow.requires
        .insert(demo.id.clone(), vec![database.id.clone()]);
    flow.save(&db, &project.id).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_stackdock"))
        .env("STACKDOCK_DATA_DIR", dir.path())
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    let asked = Instant::now();
    for (id, name) in [(1, "start_service"), (2, "get_status")] {
        let params = json!({"name":name,"arguments":{"service_id":demo.id}});
        let request = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":params});
        writeln!(stdin, "{request}").unwrap();
    }
    let reply: Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 2);
    assert!(asked.elapsed() < Duration::from_secs(10));
    call("stop_service", json!({"service_id":database.id})).unwrap();
    let reply: Value = serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 1);
    drop(stdin);
    assert!(child.wait().unwrap().success());

    // Turning it off works even when its directory is no longer private.
    std::fs::set_permissions(
        dir.path().join("ipc"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    state.mcp.configure(&state, false).unwrap();
    assert_eq!(db.get_setting("mcp_enabled", "missing"), "false");
    assert_eq!(db.get_setting("mcp_control", "missing"), "false");
    assert!(call("list_projects", json!({})).is_err());
}
