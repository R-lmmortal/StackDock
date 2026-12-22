use super::*;
use crate::models::ToolchainUpsertIn;
use crate::secrets::InMemorySecretStore;
use serde_json::json;

#[test]
fn mixed_secret_references_do_not_hide_plaintext() {
    let vars = BTreeMap::from([
        (
            "DB_URL".into(),
            "jdbc:mysql://localhost/db?user={{secret:USER}}&password=plain".into(),
        ),
        (
            "AUTH_URL".into(),
            "mysql://{{secret:USER}}:plain@host/db".into(),
        ),
        (
            "MULTI_URL".into(),
            "https://host/?token={{secret:T}}&api_key=plain".into(),
        ),
        ("TOKEN".into(), "{{secret:T}}plain".into()),
        (
            "QUERY".into(),
            "https://host/?password=plain{{secret:P}}".into(),
        ),
        (
            "SAFE_URL".into(),
            "mysql://{{secret:USER}}:{{secret:PW}}@host/db?token={{secret:T}}".into(),
        ),
        ("PASSWORD".into(), "{{secret:PW}}".into()),
    ]);
    let mut redacted = Vec::new();
    let mut warnings = Vec::new();
    let clean = sanitize_env_map("local", &vars, true, &mut redacted, &mut warnings);
    assert_eq!(clean["DB_URL"], "");
    assert!(!clean.values().any(|value| value.contains("plain")));
    assert_eq!(clean["SAFE_URL"], vars["SAFE_URL"]);
    assert_eq!(clean["PASSWORD"], vars["PASSWORD"]);
    assert_eq!(redacted.len(), 5);
    assert!(warnings.is_empty());
    assert_eq!(
        sanitize_env_map("local", &vars, false, &mut vec![], &mut warnings),
        vars
    );
    assert_eq!(warnings.len(), 5);
}

#[test]
fn bundle_export_redacts_secrets_and_roundtrips_into_new_root_with_toolchain_match() {
    let src_dir = tempfile::tempdir().unwrap();
    let web_dir = src_dir.path().join("frontend");
    fs::create_dir_all(&web_dir).unwrap();

    let src_db = Database::open_in_memory().unwrap();
    let jdk21 = src_db
        .upsert_toolchain(ToolchainUpsertIn {
            id: None,
            kind: "jdk".into(),
            name: "Temurin 21".into(),
            version: "21.0.4".into(),
            home_path: r"C:\jdks\temurin-21".into(),
            is_default: Some(true),
        })
        .unwrap();
    let jdk8 = src_db
        .upsert_toolchain(ToolchainUpsertIn {
            id: None,
            kind: "jdk".into(),
            name: "Corretto 8".into(),
            version: "1.8.0_402".into(),
            home_path: r"C:\jdks\corretto-8".into(),
            is_default: Some(false),
        })
        .unwrap();

    let proj = src_db
        .create_project(ProjectCreateIn {
            name: "Commerce".into(),
            root_dir: src_dir.path().to_string_lossy().to_string(),
            default_jdk_id: Some(jdk21.id.clone()),
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: true,
            notes: "Local stack".into(),
            sort_order: 0,
        })
        .unwrap();

    let api = src_db
            .create_service(
                serde_json::from_value(json!({
                    "project_id": proj.id,
                    "name": "gateway",
                    "kind": "java_maven",
                    "root_dir": src_dir.path().to_string_lossy(),
                    "working_dir": src_dir.path().to_string_lossy(),
                    "module_name": "gateway",
                    "command": "mvnw.cmd -pl gateway spring-boot:run",
                    "jdk_id": jdk8.id,
                    "expected_port": 8080,
                    "env_json": r#"{"DB_PASSWORD":"super-secret","API_TOKEN":"{{secret:GW_TOKEN}}","REDIS_URL":"redis://:pw123@127.0.0.1:6379","PUBLIC_MODE":"dev"}"#
                }))
                .unwrap(),
            )
            .unwrap();

    let web = src_db
        .create_service(
            serde_json::from_value(json!({
                "project_id": proj.id,
                "name": "admin-web",
                "kind": "node",
                "root_dir": web_dir.to_string_lossy(),
                "working_dir": web_dir.to_string_lossy(),
                "command": "pnpm run dev",
                "expected_port": 5173
            }))
            .unwrap(),
        )
        .unwrap();

    let mut wf = Workflow::default();
    wf.sets.insert("full".into(), vec![web.id.clone()]);
    wf.requires.insert(web.id.clone(), vec![api.id.clone()]);
    wf.probes.insert(
        api.id.clone(),
        ReadinessProbe {
            http_path: "/actuator/health".into(),
            log_pattern: "Started Gateway".into(),
        },
    );
    wf.environments.insert(
        "local".into(),
        BTreeMap::from([
            ("JWT_SECRET".into(), "plain-jwt".into()),
            ("STRIPE_KEY".into(), "{{secret:STRIPE_SK}}".into()),
            (
                "DB_URL".into(),
                "jdbc:mysql://localhost/db?user={{secret:USER}}&password=mixed-plain".into(),
            ),
        ]),
    );
    wf.active = "local".into();
    wf.save(&src_db, &proj.id).unwrap();

    let bundle_file = src_dir.path().join("commerce.stackdock.json");
    let report = export_project_bundle(&src_db, &proj.id, &bundle_file, true).unwrap();
    assert_eq!(report.service_count, 2);
    assert_eq!(report.set_count, 1);
    assert_eq!(report.env_count, 1);
    assert_eq!(report.redacted_keys.len(), 4);

    let raw = fs::read_to_string(&bundle_file).unwrap();
    assert!(!raw.contains("super-secret"));
    assert!(!raw.contains("pw123"));
    assert!(!raw.contains("plain-jwt"));
    assert!(!raw.contains("mixed-plain"));
    assert!(!raw.contains(r"C:\jdks\temurin-21"));
    assert!(raw.contains("{{secret:GW_TOKEN}}"));
    assert!(raw.contains("{{secret:STRIPE_SK}}"));

    // Import into a brand-new machine DB and directory
    let dst_dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dst_dir.path().join("frontend")).unwrap();
    let dst_db = Database::open_in_memory().unwrap();
    let dst_jdk21 = dst_db
        .upsert_toolchain(ToolchainUpsertIn {
            id: None,
            kind: "jdk".into(),
            name: "Oracle JDK 21".into(),
            version: "21.0.6".into(),
            home_path: r"D:\tools\jdk-21".into(),
            is_default: Some(true),
        })
        .unwrap();
    let dst_secrets = InMemorySecretStore::new();
    dst_secrets.set("GW_TOKEN", "tok-1").unwrap();

    let preview = preview_project_bundle(&dst_db, &dst_secrets, &bundle_file).unwrap();
    assert_eq!(preview.service_count, 2);
    assert_eq!(preview.probe_count, 1);
    assert_eq!(preview.missing_secrets, vec!["STRIPE_SK".to_string()]);
    // JDK 21 matched by major version, JDK 8 unmatched -> 1 warning
    assert!(preview
        .toolchain_matches
        .iter()
        .any(|m| m.target == "project.jdk" && m.matched_name.as_deref() == Some("Oracle JDK 21")));
    assert!(preview
        .toolchain_matches
        .iter()
        .any(|m| m.target == "service:gateway" && m.matched_name.is_none()));

    let imported = import_project_bundle(
        &dst_db,
        &dst_secrets,
        &bundle_file,
        dst_dir.path(),
        Some("Commerce Copy"),
    )
    .unwrap();
    assert_eq!(imported.project.name, "Commerce Copy");
    assert_eq!(imported.project.default_jdk_id, Some(dst_jdk21.id));
    assert_eq!(imported.services.len(), 2);
    let new_api = imported
        .services
        .iter()
        .find(|s| s.name == "gateway")
        .unwrap();
    let new_web = imported
        .services
        .iter()
        .find(|s| s.name == "admin-web")
        .unwrap();
    assert_ne!(new_api.id, api.id);
    assert_eq!(new_api.jdk_id, None);
    assert!(Path::new(&new_web.working_dir).ends_with("frontend"));

    let dst_wf = Workflow::load(&dst_db, &imported.project.id).unwrap();
    assert_eq!(dst_wf.sets["full"], vec![new_web.id.clone()]);
    assert_eq!(dst_wf.requires[&new_web.id], vec![new_api.id.clone()]);
    assert_eq!(dst_wf.probes[&new_api.id].http_path, "/actuator/health");
    assert_eq!(dst_wf.active, "local");
}

#[test]
fn bundle_import_rejects_path_traversal_and_bad_schema_without_dirtying_db() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let secrets = InMemorySecretStore::new();

    let bad_ver = dir.path().join("bad-ver.json");
    fs::write(
        &bad_ver,
        r#"{"schema_version":99,"exported_at":"","project":{"name":"x"},"services":[]}"#,
    )
    .unwrap();
    assert!(preview_project_bundle(&db, &secrets, &bad_ver).is_err());

    let traversal = dir.path().join("traversal.json");
    fs::write(
        &traversal,
        r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "evil"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "custom",
                    "root_rel": "..\\outside",
                    "working_rel": ".",
                    "command": "echo hi"
                }]
            }"#,
    )
    .unwrap();
    assert!(import_project_bundle(&db, &secrets, &traversal, dir.path(), None).is_err());
    assert!(db.list_projects().unwrap().is_empty());

    // Preview must fail fast on unsupported service kind or port 0.
    let bad_kind = dir.path().join("bad-kind.json");
    fs::write(
        &bad_kind,
        r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "bad"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "ruby",
                    "root_rel": ".",
                    "working_rel": ".",
                    "command": "bundle exec rails s"
                }]
            }"#,
    )
    .unwrap();
    assert!(preview_project_bundle(&db, &secrets, &bad_kind).is_err());

    let bad_port = dir.path().join("bad-port.json");
    fs::write(
        &bad_port,
        r#"{
                "schema_version": 1,
                "exported_at": "",
                "project": {"name": "bad"},
                "services": [{
                    "key": "s1",
                    "name": "s1",
                    "kind": "custom",
                    "root_rel": ".",
                    "working_rel": ".",
                    "command": "echo hi",
                    "expected_port": 0
                }]
            }"#,
    )
    .unwrap();
    assert!(preview_project_bundle(&db, &secrets, &bad_port).is_err());
}

#[test]
fn relativize_path_handles_multibyte_paths_without_panicking_and_redacts_jdbc_query_passwords() {
    // Multi-byte UTF-8 paths where byte-length difference could land mid-character must never panic.
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("项目根");
    let sub = proj.join("前端服务/web");
    fs::create_dir_all(&sub).unwrap();
    let rel = relativize_path(&proj.to_string_lossy(), &sub.to_string_lossy());
    assert_eq!(rel.as_deref(), Some("前端服务/web"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let short_link = tmp.path().join("中");
        symlink(&proj, &short_link).unwrap();
        let via_link = short_link.join("前端服务/web");
        let rel_link = relativize_path(&proj.to_string_lossy(), &via_link.to_string_lossy());
        assert_eq!(rel_link.as_deref(), Some("前端服务/web"));
    }

    // URL query credentials and authority credentials are redacted, benign URLs are preserved.
    assert!(is_sensitive_env(
        "SPRING_DATASOURCE_URL",
        "jdbc:mysql://127.0.0.1:3306/app?useSSL=false&password=plain123"
    ));
    assert!(is_sensitive_env(
        "MONGO_URI",
        "mongodb+srv://admin:s3cr3t@cluster.local?retryWrites=true"
    ));
    assert!(!is_sensitive_env(
        "SPRING_DATASOURCE_URL",
        "jdbc:mysql://127.0.0.1:3306/app?useSSL=false&password={{secret:DB_PW}}"
    ));
    assert!(!is_sensitive_env(
        "CALLBACK_URL",
        "https://example.com?email=a:b@example.com"
    ));
}

#[test]
fn conda_environments_match_by_name_and_not_by_python_version() {
    let tool = |id: &str, name: &str, version: &str| Toolchain {
        id: id.into(),
        kind: "python".into(),
        name: name.into(),
        version: version.into(),
        home_path: String::new(),
        is_default: false,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let local = [
        tool("etl", "Python 3.11.9 (Conda: etl)", "3.11.9"),
        tool("shop", "Python 3.11.4 (Conda: shop)", "3.11.4"),
    ];
    let wanted = |name: &str| {
        let hint = BundleToolchainHint {
            kind: "python".into(),
            name: name.into(),
            version: "3.11.9".into(),
        };
        match_local_toolchain(&hint, &local).map(|tc| tc.id.as_str())
    };
    assert_eq!(wanted("Python 3.11.9 (Conda: shop)"), Some("shop"));
    assert_eq!(wanted("Python 3.11.9 (Conda: gone)"), None);
    assert_eq!(wanted("Python 3.11.9"), Some("etl"));
}
