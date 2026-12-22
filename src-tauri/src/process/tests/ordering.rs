use super::*;
fn sleep_cmd() -> &'static str {
    if cfg!(windows) {
        "ping -n 30 127.0.0.1"
    } else {
        "sleep 30"
    }
}

fn add_sibling(db: &Database, svc: &Service, name: &str) -> Service {
    db.create_service(
        serde_json::from_value(json!({
            "project_id": svc.project_id, "name": name, "kind": "custom",
            "root_dir": svc.root_dir, "working_dir": svc.working_dir, "command": sleep_cmd(),
            "sort_order": 1,
        }))
        .unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn silent_script_status_depends_on_launch_not_output() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(200, tmp.path().into());
    let quiet = if cfg!(windows) {
        "ping -n 10 127.0.0.1 > NUL"
    } else {
        "sleep 10"
    };
    for (kind, port, expected) in [
        ("python", None, "running"),
        ("custom", None, "running"),
        ("python", Some(8000), "starting"),
        ("node", None, "starting"),
    ] {
        let svc = test_service(&db, tmp.path(), kind, quiet, "");
        db.update_service(
            &svc.id,
            serde_json::from_value(json!({"expected_port":port})).unwrap(),
        )
        .unwrap();
        let snap = pm.start_service(&db, &secrets, &svc.id).await.unwrap();
        pm.stop_service(&db, &svc.id).await.unwrap();
        assert!(snap.pid.is_some());
        assert_eq!(snap.status, expected, "{kind}, port={port:?}");
        assert_eq!(pm.get_snapshot(&svc.id).status, "stopped");
    }
}

#[tokio::test]
async fn retry_in_same_tier_requires_a_fresh_log_match() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    // Let the test trigger the crash only after the first READY was consumed.
    fs::write(
        tmp.path().join("worker.cjs"),
        r#"
        const fs = require('node:fs');
        if (!fs.existsSync('retry')) {
            console.log('READY');
            setInterval(() => { if (fs.existsSync('retry')) process.exit(1); }, 20);
        } else {
            console.log('RESTARTED');
            setInterval(() => {}, 1000);
        }
    "#,
    )
    .unwrap();
    let a = test_service(&db, tmp.path(), "custom", "node worker.cjs", "");
    let b = add_sibling(&db, &a, "peer");
    let c = add_sibling(&db, &a, "downstream");
    let mut flow = crate::workflow::Workflow::default();
    flow.requires
        .insert(c.id.clone(), vec![a.id.clone(), b.id.clone()]);
    flow.retries.insert(a.id.clone(), 1);
    for id in [&a.id, &b.id] {
        flow.probes.insert(
            id.clone(),
            crate::workflow::ReadinessProbe {
                log_pattern: "^READY$".into(),
                ..Default::default()
            },
        );
    }
    flow.save(&db, &a.project_id).unwrap();
    let drive = async {
        let waiting_for = |name: &str| {
            pm.launch_progress()
                .iter()
                .any(|p| p.waiting.as_ref().is_some_and(|s| s.contains(name)))
        };
        while !waiting_for(&b.name) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        fs::write(tmp.path().join("retry"), "").unwrap();
        while !pm
            .get_logs(&a.id, None)
            .iter()
            .any(|line| line.text == "RESTARTED")
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        pm.append_log_line(&b.id, "stdout", "READY".into());
        while !waiting_for(&crate::tf!(
            "{} 尚未匹配到就绪日志",
            "{}: readiness log pattern not matched yet",
            a.name
        )) {
            if pm.launch_progress().is_empty() {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        pm.append_log_line(&a.id, "stdout", "READY".into());
        true
    };
    let result = tokio::time::timeout(Duration::from_secs(12), async {
        tokio::join!(pm.start_project(&db, &secrets, &a.project_id, None), drive)
    })
    .await;
    let launched = pm.get_snapshot(&c.id).pid.is_some();
    pm.stop_all_blocking();
    let (batch, waited) = result.unwrap();
    assert!(waited, "previous run's READY released the next tier");
    assert!(batch.is_ok() && launched);
}

#[tokio::test]
async fn clean_exit_before_readiness_fails_batch_but_manual_stop_cancels() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let a = test_service(&db, tmp.path(), "custom", "exit 0", "");
    let b = add_sibling(&db, &a, "downstream");
    let mut flow = crate::workflow::Workflow::default();
    flow.requires.insert(b.id.clone(), vec![a.id.clone()]);
    flow.probes.insert(
        a.id.clone(),
        crate::workflow::ReadinessProbe {
            log_pattern: "^READY$".into(),
            ..Default::default()
        },
    );
    flow.save(&db, &a.project_id).unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        pm.start_project(&db, &secrets, &a.project_id, None),
    )
    .await
    .unwrap();
    assert_eq!(pm.get_snapshot(&a.id).exit_code, Some(0));
    assert_eq!(pm.get_snapshot(&b.id).status, "stopped");
    assert!(result.unwrap_err().to_string().contains(&a.name));
    assert!(pm
        .get_logs(&b.id, None)
        .iter()
        .any(|line| line.text.contains(&a.name)));
    assert!(pm.launch_progress().is_empty());

    db.update_service(
        &a.id,
        serde_json::from_value(json!({"command":sleep_cmd()})).unwrap(),
    )
    .unwrap();
    pm.start_service(&db, &secrets, &a.id).await.unwrap();
    let gen = pm.bump_project_batch_gen(&a.project_id);
    pm.stop_service(&db, &a.id).await.unwrap();
    let outcome = pm
        .wait_for_tier_ports_ready(
            &a.project_id,
            gen,
            &[(a.id, a.name, None, false)],
            Duration::from_secs(1),
        )
        .await;
    assert_eq!(outcome, TierWaitOutcome::Cancelled);
}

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
    let crash_cmd = if cfg!(windows) {
        "ping -n 2 127.0.0.1 & exit 3"
    } else {
        "sleep 1; exit 3"
    };
    let backend = test_service(&db, tmp.path(), "custom", crash_cmd, "");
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
                "root_dir": dir, "working_dir": dir, "command": sleep_cmd(),
                "auto_start_order": 2,
            }))
            .unwrap(),
        )
        .unwrap();

    let events = Arc::new(Mutex::new(Vec::new()));
    let record = events.clone();
    let weak = Arc::downgrade(&pm);
    pm.set_emitter(Arc::new(move |event, _| {
        if event == "launch-progress" {
            record
                .lock()
                .unwrap()
                .push(weak.upgrade().unwrap().launch_progress());
        }
    }));
    let started = Instant::now();
    let result = pm
        .start_project(&db, &secrets, &backend.project_id, Some(true))
        .await;
    let frontend_status = pm.get_snapshot(&frontend.id).status;
    assert!(pm.launch_progress().is_empty());
    let events = events.lock().unwrap();
    assert!(events.iter().flatten().any(|p| p.total == 2
        && p.tier == 1
        && p.waiting
            .as_ref()
            .is_some_and(|s| s.contains(&port.to_string()))));
    pm.stop_all_blocking();
    assert!(result.is_err());
    assert_eq!(frontend_status, "stopped");
    assert!(started.elapsed() < Duration::from_secs(PORT_READY_TIMEOUT_SECS / 2));
}

/// Dev servers log their proxy target too; that port belongs to the backend, not to them.
#[tokio::test]
async fn ready_time_needs_the_expected_port_or_first_output() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    // Writes output at once, but opens its port only when told to, and never logs it.
    fs::write(
        tmp.path().join("late.cjs"),
        r#"
        const fs = require('node:fs');
        console.log('booting');
        const timer = setInterval(() => {
            if (!fs.existsSync('open')) return;
            clearInterval(timer);
            require('node:http').createServer().listen(+process.argv[2], '127.0.0.1');
        }, 20);
    "#,
    )
    .unwrap();
    let port = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let web = test_service(
        &db,
        tmp.path(),
        "custom",
        &format!("node late.cjs {port}"),
        "",
    );
    db.update_service(
        &web.id,
        serde_json::from_value(json!({ "expected_port": port })).unwrap(),
    )
    .unwrap();
    let plain = add_sibling(&db, &web, "no-port");
    pm.start_service(&db, &secrets, &web.id).await.unwrap();
    pm.start_service(&db, &secrets, &plain.id).await.unwrap();
    pm.append_log_line(&plain.id, "stdout", "hello".into());

    let running = |id: &str| pm.get_snapshot(id).status == "running";
    for _ in 0..200 {
        if running(&web.id) && running(&plain.id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    pm.refresh_detected_endpoints();
    let early = pm.get_snapshot(&web.id);
    let without_port = pm.get_snapshot(&plain.id);
    let awaited = pm.awaits_ready();

    fs::write(tmp.path().join("open"), "").unwrap();
    for _ in 0..200 {
        pm.refresh_detected_endpoints();
        if pm.get_snapshot(&web.id).ready_at.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let late = pm.get_snapshot(&web.id);
    let still_awaited = pm.awaits_ready();
    pm.stop_all_blocking();

    assert_eq!(early.status, "running");
    assert!(early.ready_at.is_none() && awaited);
    assert!(without_port.ready_at.is_some());
    assert!(late.ready_at.is_some() && late.detected_ports.is_empty());
    assert!(!still_awaited);
}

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

#[cfg(unix)]
#[tokio::test]
async fn unix_detected_port_is_the_one_the_service_listens_on() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let backend = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let backend_port = backend.local_addr().unwrap().port();
    std::fs::write(
        tmp.path().join("server.mjs"),
        format!(
            "import net from 'node:net';\n\
             import fs from 'node:fs';\n\
             const srv = net.createServer();\n\
             srv.listen(0, '127.0.0.1', () => {{\n\
               const p = srv.address().port;\n\
               fs.writeFileSync('port.txt', String(p));\n\
               console.log('proxy http://localhost:{backend_port}/api');\n\
               console.log(`ready http://localhost:${{p}}/`);\n\
             }});\n\
             setTimeout(() => srv.close(), 60000);\n"
        ),
    )
    .unwrap();
    let svc = test_service(&db, tmp.path(), "custom", "node server.mjs", "");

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
    let second = test_service(&db, tmp.path(), "custom", sleep_cmd(), "");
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

#[tokio::test]
async fn foreign_listener_does_not_release_an_ordered_tier() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let svc = test_service(&db, tmp.path(), "custom", sleep_cmd(), "");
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

#[tokio::test]
async fn http_readiness_probe_waits_for_2xx_and_rejects_503() {
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let healthy = Arc::new(AtomicBool::new(false));
    let healthy_srv = Arc::clone(&healthy);
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let is_ok = healthy_srv.load(AtomicOrdering::Acquire);
            tokio::spawn(async move {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req).await;
                let resp = if is_ok {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK"
                } else {
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\nDOWN"
                };
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let svc = test_service(&db, tmp.path(), "custom", sleep_cmd(), "");
    db.update_service(
        &svc.id,
        serde_json::from_value(json!({"expected_port":port})).unwrap(),
    )
    .unwrap();
    let mut flow = crate::workflow::Workflow::default();
    flow.external.push(svc.id.clone());
    flow.probes.insert(
        svc.id.clone(),
        crate::workflow::ReadinessProbe {
            http_path: "/actuator/health".into(),
            log_pattern: String::new(),
        },
    );
    flow.save(&db, &svc.project_id).unwrap();
    let config = HealthConfig {
        enabled: true,
        threshold: 2,
        ..Default::default()
    };
    pm.configure_health(config);
    let alerts = Arc::new(AtomicU64::new(0));
    let count = alerts.clone();
    pm.set_emitter(Arc::new(move |event, _| {
        if event == "service-unhealthy" {
            count.fetch_add(1, Ordering::Relaxed);
        }
    }));
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    let gen = pm.bump_project_batch_gen(&svc.project_id);

    let target = orchestration::TierTarget {
        service_id: svc.id.clone(),
        service_name: svc.name.clone(),
        expected_port: Some(port),
        allow_external: true,
        http_path: Some("/actuator/health".into()),
        log_regex: None,
    };

    // While server returns 503, probe must time out with HTTP 503 detail.
    let pending = pm
        .wait_for_tier_ready(
            &svc.project_id,
            gen,
            std::slice::from_ref(&target),
            Duration::from_millis(900),
        )
        .await;
    match &pending {
        TierWaitOutcome::TimedOut(Some(detail)) => {
            assert!(detail.contains("503"), "expected 503 detail, got: {detail}");
        }
        other => panic!("expected TimedOut with 503 detail, got {other:?}"),
    }

    for failures in 1..=3 {
        pm.health_round(config).await;
        let sample = pm.get_snapshot(&svc.id).health.unwrap();
        assert_eq!(sample.failures, failures);
        assert_eq!(sample.code, Some(503));
        assert_eq!(sample.unhealthy, failures >= 2);
    }
    assert_eq!(alerts.load(Ordering::Relaxed), 1);
    // Flip server to 200 OK -> probe must succeed immediately.
    healthy.store(true, AtomicOrdering::Release);
    let ready = pm
        .wait_for_tier_ready(
            &svc.project_id,
            gen,
            std::slice::from_ref(&target),
            Duration::from_secs(3),
        )
        .await;
    pm.health_round(config).await;
    let sample = pm.get_snapshot(&svc.id).health.unwrap();
    assert_eq!(sample.code, Some(200));
    assert_eq!(sample.failures, 0);
    assert!(!sample.unhealthy);
    let history = pm
        .get_service_monitor(&svc.id, Some(&svc), &[])
        .health_history;
    assert_eq!(
        history.iter().map(|s| s.code.unwrap()).collect::<Vec<_>>(),
        [503, 503, 503, 200]
    );
    server.abort();
    pm.stop_all_blocking();
    assert!(pm.get_snapshot(&svc.id).health.is_none());
    assert_eq!(ready, TierWaitOutcome::Ready);
}

#[tokio::test]
async fn log_pattern_probe_waits_for_ansi_line_and_ignores_previous_run() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().into());

    let svc = test_service(&db, tmp.path(), "custom", sleep_cmd(), "");
    let re = Regex::new(r"Worker\s+READY\s+v\d+").unwrap();

    // First run: emit readiness line wrapped in ANSI color codes.
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    let gen = pm.bump_project_batch_gen(&svc.project_id);
    let target = orchestration::TierTarget {
        service_id: svc.id.clone(),
        service_name: svc.name.clone(),
        expected_port: None,
        allow_external: false,
        http_path: None,
        log_regex: Some(re),
    };

    let pm_bg = Arc::clone(&pm);
    let sid_bg = svc.id.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        pm_bg.append_log_line(&sid_bg, "stdout", "\x1b[32mWorker READY v2\x1b[0m".into());
    });

    let first_ok = pm
        .wait_for_tier_ready(
            &svc.project_id,
            gen,
            std::slice::from_ref(&target),
            Duration::from_secs(3),
        )
        .await;
    assert_eq!(first_ok, TierWaitOutcome::Ready);

    // Restart service: old run's log line must NOT mark the new run ready!
    pm.stop_service(&db, &svc.id).await.unwrap();
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    let gen2 = pm.bump_project_batch_gen(&svc.project_id);
    let second_timeout = pm
        .wait_for_tier_ready(
            &svc.project_id,
            gen2,
            std::slice::from_ref(&target),
            Duration::from_millis(800),
        )
        .await;
    pm.stop_all_blocking();
    assert!(
        matches!(second_timeout, TierWaitOutcome::TimedOut(_)),
        "restarted service must not reuse old run log match; got {second_timeout:?}"
    );
}
