use super::*;

/// Starts a service in an environment whose packages have activation scripts, as GDAL and OpenSSL
/// do, and reads what the service itself sees.
#[tokio::test]
async fn services_start_inside_the_activated_conda_environment() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("my envs").join("envs").join("shop");
    let hooks = home.join("etc").join("conda").join("activate.d");
    fs::create_dir_all(home.join("conda-meta")).unwrap();
    fs::create_dir_all(&hooks).unwrap();
    fs::write(
        home.join("conda-meta/state"),
        r#"{"env_vars": {"SAVED": "from-conda", "MODE": "conda"}}"#,
    )
    .unwrap();
    #[cfg(windows)]
    {
        fs::create_dir_all(home.join(r"Library\bin")).unwrap();
        fs::write(home.join("python.exe"), b"").unwrap();
        fs::write(
            home.join(r"Library\bin\envtool.cmd"),
            "@echo tool-found\r\n",
        )
        .unwrap();
        fs::write(hooks.join("a_fails.bat"), "@exit /b 3\r\n").unwrap();
        fs::write(
            hooks.join("gdal-activate.bat"),
            "@set \"HOOK=%CONDA_PREFIX%\"\r\n@echo noise\r\n",
        )
        .unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("bin/python3"), b"").unwrap();
        fs::write(home.join("bin/envtool"), "#!/bin/sh\necho tool-found\n").unwrap();
        fs::set_permissions(home.join("bin/envtool"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(hooks.join("a_fails.sh"), "return 3\n").unwrap();
        fs::write(
            hooks.join("gdal-activate.sh"),
            "export HOOK=\"$CONDA_PREFIX\"\necho noise\n",
        )
        .unwrap();
    }

    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());
    let env = db
        .upsert_toolchain(crate::models::ToolchainUpsertIn {
            id: None,
            kind: "python".into(),
            name: "Python 3.11 (Conda: shop)".into(),
            version: "3.11".into(),
            home_path: home.to_string_lossy().into_owned(),
            is_default: Some(false),
        })
        .unwrap();
    let dir = tmp.path().to_string_lossy().into_owned();
    let project = db
        .create_project(serde_json::from_value(json!({ "name": "Conda" })).unwrap())
        .unwrap();
    // %HOOK% would be expanded before the scripts run, so a child shell reads it.
    let command = if cfg!(windows) {
        r#"envtool & cmd /c "set" & exit 7"#
    } else {
        "envtool; env; exit 7"
    };
    let service = db
        .create_service(
            serde_json::from_value(json!({
                "project_id": project.id, "name": "api", "kind": "python", "root_dir": dir,
                "command": command, "runtime_id": env.id,
                "env_json": "{\"MODE\":\"service\"}",
            }))
            .unwrap(),
        )
        .unwrap();
    assert_eq!(service.runtime_id.as_ref(), Some(&env.id));

    pm.start_service(&db, &secrets, &service.id).await.unwrap();
    for _ in 0..100 {
        if pm.get_snapshots().iter().any(|s| s.exit_code.is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let snapshot = pm.get_snapshots().remove(0);
    assert_eq!(snapshot.exit_code, Some(7));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let lines: Vec<String> = pm
        .get_logs(&service.id, None)
        .into_iter()
        .map(|entry| entry.text)
        .collect();
    let has = |line: &str| lines.iter().any(|l| l == line);
    assert!(lines[0].contains("Python 3.11 (Conda: shop)"), "{lines:?}");
    assert!(has("tool-found"), "{lines:?}");
    assert!(has("SAVED=from-conda"), "{lines:?}");
    assert!(has("MODE=service"), "service settings win: {lines:?}");
    assert!(has("CONDA_DEFAULT_ENV=shop"), "{lines:?}");
    assert!(has(&format!("HOOK={}", home.display())), "{lines:?}");
    assert!(!has("noise"), "{lines:?}");
    // Activation is an internal step, not part of the command shown to the user.
    assert!(!lines
        .iter()
        .any(|l| l.contains("cmd:") && l.contains("activate.d")));

    // The environment was removed: starting with some other Python would only confuse.
    fs::remove_dir_all(&home).unwrap();
    let error = pm
        .start_service(&db, &secrets, &service.id)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("shop"), "{error}");
}
