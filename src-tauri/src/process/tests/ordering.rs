use super::*;
#[cfg(windows)]
#[tokio::test]
async fn ordered_start_stops_when_an_earlier_service_crashes() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    // A free port nobody listens on
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let backend = test_service(
        &db,
        tmp.path(),
        "custom",
        "ping -n 2 127.0.0.1 & exit 3",
        "",
    );
    db.update_service(
        &backend.id,
        serde_json::from_value(json!({ "expected_port": port, "auto_start_order": 1 })).unwrap(),
    )
    .unwrap();
    let dir = tmp.path().to_string_lossy();
    let frontend = db
        .create_service(
            serde_json::from_value(json!({
                "project_id": backend.project_id, "name": "web", "kind": "custom",
                "root_dir": dir, "working_dir": dir, "command": "ping -n 30 127.0.0.1",
                "auto_start_order": 2,
            }))
            .unwrap(),
        )
        .unwrap();

    let started = Instant::now();
    let result = pm
        .start_project(&db, &secrets, &backend.project_id, Some(true))
        .await;
    let frontend_status = pm.get_snapshot(&frontend.id).status;
    pm.stop_all_blocking();
    assert!(result.is_err());
    assert_eq!(frontend_status, "stopped");
    assert!(started.elapsed() < Duration::from_secs(PORT_READY_TIMEOUT_SECS / 2));
}

/// Dev servers log their proxy target too; that port belongs to the backend, not to them.
#[cfg(windows)]
#[tokio::test]
async fn win32_detected_port_is_the_one_the_service_listens_on() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let backend = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let backend_port = backend.local_addr().unwrap().port();
    std::fs::write(
        tmp.path().join("server.ps1"),
        format!(
            "$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0); $l.Start()\n\
             $p = $l.LocalEndpoint.Port\n\
             Set-Content port.txt $p\n\
             Write-Output 'proxy http://localhost:{backend_port}/api'\n\
             Write-Output \"ready http://localhost:$p/\"\n\
             Start-Sleep 60\n"
        ),
    )
    .unwrap();
    let svc = test_service(
        &db,
        tmp.path(),
        "custom",
        "powershell -NoProfile -ExecutionPolicy Bypass -File server.ps1",
        "",
    );

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    let mut own_port = None;
    for _ in 0..150 {
        own_port = std::fs::read_to_string(tmp.path().join("port.txt"))
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok());
        if own_port.is_some_and(|p| pm.get_snapshot(&svc.id).detected_ports == [p]) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let snap = pm.get_snapshot(&svc.id);
    let own_port = own_port.expect("server should have started");
    // 即使允许外部端口，也不能把其他托管服务的端口作为当前服务的就绪信号。
    let second = test_service(&db, tmp.path(), "custom", "ping -n 30 127.0.0.1", "");
    pm.start_service(&db, &secrets, &second.id).await.unwrap();
    let gen = pm.bump_project_batch_gen(&second.project_id);
    let conflict = pm
        .wait_for_tier_ports_ready(
            &second.project_id,
            gen,
            &[(second.id, second.name, Some(own_port), true)],
            Duration::from_millis(500),
        )
        .await;
    pm.stop_all_blocking();
    assert!(matches!(conflict, TierWaitOutcome::Conflict(_)));
    assert_eq!(snap.detected_ports, [own_port]);
    assert_eq!(
        snap.detected_urls,
        [format!("http://localhost:{own_port}/")]
    );
}

#[cfg(windows)]
#[tokio::test]
async fn foreign_listener_does_not_release_an_ordered_tier() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let svc = test_service(&db, tmp.path(), "custom", "ping -n 30 127.0.0.1", "");
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    let gen = pm.bump_project_batch_gen(&svc.project_id);
    let result = pm
        .wait_for_tier_ports_ready(
            &svc.project_id,
            gen,
            &[(svc.id.clone(), svc.name.clone(), Some(port), false)],
            Duration::from_millis(500),
        )
        .await;
    let allowed = pm
        .wait_for_tier_ports_ready(
            &svc.project_id,
            gen,
            &[(svc.id, svc.name, Some(port), true)],
            Duration::from_millis(500),
        )
        .await;
    pm.stop_all_blocking();
    assert!(matches!(result, TierWaitOutcome::Conflict(_)));
    assert_eq!(allowed, TierWaitOutcome::Ready);
}
