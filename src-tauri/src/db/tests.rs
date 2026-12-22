use super::*;

#[test]
fn crud_cascade_delete_and_foreign_key_set_null() {
    let db = Database::open_in_memory().unwrap();

    // 1. Toolchains CRUD & default toggle
    let jdk8 = db
        .upsert_toolchain(ToolchainUpsertIn {
            id: None,
            kind: "jdk".into(),
            name: "JDK 8".into(),
            version: "1.8.0_392".into(),
            home_path: r"C:\Java\jdk1.8.0_392".into(),
            is_default: Some(true),
        })
        .unwrap();
    assert!(jdk8.is_default);

    let jdk21 = db
        .upsert_toolchain(ToolchainUpsertIn {
            id: None,
            kind: "jdk".into(),
            name: "JDK 21".into(),
            version: "21.0.5".into(),
            home_path: r"C:\Java\jdk-21.0.5".into(),
            is_default: Some(false),
        })
        .unwrap();
    assert!(!jdk21.is_default);

    db.set_default_toolchain(&jdk21.id).unwrap();
    assert_eq!(
        db.get_default_toolchain("jdk").unwrap().unwrap().id,
        jdk21.id
    );
    assert!(!db.get_toolchain(&jdk8.id).unwrap().unwrap().is_default);

    // 2. Project with default_jdk_id
    let project = db
        .create_project(ProjectCreateIn {
            name: "电商平台".into(),
            root_dir: r"E:\work\mall".into(),
            default_jdk_id: Some(jdk21.id.clone()),
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: true,
            notes: "多模块微服务".into(),
            sort_order: 0,
        })
        .unwrap();
    assert_eq!(project.default_jdk_id.as_deref(), Some(jdk21.id.as_str()));
    assert!(project.wait_for_port_ready);

    // 3. Services with service-level JDK override
    let services = db
        .batch_create_services(vec![
            ServiceCreateIn {
                project_id: project.id.clone(),
                name: "legacy-order".into(),
                kind: "java_maven".into(),
                root_dir: r"E:\work\mall".into(),
                working_dir: r"E:\work\mall".into(),
                module_name: "legacy-order".into(),
                command: "mvnw.cmd -pl legacy-order spring-boot:run".into(),
                pre_command: "mvnw.cmd -pl legacy-order -am install -DskipTests".into(),
                jdk_id: Some(jdk8.id.clone()),
                runtime_id: None,
                jvm_args: "-Xmx512m".into(),
                spring_profile: "dev".into(),
                env_json: r#"{"SERVER_PORT":"8081"}"#.into(),
                expected_port: Some(8081),
                auto_start_order: 1,
                auto_build_before_start: true,
                sort_order: 0,
            },
            ServiceCreateIn {
                project_id: project.id.clone(),
                name: "admin-web".into(),
                kind: "node".into(),
                root_dir: r"E:\work\mall\admin-web".into(),
                working_dir: r"E:\work\mall\admin-web".into(),
                module_name: String::new(),
                command: "pnpm run dev".into(),
                pre_command: String::new(),
                jdk_id: None,
                runtime_id: None,
                jvm_args: String::new(),
                spring_profile: String::new(),
                env_json: "{}".into(),
                expected_port: Some(5173),
                auto_start_order: 2,
                auto_build_before_start: false,
                sort_order: 1,
            },
        ])
        .unwrap();
    assert_eq!(services.len(), 2);
    assert_eq!(db.list_services(Some(&project.id)).unwrap().len(), 2);

    // 4. Delete jdk8 -> service.jdk_id becomes NULL via ON DELETE SET NULL
    db.delete_toolchain(&jdk8.id).unwrap();
    let reloaded_svc = db.get_service(&services[0].id).unwrap().unwrap();
    assert_eq!(reloaded_svc.jdk_id, None);

    // 5. Delete jdk21 -> project.default_jdk_id becomes NULL via ON DELETE SET NULL
    db.delete_toolchain(&jdk21.id).unwrap();
    let reloaded_proj = db.get_project(&project.id).unwrap().unwrap();
    assert_eq!(reloaded_proj.default_jdk_id, None);

    // 6. Delete project -> all child services deleted via ON DELETE CASCADE
    db.delete_project(&project.id).unwrap();
    assert!(db.list_services(None).unwrap().is_empty());
}

#[test]
fn delete_service_recovers_from_corrupted_workflow_json() {
    let db = Database::open_in_memory().unwrap();
    let project = db
        .create_project(ProjectCreateIn {
            name: "CorruptFlow".into(),
            root_dir: ".".into(),
            default_jdk_id: None,
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
        })
        .unwrap();
    let svc = db
        .create_service(ServiceCreateIn {
            project_id: project.id.clone(),
            name: "api".into(),
            kind: "custom".into(),
            root_dir: ".".into(),
            working_dir: ".".into(),
            module_name: String::new(),
            command: "echo ok".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: None,
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
        })
        .unwrap();

    db.set_setting(&crate::workflow::key(&project.id), "{broken json")
        .unwrap();
    db.delete_service(&svc.id)
        .expect("corrupted workflow JSON must not block service deletion");
    assert!(db.get_service(&svc.id).unwrap().is_none());
    assert_eq!(
        db.get_setting(&crate::workflow::key(&project.id), "{}"),
        "{}"
    );
}

#[test]
fn open_quarantines_corrupt_database_and_sidecars_then_recovers() {
    let tmp = tempfile::tempdir().unwrap();

    // 1. Direct sidecar quarantine moves main db + -wal / -shm / -journal cleanly.
    let sidecar_db = tmp.path().join("sidecar.db");
    fs::write(&sidecar_db, b"corrupt main").unwrap();
    fs::write(append_path_suffix(&sidecar_db, "-wal"), b"corrupt wal").unwrap();
    fs::write(append_path_suffix(&sidecar_db, "-shm"), b"corrupt shm").unwrap();
    fs::write(
        append_path_suffix(&sidecar_db, "-journal"),
        b"corrupt journal",
    )
    .unwrap();
    let backup = quarantine_corrupt_db_files(&sidecar_db).unwrap();
    assert!(!sidecar_db.exists());
    assert!(backup.is_file());
    assert!(append_path_suffix(&backup, "-wal").is_file());
    assert!(append_path_suffix(&backup, "-shm").is_file());
    assert!(append_path_suffix(&backup, "-journal").is_file());

    // 2. Corrupted (non-SQLite) data.db is automatically quarantined and recreated on open.
    let db_path = tmp.path().join("data.db");
    fs::write(&db_path, b"this is definitely not a valid sqlite database").unwrap();

    let db = Database::open(&db_path).expect("corrupt DB should auto-quarantine and recover");

    // Fresh database is fully usable and migrated.
    let project = db
        .create_project(ProjectCreateIn {
            name: "Recovered".into(),
            root_dir: ".".into(),
            default_jdk_id: None,
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
        })
        .unwrap();
    assert_eq!(project.name, "Recovered");

    // Original corrupt DB was quarantined to a `.corrupt-*` backup.
    let entries: Vec<String> = fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .collect();
    assert!(
        entries.iter().any(|n| n.starts_with("data.db.corrupt-")
            && !n.ends_with("-wal")
            && !n.ends_with("-shm")),
        "expected quarantined corrupt db backup in {entries:?}"
    );

    // Activity log records the recovery warning for user visibility.
    let logs = db.list_activity(10).unwrap();
    assert!(
        logs.iter()
            .any(|l| l.level == "warn" && l.message.contains("data.db.corrupt-")),
        "expected recovery warning in activity_logs: {logs:?}"
    );

    // 3. Corrupted B-tree inside a real SQLite file (triggers quick_check / DatabaseCorrupt)
    //    also quarantines and recovers cleanly.
    drop(db);
    let btree_path = tmp.path().join("btree.db");
    {
        let real_db = Database::open(&btree_path).unwrap();
        for i in 0..25 {
            real_db
                .set_setting(&format!("k-{i}"), &"x".repeat(512))
                .unwrap();
        }
        // Checkpoint WAL into main file before corrupting an interior page.
        let conn = real_db.lock_conn();
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }
    let mut raw = fs::read(&btree_path).unwrap();
    assert!(raw.len() > 8192);
    // Zero out interior B-tree page 2 while preserving the valid SQLite header on page 1.
    for b in &mut raw[4096..8192] {
        *b = 0xFF;
    }
    fs::write(&btree_path, &raw).unwrap();

    let recovered = Database::open(&btree_path)
        .expect("SQLite B-tree corruption should auto-quarantine and recover");
    assert!(recovered
        .list_activity(10)
        .unwrap()
        .iter()
        .any(|l| l.level == "warn" && l.message.contains("btree.db.corrupt-")));
}

#[test]
fn concurrent_immediate_transactions_across_connections_succeed_without_busy_error() {
    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("concurrent.db");
    let seed_db = Database::open(&db_path).unwrap();
    let project = seed_db
        .create_project(ProjectCreateIn {
            name: "Concurrent".into(),
            root_dir: ".".into(),
            default_jdk_id: None,
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: false,
            notes: String::new(),
            sort_order: 0,
        })
        .unwrap();

    let mut handles = Vec::new();
    for worker in 0..4 {
        let path = db_path.clone();
        let project_id = project.id.clone();
        handles.push(std::thread::spawn(move || {
            let conn_db = Database::open(&path).unwrap();
            for i in 0..8 {
                conn_db
                    .batch_create_services(vec![ServiceCreateIn {
                        project_id: project_id.clone(),
                        name: format!("svc-{worker}-{i}"),
                        kind: "custom".into(),
                        root_dir: ".".into(),
                        working_dir: ".".into(),
                        module_name: String::new(),
                        command: "echo ok".into(),
                        pre_command: String::new(),
                        jdk_id: None,
                        runtime_id: None,
                        jvm_args: String::new(),
                        spring_profile: String::new(),
                        env_json: "{}".into(),
                        expected_port: None,
                        auto_start_order: 0,
                        auto_build_before_start: false,
                        sort_order: 0,
                    }])
                    .unwrap();
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(seed_db.list_services(Some(&project.id)).unwrap().len(), 32);
}

#[test]
fn runtime_choices_survive_a_restart_and_clear_with_their_toolchain() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("data.db");
    let (python, project, service) = {
        let db = Database::open(&path).unwrap();
        let python = db
            .upsert_toolchain(ToolchainUpsertIn {
                id: None,
                kind: "python".into(),
                name: "Python 3.11 (Conda: shop)".into(),
                version: "3.11".into(),
                home_path: "/envs/shop".into(),
                is_default: None,
            })
            .unwrap();
        let project = db
            .create_project(serde_json::from_str(r#"{"name":"Shop"}"#).unwrap())
            .unwrap();
        assert_eq!(project.default_python_id, None);
        let service = db
            .create_service(
                serde_json::from_value(serde_json::json!({
                    "project_id": project.id, "name": "api", "kind": "python",
                    "root_dir": ".", "command": "python app.py", "runtime_id": python.id,
                }))
                .unwrap(),
            )
            .unwrap();
        let choice = serde_json::json!({ "default_python_id": python.id });
        db.update_project(&project.id, serde_json::from_value(choice).unwrap())
            .unwrap();
        (python.id, project.id, service.id)
    };

    // Opening again runs the migration on a database that already has the columns.
    let db = Database::open(&path).unwrap();
    let project_choice = || db.get_project(&project).unwrap().unwrap().default_python_id;
    let service_choice = || db.get_service(&service).unwrap().unwrap().runtime_id;
    assert_eq!(project_choice().as_ref(), Some(&python));
    assert_eq!(service_choice().as_ref(), Some(&python));
    // Changing something else keeps the choice.
    db.update_service(&service, serde_json::from_str(r#"{"name":"web"}"#).unwrap())
        .unwrap();
    assert_eq!(service_choice().as_ref(), Some(&python));

    db.delete_toolchain(&python).unwrap();
    assert_eq!(project_choice(), None);
    assert_eq!(service_choice(), None);
}
