use super::*;

#[cfg(target_os = "macos")]
#[tokio::test]
async fn only_opted_in_groups_detach_on_quit() {
    let tmp = tempfile::tempdir().unwrap();
    let pm = ProcessManager::new(200, tmp.path().to_owned());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let a = test_service(&db, tmp.path(), "python", "exec /bin/sleep 20", "");
    let b = test_service(&db, tmp.path(), "custom", "exec /bin/sleep 20", "");
    let first = pm.start_service(&db, &secrets, &a.id).await.unwrap();
    let second = pm.start_service(&db, &secrets, &b.id).await.unwrap();
    // The macos_retained integration test exercises the real script host. Isolate the GUI's
    // graceful exit path here without starting another copy of the test binary.
    let cleanup = ProcessTreeHandle::from_host(first.pid.unwrap());
    pm.entries
        .lock()
        .unwrap()
        .get_mut(&a.id)
        .unwrap()
        .active
        .as_mut()
        .unwrap()
        .retained = true;
    pm.detach_scripts();
    pm.stop_all(&db).await.unwrap();
    pm.stop_all_blocking();
    assert!(cleanup.is_tree_alive());
    assert_eq!(unsafe { libc::kill(second.pid.unwrap() as i32, 0) }, -1);
}

#[cfg(windows)]
#[tokio::test]
async fn win32_stop_lets_service_run_its_cleanup() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let svc = test_service(
        &db,
        tmp.path(),
        "custom",
        "powershell -NoProfile -Command \"try { Set-Content ready.txt 1; Start-Sleep 60 } finally { Set-Content cleaned.txt 1 }\"",
        "",
    );

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    for _ in 0..150 {
        if tmp.path().join("ready.txt").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(tmp.path().join("ready.txt").exists());

    let snap = pm.stop_service(&db, &svc.id).await.unwrap();
    assert_eq!(snap.status, "stopped");
    assert!(
        tmp.path().join("cleaned.txt").exists(),
        "service was killed without a chance to clean up"
    );
}

/// Once Gradle has handed over the launch script, the application must be able to clean up.
#[cfg(windows)]
#[tokio::test]
async fn win32_application_exported_by_gradle_is_stopped_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().join("support dir"));
    std::fs::write(
        tmp.path().join("app.ps1"),
        "try { Set-Content ready.txt 1; Start-Sleep 60 } finally { Start-Sleep 1; Set-Content cleaned.txt 1 }",
    )
    .unwrap();
    std::fs::write(
        tmp.path().join("gradlew.bat"),
        "@echo off\r\n\
         if exist \"%STACKDOCK_LAUNCH_SCRIPT%\" echo stale> stale.txt\r\n\
         for %%F in (\"%STACKDOCK_LAUNCH_SCRIPT%\") do md \"%%~dpF\" 2>nul\r\n\
         echo powershell -NoProfile -ExecutionPolicy Bypass -File app.ps1> \"%STACKDOCK_LAUNCH_SCRIPT%\"\r\n",
    )
    .unwrap();
    let svc = test_service(&db, tmp.path(), "java_gradle", "gradlew.bat bootRun", "");

    for _ in 0..2 {
        let _ = std::fs::remove_file(tmp.path().join("ready.txt"));
        let _ = std::fs::remove_file(tmp.path().join("cleaned.txt"));
        pm.start_service(&db, &secrets, &svc.id).await.unwrap();
        for _ in 0..150 {
            if tmp.path().join("ready.txt").exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(tmp.path().join("ready.txt").exists());
        pm.stop_service(&db, &svc.id).await.unwrap();
        assert!(
            tmp.path().join("cleaned.txt").exists(),
            "application was killed without a chance to clean up"
        );
    }
    assert!(
        !tmp.path().join("stale.txt").exists(),
        "the previous launch script must be gone before Gradle runs"
    );
    assert!(pm
        .get_logs(&svc.id, None)
        .iter()
        .all(|l| !is_batch_abort_prompt(&l.text)));
}

#[test]
fn recognizes_only_the_bare_batch_abort_prompt() {
    assert!(is_batch_abort_prompt("终止批处理操作吗(Y/N)? "));
    assert!(is_batch_abort_prompt(
        "Terminate batch job (Y/N)? Terminate batch job (Y/N)?"
    ));
    assert!(!is_batch_abort_prompt(
        "shutdown done Terminate batch job (Y/N)?"
    ));
    assert!(!is_batch_abort_prompt(""));
}

#[cfg(unix)]
#[tokio::test]
async fn unix_stop_lets_service_run_its_cleanup() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let svc = test_service(
        &db,
        tmp.path(),
        "custom",
        "trap 'echo 1 > cleaned.txt; exit 0' TERM; echo 1 > ready.txt; sleep 60 & wait $!",
        "",
    );

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    for _ in 0..100 {
        if tmp.path().join("ready.txt").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tmp.path().join("ready.txt").exists());

    let snap = pm.stop_service(&db, &svc.id).await.unwrap();
    assert_eq!(snap.status, "stopped");
    assert!(
        tmp.path().join("cleaned.txt").exists(),
        "service was killed without a chance to run its SIGTERM cleanup"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn unix_concurrent_stop_does_not_abort_graceful_cleanup() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let svc = test_service(
        &db,
        tmp.path(),
        "custom",
        "trap 'sleep 0.3; echo 1 > cleaned.txt; exit 0' TERM; echo 1 > ready.txt; sleep 60 & wait $!",
        "",
    );

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    for _ in 0..100 {
        if tmp.path().join("ready.txt").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tmp.path().join("ready.txt").exists());

    let (s1, s2) = tokio::join!(pm.stop_service(&db, &svc.id), pm.stop_service(&db, &svc.id));
    assert_eq!(s1.unwrap().status, "stopped");
    assert_eq!(s2.unwrap().status, "stopped");
    assert!(
        tmp.path().join("cleaned.txt").exists(),
        "concurrent stop_service prematurely killed process before SIGTERM cleanup finished"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn unix_application_exported_by_gradle_is_stopped_cleanly() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().join("support dir"));
    let app_sh = tmp.path().join("app.sh");
    std::fs::write(
        &app_sh,
        "#!/bin/sh\ntrap 'echo 1 > cleaned.txt; exit 0' TERM\necho 1 > ready.txt\nsleep 60 &\nwait $!\n",
    )
    .unwrap();
    std::fs::set_permissions(&app_sh, std::fs::Permissions::from_mode(0o755)).unwrap();

    let gradlew = tmp.path().join("gradlew");
    std::fs::write(
        &gradlew,
        "#!/bin/sh\n\
         if [ -f \"$STACKDOCK_LAUNCH_SCRIPT\" ]; then echo stale > stale.txt; fi\n\
         mkdir -p \"$(dirname \"$STACKDOCK_LAUNCH_SCRIPT\")\"\n\
         printf '#!/bin/sh\\nexec /bin/sh \"%s\"\\n' \"$(pwd)/app.sh\" > \"$STACKDOCK_LAUNCH_SCRIPT\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&gradlew, std::fs::Permissions::from_mode(0o755)).unwrap();

    let svc = test_service(&db, tmp.path(), "java_gradle", "./gradlew bootRun", "");

    for _ in 0..2 {
        let _ = std::fs::remove_file(tmp.path().join("ready.txt"));
        let _ = std::fs::remove_file(tmp.path().join("cleaned.txt"));
        pm.start_service(&db, &secrets, &svc.id).await.unwrap();
        for _ in 0..100 {
            if tmp.path().join("ready.txt").exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(tmp.path().join("ready.txt").exists());
        pm.stop_service(&db, &svc.id).await.unwrap();
        assert!(
            tmp.path().join("cleaned.txt").exists(),
            "application exported by Gradle was killed without running SIGTERM cleanup"
        );
    }
    assert!(
        !tmp.path().join("stale.txt").exists(),
        "the previous launch script must be gone before Gradle runs"
    );
}
