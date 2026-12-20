use super::*;
#[tokio::test]
async fn stop_modes_cancel_build_handoff_and_allow_manual_start() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let cmd = if cfg!(windows) {
        "ping -n 30 127.0.0.1"
    } else {
        "sleep 30"
    };
    let svc = test_service(&db, tmp.path(), "custom", cmd, "");
    for mode in 0..3 {
        pm.append_log_line(&svc.id, "system", "build".into());
        let token = pm.next_run_id.fetch_add(1, Ordering::AcqRel);
        {
            let mut entries = pm.entries.lock().unwrap();
            let entry = entries.get_mut(&svc.id).unwrap();
            entry.snapshot.status = "starting".into();
            entry.snapshot.is_prebuilding = true;
            entry.handoff = Some(token);
        }
        assert!(pm.check_launch(&svc, Some(token)).is_ok());
        match mode {
            0 => {
                pm.stop_service(&db, &svc.id).await.unwrap();
            }
            1 => {
                pm.stop_project(&db, &svc.project_id).await.unwrap();
            }
            _ => pm.stop_all(&db).await.unwrap(),
        }
        assert!(pm
            .spawn_internal(
                ChainStartContext {
                    service: svc.clone(),
                    project: None,
                    toolchains: vec![],
                    secrets: secrets.clone(),
                    java_utf8: false
                },
                LaunchStep::Resume(token),
                &db
            )
            .is_err());
        assert_eq!(pm.get_snapshot(&svc.id).status, "stopped");
        assert!(pm.all_managed_pids().is_empty());
        pm.start_service(&db, &secrets, &svc.id).await.unwrap();
        pm.stop_service(&db, &svc.id).await.unwrap();
    }
}

#[tokio::test]
async fn retry_has_a_hard_limit_and_uses_environment() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let cmd = if cfg!(windows) {
        "echo %DOCK_TEST%>>retry.txt& exit 7"
    } else {
        "printf '%s\\n' \"$DOCK_TEST\" >> retry.txt; exit 7"
    };
    let svc = test_service(&db, tmp.path(), "custom", cmd, "");
    let mut w = crate::workflow::Workflow::default();
    w.retries.insert(svc.id.clone(), 1);
    w.active = "dev".into();
    w.environments
        .insert("dev".into(), [("DOCK_TEST".into(), "yes".into())].into());
    w.save(&db, &svc.project_id).unwrap();
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    for _ in 0..100 {
        if pm.get_snapshot(&svc.id).status == "crashed" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(pm.get_snapshot(&svc.id).status, "crashed");
    let out = fs::read_to_string(tmp.path().join("retry.txt")).unwrap();
    assert_eq!(out.lines().collect::<Vec<_>>(), ["yes", "yes"]);
}

#[tokio::test]
async fn huge_lines_keep_the_following_line() {
    let tmp = tempfile::tempdir().unwrap();
    let pm = ProcessManager::new(500, tmp.path().into());
    let bytes = format!("{}\n下一行\n", "x".repeat(MAX_LINE_BYTES * 4));
    read_stream_lines(
        bytes.as_bytes(),
        pm.clone(),
        ("test".into(), "stdout", None),
    )
    .await;
    let lines = pm.get_logs("test", None);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].text, "下一行");
    assert!(lines[0].text.ends_with("[已截断]"));
}

/// A slow pre-start build must neither use up the port-ready timeout nor count as ready.
#[tokio::test]
async fn ordered_start_does_not_count_build_time_towards_port_timeout() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    #[cfg(windows)]
    let (run_cmd, pre_cmd) = {
        fs::write(
            tmp.path().join("server.ps1"),
            format!(
                "$l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,{port}); $l.Start(); Start-Sleep 30"
            ),
        )
        .unwrap();
        (
            "powershell -NoProfile -ExecutionPolicy Bypass -File server.ps1",
            "ping -n 4 127.0.0.1",
        )
    };
    #[cfg(not(windows))]
    let (run_cmd, pre_cmd) = {
        fs::write(
            tmp.path().join("server.mjs"),
            format!(
                "import net from 'node:net';\n\
                 const s = net.createServer();\n\
                 s.listen({port}, '127.0.0.1');\n\
                 setTimeout(() => s.close(), 30000);\n"
            ),
        )
        .unwrap();
        ("node server.mjs", "sleep 3")
    };
    let svc = test_service(&db, tmp.path(), "custom", run_cmd, "");
    let svc = db
        .update_service(
            &svc.id,
            serde_json::from_value(json!({
                "pre_command": pre_cmd,
                "auto_build_before_start": true,
                "expected_port": port,
            }))
            .unwrap(),
        )
        .unwrap();

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    assert!(pm.get_snapshot(&svc.id).is_prebuilding);

    let batch_gen = pm.bump_project_batch_gen(&svc.project_id);
    let outcome = pm
        .wait_for_tier_ports_ready(
            &svc.project_id,
            batch_gen,
            &[(svc.id.clone(), svc.name.clone(), svc.expected_port, false)],
            Duration::from_millis(2500),
        )
        .await;
    assert_eq!(outcome, TierWaitOutcome::Ready);
    let snap = pm.get_snapshot(&svc.id);
    assert!(!snap.is_prebuilding);
    assert!(matches!(snap.status.as_str(), "starting" | "running"));
    pm.stop_all_blocking();
}

#[tokio::test]
async fn batch_start_failure_emits_only_when_requested() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let record = events.clone();
    pm.set_emitter(Arc::new(move |event, payload| {
        if event == "project-start-failed" {
            record
                .lock()
                .unwrap()
                .push(payload.as_str().unwrap_or_default().to_string());
        }
    }));

    let foreground = pm
        .start_batch(Batch {
            db: &db,
            secrets: &secrets,
            project: "missing-project",
            subset: None,
            wait: None,
            emit_failure: false,
        })
        .await;
    assert!(foreground.is_err());
    assert!(
        events.lock().unwrap().is_empty(),
        "foreground invoke callers surface the returned error themselves"
    );

    let background = pm
        .start_batch(Batch {
            db: &db,
            secrets: &secrets,
            project: "missing-project",
            subset: None,
            wait: None,
            emit_failure: true,
        })
        .await;
    assert!(background.is_err());
    let emitted = events.lock().unwrap().clone();
    assert_eq!(
        emitted.len(),
        1,
        "background launch must emit once: {emitted:?}"
    );
    assert!(!emitted[0].is_empty());
}
