use super::*;

/// The snapshot must keep telling which branch the running code came from after a checkout.
#[tokio::test]
async fn running_service_keeps_the_branch_it_was_started_from() {
    let tmp = tempfile::tempdir().unwrap();
    let head = tmp.path().join(".git/HEAD");
    std::fs::create_dir_all(head.parent().unwrap()).unwrap();
    std::fs::write(&head, "ref: refs/heads/main\n").unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().join("support"));
    let command = if cfg!(windows) {
        "ping -n 30 127.0.0.1"
    } else {
        "sleep 30"
    };
    let svc = test_service(&db, tmp.path(), "custom", command, "");

    let started = pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    assert_eq!(started.git_branch.as_deref(), Some("main"));
    let logs = pm.get_logs(&svc.id, None);
    assert!(logs.iter().any(|l| l.text.ends_with(" | Git: main")));

    std::fs::write(&head, "ref: refs/heads/dev\n").unwrap();
    let running = pm.get_snapshot(&svc.id);
    assert_eq!(running.git_branch.as_deref(), Some("main"));

    let restarted = pm.restart_service(&db, &secrets, &svc.id).await.unwrap();
    assert_eq!(restarted.git_branch.as_deref(), Some("dev"));
    pm.stop_service(&db, &svc.id).await.unwrap();
}
