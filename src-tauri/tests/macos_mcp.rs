#![cfg(target_os = "macos")]

use serde_json::{json, Value};
use stackdock_lib::{db::Database, secrets::InMemorySecretStore, state::AppState};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

// Use the packaged entry point and real IPC, without launching a WebView,
// accessing the user's keychain or changing their configuration.
#[test]
fn mcp_stdio_permissions_grouping_and_process_lifecycle() {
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
        12
    );
    assert!(call("list_projects", json!({})).is_err());
    state.mcp.configure(&state, true).unwrap();
    assert_eq!(call("list_projects", json!({})).unwrap(), json!([]));
    let group = json!({"name":"验证","root_dir":dir.path()});
    let pid = call("create_project", group.clone()).unwrap()["id"].clone();
    assert_eq!(call("create_project", group).unwrap()["created"], false);
    let task = json!({"project_id":pid,"name":"demo","kind":"custom","command":"printf '\\033[32mREADY\\033[0m\\n'; exec sleep 30"});
    let batch = call("batch_add_services", json!({"services":[task,task]})).unwrap();
    assert_eq!(batch["skipped"], json!(["demo"]));
    assert_eq!(
        call("add_service", task.clone()).unwrap()["added"],
        json!([])
    );
    let service = json!({"service_id":batch["added"][0]["id"]});
    let mut new_task = task.clone();
    new_task["name"] = json!("new");
    new_task["command"] = json!("echo test");
    assert!(call(
        "batch_add_services",
        json!({"services":[new_task,{"project_id":"missing"}]})
    )
    .is_err());
    let listed = call("list_services", json!({})).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert!(listed[0].get("command").is_none() && listed[0].get("env_json").is_none());
    let other = call(
        "create_project",
        json!({"name":"备用","root_dir":dir.path()}),
    )
    .unwrap();
    let mut edit = service.clone();
    edit["project_id"] = other["id"].clone();
    assert_eq!(
        call("update_service", edit.clone()).unwrap()["project_id"],
        other["id"]
    );
    assert!(call("start_service", service.clone()).is_err());
    assert_eq!(
        call("get_status", service.clone()).unwrap()["status"],
        "stopped"
    );
    db.set_setting("mcp_control", "true").unwrap();
    let first = call("start_service", service.clone()).unwrap();
    assert!(first["pid"].is_number());
    assert!(call("start_service", service.clone()).is_err());
    assert!(call("update_service", edit).is_err());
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
    assert_eq!(
        call("get_logs", service.clone())
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let second = call("restart_service", service.clone()).unwrap();
    assert_ne!(first["pid"], second["pid"]);
    assert_eq!(call("stop_service", service).unwrap()["status"], "stopped");
    state.mcp.configure(&state, false).unwrap();
    assert_eq!(db.get_setting("mcp_control", "missing"), "false");
    assert!(call("list_projects", json!({})).is_err());
}
