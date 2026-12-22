use super::*;

#[test]
fn concurrent_streams_and_resuming_delivery_are_ordered() {
    let pm = ProcessManager::new(3000, PathBuf::new());
    let sink = Arc::new(Mutex::new(Vec::new()));
    let target = sink.clone();
    pm.set_emitter(Arc::new(move |event, payload| {
        if event != "service-logs-batch" {
            return;
        }
        let batch: LogBatchEvent = serde_json::from_value(payload).unwrap();
        assert_eq!(batch.service_id, "0");
        target
            .lock()
            .unwrap()
            .extend(batch.entries.into_iter().map(|e| e.seq));
    }));
    pm.watch_logs([("0".into(), 0)].into());
    pm.pause_logs(true);
    let start = Instant::now();
    std::thread::scope(|scope| {
        for stream in ["stdout", "stderr"] {
            let pm = pm.clone();
            scope.spawn(move || {
                let text = "x".repeat(300);
                for n in 0..20 {
                    let id = n.to_string();
                    for _ in 0..1500 {
                        pm.append_log_line(&id, stream, text.clone());
                    }
                }
            });
        }
    });
    let written = start.elapsed();
    pm.flush_pending_logs();
    assert!(sink.lock().unwrap().is_empty());
    pm.pause_logs(false);
    for _ in 0..10 {
        pm.flush_pending_logs();
    }
    assert_eq!(*sink.lock().unwrap(), (1..=3000).collect::<Vec<_>>());
    assert_eq!(pm.get_logs("19", None).len(), 3000);
    assert_eq!(pm.clear_logs("0"), 3000);
    pm.append_log_line("0", "stdout", "next".into());
    pm.flush_pending_logs();
    assert_eq!(sink.lock().unwrap().last(), Some(&3001));
    eprintln!(
        "60000 lines: {:?}; including replay: {:?}",
        written,
        start.elapsed()
    );
    pm.forget_services(&(0..20).map(|i| i.to_string()).collect::<Vec<_>>());
    assert!(pm.get_snapshots().is_empty());
}

/// A real child writes about 20 MB without pause while the window is closed and opened again.
#[tokio::test]
async fn megabytes_of_output_stay_bounded_and_resume_after_reopening_the_window() {
    const LINES: usize = 100_000;
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(3000, tmp.path().into());
    fs::write(
        tmp.path().join("flood.cjs"),
        format!(
            r#"
        const pad = '日志'.repeat(30);
        let n = 0;
        (function write() {{
            while (n < {LINES}) {{
                n += 1;
                if (!process.stdout.write('line ' + n + ' ' + pad + '\n')) {{
                    process.stdout.once('drain', write);
                    return;
                }}
            }}
            setInterval(() => {{}}, 1000);
        }})();
    "#
        ),
    )
    .unwrap();
    let batches = Arc::new(Mutex::new(Vec::<LogBatchEvent>::new()));
    let sink = batches.clone();
    pm.set_emitter(Arc::new(move |event, payload| {
        if event == "service-logs-batch" {
            let batch = serde_json::from_value(payload).unwrap();
            sink.lock().unwrap().push(batch);
        }
    }));
    let svc = test_service(&db, tmp.path(), "custom", "node flood.cjs", "");
    pm.watch_logs([(svc.id.clone(), 0)].into());
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();

    // Closing the window stops delivery; the child keeps writing.
    tokio::time::sleep(Duration::from_millis(300)).await;
    pm.pause_logs(true);
    pm.watch_logs(HashMap::new());
    let last = format!("line {LINES} ");
    let done = tokio::time::timeout(Duration::from_secs(60), async {
        while !pm
            .get_logs(&svc.id, Some(1))
            .iter()
            .any(|line| line.text.starts_with(&last))
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;

    // A new window starts without any lines and gets everything still buffered.
    batches.lock().unwrap().clear();
    pm.watch_logs([(svc.id.clone(), 0)].into());
    pm.pause_logs(false);
    for _ in 0..20 {
        pm.flush_pending_logs();
    }
    let buffered = pm.get_logs(&svc.id, None);
    pm.stop_all_blocking();

    assert!(done.is_ok(), "the child was still writing after a minute");
    let batches = batches.lock().unwrap();
    let seqs: Vec<u64> = batches
        .iter()
        .flat_map(|b| b.entries.iter().map(|e| e.seq))
        .collect();
    assert!(batches[0].evicted);
    assert_eq!(buffered.len(), 3000);
    assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1));
    assert_eq!(seqs, buffered.iter().map(|e| e.seq).collect::<Vec<_>>());
    assert!(buffered.iter().all(|e| e.text.ends_with("日志")));
}

async fn wait_for_startup(pm: &ProcessManager, id: &str) -> ServiceRuntimeSnapshot {
    const TIMEOUT: Duration = Duration::from_secs(10);
    const POLL_INTERVAL: Duration = Duration::from_millis(25);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let snapshot = pm.get_snapshot(id);
        if snapshot.status != "starting" || Instant::now() >= deadline {
            return snapshot;
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

fn assert_workflow_cleanup(db: &Database, dependency: &Service) {
    let project = &dependency.project_id;
    db.delete_service(&dependency.id).unwrap();
    let flow = crate::workflow::Workflow::load(db, project).unwrap();
    assert!(flow.requires.is_empty());
    db.delete_project(project).unwrap();
    let flow = crate::workflow::Workflow::load(db, project).unwrap();
    assert!(flow.sets.is_empty());
}

#[tokio::test]
async fn batch_runs_only_selected_services_and_their_dependencies() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(3000, tmp.path().into());
    // 模拟进程已启动但首行输出延迟到达的情况。
    let delayed_output = if cfg!(windows) {
        "ping -n 2 127.0.0.1 >nul && echo ready && ping -n 30 127.0.0.1 >nul"
    } else {
        "sleep 1 && echo ready && sleep 30"
    };
    let a = test_service(&db, tmp.path(), "custom", delayed_output, "");
    let create = |name: &str| {
        let input = json!({
            "name": name, "project_id": a.project_id, "kind": "custom",
            "root_dir": tmp.path(), "working_dir": tmp.path(), "command": a.command
        });
        db.create_service(serde_json::from_value(input).unwrap())
            .unwrap()
    };
    let b = create("web");
    let unused = create("other");
    let mut flow = crate::workflow::Workflow::default();
    flow.requires.insert(b.id.clone(), vec![a.id.clone()]);
    flow.sets.insert("dev".into(), vec![b.id.clone()]);
    flow.save(&db, &a.project_id).unwrap();
    let subset = Some(flow.sets["dev"].as_slice());
    let results = pm
        .start_batch(Batch {
            db: &db,
            secrets: &secrets,
            project: &a.project_id,
            subset,
            wait: None,
            emit_failure: false,
        })
        .await
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].service_id, a.id);
    assert_eq!(pm.get_snapshot(&unused.id).status, "stopped");
    let stopped = pm.stop_subset(&db, &a.project_id, subset).await.unwrap();
    assert_eq!(stopped[0].service_id, b.id);
    assert!(pm.all_managed_pids().is_empty());
    pm.restart_service(&db, &secrets, &b.id).await.unwrap();
    // 无端口的服务可以先返回 PID，收到首条非系统输出后才变为 running。
    let dependency = wait_for_startup(&pm, &a.id).await;
    pm.stop_all(&db).await.unwrap();
    assert_eq!("running", dependency.status);
    assert!(dependency.pid.is_some());
    assert!(pm.all_managed_pids().is_empty());
    assert_workflow_cleanup(&db, &a);
}

#[test]
fn probe_handles_wrappers_in_paths_with_spaces_and_jdk_metadata() {
    use crate::toolchain::probe_toolchain_path;
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("tool home");
    fs::create_dir_all(home.join("bin")).unwrap();
    #[cfg(windows)]
    {
        fs::write(home.join("bin/mvn.cmd"), "@echo Apache Maven 3.9.8\r\n").unwrap();
        fs::write(home.join("bin/java.exe"), "").unwrap();
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let mvn = home.join("bin/mvn");
        fs::write(&mvn, "#!/bin/sh\necho Apache Maven 3.9.8\n").unwrap();
        fs::set_permissions(&mvn, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(home.join("bin/java"), "").unwrap();
    }
    let mvn = probe_toolchain_path("maven", &home).unwrap();
    assert_eq!(mvn.version, "3.9.8");
    fs::write(home.join("release"), "JAVA_VERSION=\"21.0.5\"\n").unwrap();
    let java = probe_toolchain_path("jdk", &home).unwrap();
    assert_eq!(java.version, "21.0.5");
}

#[tokio::test]
async fn cancellation_during_retry_wait_does_not_restart_child() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let cmd = if cfg!(windows) {
        "echo run>>attempts.txt& exit 3"
    } else {
        "echo run >> attempts.txt; exit 3"
    };
    let svc = test_service(&db, tmp.path(), "custom", cmd, "");
    let mut flow = crate::workflow::Workflow::default();
    flow.retries.insert(svc.id.clone(), 3);
    flow.save(&db, &svc.project_id).unwrap();
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    for _ in 0..80 {
        if pm.get_snapshot(&svc.id).pid.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(pm.get_snapshot(&svc.id).status, "starting");
    pm.stop_all(&db).await.unwrap();
    tokio::time::sleep(Duration::from_millis(2200)).await;
    assert_eq!(pm.get_snapshot(&svc.id).status, "stopped");
    assert_eq!(
        fs::read_to_string(tmp.path().join("attempts.txt"))
            .unwrap()
            .lines()
            .count(),
        1
    );
}
