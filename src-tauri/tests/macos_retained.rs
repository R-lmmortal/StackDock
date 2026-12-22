#![cfg(target_os = "macos")]

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::json;
use stackdock_lib::db::Database;
use stackdock_lib::process::ProcessManager;
use std::io::{BufRead, BufReader};
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test]
async fn reconnect_to_same_host_replay_output_and_stop() {
    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let group = db
        .create_project(
            serde_json::from_value(json!({"name":"test","root_dir":dir.path()})).unwrap(),
        )
        .unwrap();
    let command="printf '\\033[32mREADY\\033[0m\\n'; while ! test -f resume; do sleep .05; done; echo RESUMED >&2; exec sleep 10";
    let task=db.create_service(serde_json::from_value(json!({
        "name":"demo","project_id":group.id,"kind":"custom","command":command,"root_dir":dir.path()
    })).unwrap()).unwrap();
    let runs = dir.path().join("runs");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&runs)
        .unwrap();
    let path =
        runs.join(URL_SAFE_NO_PAD.encode(uuid::Uuid::parse_str(&task.id).unwrap().as_bytes()));
    let (gui, host) = UnixStream::pair().unwrap();
    gui.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut proc = Command::new(env!("CARGO_BIN_EXE_stackdock"))
        .arg("--script-host")
        .arg(&path)
        .arg(command)
        .current_dir(dir.path())
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(host)))
        .spawn()
        .unwrap();
    let mut first = String::new();
    let received = BufReader::new(gui).read_line(&mut first);
    // Dropping the first viewer simulates closing the desktop app. Unblock
    // the fixture even if the initial read failed so it can always exit.
    std::fs::write(dir.path().join("resume"), "").unwrap();
    received.unwrap();
    assert!(first.contains("READY"));
    let pm = ProcessManager::new(500, dir.path().into());
    pm.restore_scripts(&db).await.unwrap();
    assert_eq!(pm.get_snapshot(&task.id).pid, Some(proc.id()));
    for _ in 0..100 {
        if pm
            .get_logs(&task.id, None)
            .iter()
            .any(|l| l.text == "RESUMED")
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let logs = pm.get_logs(&task.id, None);
    assert!(logs
        .iter()
        .any(|l| l.text == "\x1b[32mREADY\x1b[0m" && l.stream == "stdout"));
    assert!(logs
        .iter()
        .any(|l| l.text == "RESUMED" && l.stream == "stderr"));
    let reap = tokio::task::spawn_blocking(move || proc.wait().unwrap());
    pm.stop_all(&db).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), reap)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pm.get_snapshot(&task.id).status, "stopped");
    // A socket left by termination is not evidence of a live process.
    let reopened = ProcessManager::new(500, dir.path().into());
    reopened.restore_scripts(&db).await.unwrap();
    assert!(reopened.get_snapshot(&task.id).pid.is_none());
}
