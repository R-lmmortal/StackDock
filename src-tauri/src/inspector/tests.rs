use super::*;

#[test]
fn inspects_cola_gradle_topology_real_name_middleware_and_directory_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("demo-workspace");
    fs::create_dir_all(root.join("demo-app/src/main/java/com/demo/app")).unwrap();
    fs::create_dir_all(root.join("demo-controller/src/main/java/com/demo/web")).unwrap();
    fs::create_dir_all(root.join("demo-infrastructure/src/main/java/com/demo/infra")).unwrap();
    fs::create_dir_all(root.join("start/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(root.join("start/src/main/resources")).unwrap();
    fs::create_dir_all(root.join("demo-ui/src")).unwrap();

    fs::write(root.join("gradlew.bat"), "@echo off\n").unwrap();
    fs::write(
            root.join("settings.gradle"),
            "rootProject.name = 'demo-platform'\ninclude 'demo-app', 'demo-controller', 'demo-infrastructure', 'start'\n",
        )
        .unwrap();
    fs::write(
            root.join("start/build.gradle"),
            "plugins { id 'org.springframework.boot' version '3.3.0' }\ndependencies {\n  implementation project(':demo-controller')\n  implementation project(':demo-app')\n  implementation project(':demo-infrastructure')\n}\n",
        )
        .unwrap();
    fs::write(
        root.join("demo-controller/build.gradle"),
        "dependencies { implementation project(':demo-app') }\n",
    )
    .unwrap();
    fs::write(
        root.join("demo-app/build.gradle"),
        "dependencies { implementation project(':demo-infrastructure') }\n",
    )
    .unwrap();
    fs::write(
            root.join("demo-infrastructure/build.gradle"),
            "dependencies { implementation 'com.mysql:mysql-connector-j:8.0.33'\n implementation 'org.springframework.boot:spring-boot-starter-data-redis' }\n",
        )
        .unwrap();
    fs::write(
            root.join("start/src/main/java/com/demo/DemoServerApplication.java"),
            "package com.demo;\n@SpringBootApplication\npublic class DemoServerApplication { public static void main(String[] args) {} }\n",
        )
        .unwrap();
    fs::write(
            root.join("start/src/main/resources/application.yml"),
            "spring:\n  application:\n    name: demo-order-backend\n  profiles:\n    active: dev\n  datasource:\n    url: jdbc:mysql://127.0.0.1:3306/demo_db?useSSL=false\n  redis:\n    host: 127.0.0.1\n    port: 6379\nserver:\n  port: 8787\n  servlet:\n    context-path: /api\n",
        )
        .unwrap();
    fs::write(
        root.join("demo-ui/package.json"),
        r#"{"name":"demo-ui","dependencies":{"vite":"^6.0.0","vue":"^3.5.0"}}"#,
    )
    .unwrap();
    fs::write(
            root.join("demo-ui/vite.config.ts"),
            "export default { server: { port: 9898, proxy: { '/api': { target: 'http://127.0.0.1:8787' } } } }",
        )
        .unwrap();

    let backend_svc = Service {
        id: "svc-back".into(),
        project_id: "proj-1".into(),
        name: "start".into(),
        kind: "java_gradle".into(),
        root_dir: root.to_string_lossy().to_string(),
        working_dir: root.to_string_lossy().to_string(),
        module_name: ":start".into(),
        command: "gradlew.bat :start:bootRun".into(),
        pre_command: "gradlew.bat :start:assemble -x test".into(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(8787),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let ui_svc = Service {
        id: "svc-ui".into(),
        project_id: "proj-1".into(),
        name: "demo-ui".into(),
        kind: "node".into(),
        root_dir: root.join("demo-ui").to_string_lossy().to_string(),
        working_dir: root.join("demo-ui").to_string_lossy().to_string(),
        module_name: String::new(),
        command: "pnpm run dev".into(),
        pre_command: String::new(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(9898),
        auto_start_order: 1,
        auto_build_before_start: false,
        sort_order: 1,
        created_at: String::new(),
        updated_at: String::new(),
    };

    let arch =
        inspect_service_architecture(&backend_svc, None, &[backend_svc.clone(), ui_svc], None)
            .unwrap();
    assert_eq!(
        arch.detected_app_name.as_deref(),
        Some("demo-order-backend")
    );
    assert_eq!(
        arch.main_class.as_deref(),
        Some("com.demo.DemoServerApplication")
    );
    assert_eq!(arch.context_path.as_deref(), Some("/api"));
    assert_eq!(arch.active_profiles, vec!["dev"]);
    assert!(arch.architecture_pattern.contains("COLA / DDD"));
    assert!(arch
        .edges
        .iter()
        .any(|e| e.from == ":start" && e.to == ":demo-controller"));
    assert!(arch
        .edges
        .iter()
        .any(|e| e.from == ":demo-controller" && e.to == ":demo-app"));
    assert!(arch
        .edges
        .iter()
        .any(|e| e.from == ":demo-app" && e.to == ":demo-infrastructure"));
    assert!(arch
        .edges
        .iter()
        .any(|e| e.from == "fe:demo-ui" && e.to == ":start" && e.scope == "proxy"));
    assert!(arch
        .external_components
        .iter()
        .any(|c| c.name == "MySQL" && c.target.as_deref() == Some("127.0.0.1:3306/demo_db")));
    assert!(arch
        .external_components
        .iter()
        .any(|c| c.name == "Redis" && c.target.as_deref() == Some("127.0.0.1:6379")));
    assert!(!arch.directory_tree.is_empty());
    // Current module (`start`) should be prioritized at the top of the directory tree.
    assert_eq!(arch.directory_tree[0].name, "start");
    assert!(arch.directory_tree[0].highlight);
}

#[test]
fn directory_tree_scopes_standalone_subdir_and_ranks_modules_ahead_of_docs() {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("acme-workspace");
    let ui_dir = workspace.join("web-ui");
    fs::create_dir_all(workspace.join("_scratch_preview")).unwrap();
    fs::create_dir_all(workspace.join("docs/notes")).unwrap();
    fs::create_dir_all(ui_dir.join("src/components")).unwrap();
    fs::create_dir_all(ui_dir.join("public")).unwrap();
    fs::write(
        ui_dir.join("package.json"),
        r#"{"name":"web-ui","dependencies":{"react":"19.0.0"}}"#,
    )
    .unwrap();

    let project = Project {
        id: "proj-1".into(),
        name: "acme-workspace".into(),
        root_dir: workspace.to_string_lossy().to_string(),
        default_jdk_id: None,
        default_maven_id: None,
        default_gradle_id: None,
        default_node_id: None,
        default_python_id: None,
        default_go_id: None,
        wait_for_port_ready: false,
        notes: String::new(),
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let ui_svc = Service {
        id: "svc-ui".into(),
        project_id: "proj-1".into(),
        name: "web-ui".into(),
        kind: "node".into(),
        root_dir: ui_dir.to_string_lossy().to_string(),
        working_dir: ui_dir.to_string_lossy().to_string(),
        module_name: String::new(),
        command: "pnpm run dev".into(),
        pre_command: String::new(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(9898),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    let arch =
        inspect_service_architecture(&ui_svc, Some(&project), std::slice::from_ref(&ui_svc), None)
            .unwrap();
    // Standalone subdirectory frontend should root its directory tree at `web-ui`, not parent workspace.
    assert!(
        arch.root_dir.ends_with("web-ui"),
        "expected root_dir to end with web-ui, got {}",
        arch.root_dir
    );
    assert!(arch
        .directory_tree
        .iter()
        .all(|n| n.name != "_scratch_preview" && n.name != "docs"));
    // `src` should appear first inside `web-ui`.
    assert_eq!(arch.directory_tree[0].name, "src");
}

#[test]
fn inspects_python_fastapi_architecture_middleware_and_ignores_venv() {
    let tmp = tempfile::tempdir().unwrap();
    let py_dir = tmp.path().join("ai-backend");
    fs::create_dir_all(py_dir.join("app/routers")).unwrap();
    fs::create_dir_all(py_dir.join(".venv/Lib/site-packages")).unwrap();
    fs::create_dir_all(py_dir.join("venv/Scripts")).unwrap();
    fs::write(py_dir.join("uv.lock"), "version = 1\n").unwrap();
    fs::write(
        py_dir.join("pyproject.toml"),
        r#"[project]
name = "agent-service"
dependencies = ["fastapi", "uvicorn", "sqlalchemy", "psycopg[binary]", "redis", "celery", "openai"]
"#,
    )
    .unwrap();
    fs::write(
        py_dir.join("app/main.py"),
        "from fastapi import FastAPI\napp = FastAPI()\n",
    )
    .unwrap();
    fs::write(py_dir.join("app/routers/chat.py"), "def chat(): pass\n").unwrap();

    let py_svc = Service {
        id: "svc-py".into(),
        project_id: "proj-py".into(),
        name: "ai-backend".into(),
        kind: "python".into(),
        root_dir: py_dir.to_string_lossy().to_string(),
        working_dir: py_dir.to_string_lossy().to_string(),
        module_name: String::new(),
        command: "uv run uvicorn app.main:app --reload --port 8000".into(),
        pre_command: "uv sync".into(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(8000),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };

    let arch =
        inspect_service_architecture(&py_svc, None, std::slice::from_ref(&py_svc), None).unwrap();
    assert_eq!(arch.detected_app_name.as_deref(), Some("agent-service"));
    assert_eq!(arch.build_tool_label, "Python (uv)");
    assert!(arch.architecture_pattern.contains("FastAPI"));
    assert_eq!(arch.modules[0].source_files, 2);
    assert!(arch
        .external_components
        .iter()
        .any(|c| c.name == "PostgreSQL"));
    assert!(arch.external_components.iter().any(|c| c.name == "Redis"));
    assert!(arch.external_components.iter().any(|c| c.name == "Celery"));
    assert!(arch
        .external_components
        .iter()
        .any(|c| c.name == "OpenAI / LLM"));
    assert!(arch
        .directory_tree
        .iter()
        .all(|n| n.name != ".venv" && n.name != "venv"));
}

#[cfg(unix)]
#[test]
fn inspector_handles_symlink_cycles_without_looping_or_duplicate_counts() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("cyclic-app");
    fs::create_dir_all(dir.join("src/main/java/com/demo")).unwrap();
    fs::write(
        dir.join("pom.xml"),
        "<project><artifactId>cyclic-app</artifactId></project>",
    )
    .unwrap();
    fs::write(
        dir.join("src/main/java/com/demo/App.java"),
        "@SpringBootApplication\npublic class App {}",
    )
    .unwrap();
    // Create cyclic symlinks at both source root and project root levels.
    symlink(
        dir.join("src/main"),
        dir.join("src/main/java/com/demo/loop-src"),
    )
    .unwrap();
    symlink(&dir, dir.join("loop-root")).unwrap();

    let svc = Service {
        id: "svc-cyc".into(),
        project_id: "p-cyc".into(),
        name: "cyclic-app".into(),
        kind: "java_maven".into(),
        root_dir: dir.to_string_lossy().to_string(),
        working_dir: dir.to_string_lossy().to_string(),
        module_name: String::new(),
        command: "mvn spring-boot:run".into(),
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
        created_at: String::new(),
        updated_at: String::new(),
    };

    let arch = inspect_service_architecture(&svc, None, std::slice::from_ref(&svc), None)
        .expect("inspector must terminate cleanly on symlink cycles");
    assert_eq!(arch.modules[0].source_files, 1);
    let loop_node = arch
        .directory_tree
        .iter()
        .find(|n| n.name == "loop-root")
        .expect("cyclic symlink entry may appear as leaf");
    assert!(
        loop_node.children.is_empty(),
        "cyclic symlink directory must not recursively expand its children"
    );
}

#[test]
fn inspects_go_module_name_middleware_and_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("shop");
    fs::create_dir_all(root.join("cmd/server")).unwrap();
    fs::create_dir_all(root.join("app/user")).unwrap();
    fs::write(
        root.join("go.mod"),
        "module acme.dev/shop\n\nrequire (\n\tgithub.com/labstack/echo/v4 v4.12.0\n\tgithub.com/jackc/pgx/v5 v5.6.0\n\tgithub.com/redis/go-redis/v9 v9.5.0\n\tgithub.com/segmentio/kafka-go v0.4.47 // indirect\n)\n",
    )
    .unwrap();
    fs::write(root.join("cmd/server/main.go"), "package main\n").unwrap();
    fs::write(root.join("app/user/user.go"), "package user\n").unwrap();

    let dir = root.to_string_lossy().to_string();
    let mut svc = Service {
        id: "svc-go".into(),
        project_id: "p".into(),
        name: "shop".into(),
        kind: "go".into(),
        root_dir: dir.clone(),
        working_dir: dir,
        module_name: "cmd/server".into(),
        command: "go run ./cmd/server".into(),
        pre_command: String::new(),
        jdk_id: None,
        runtime_id: None,
        jvm_args: String::new(),
        spring_profile: String::new(),
        env_json: "{}".into(),
        expected_port: Some(8080),
        auto_start_order: 0,
        auto_build_before_start: false,
        sort_order: 0,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let arch = inspect_service_architecture(&svc, None, &[], None).unwrap();
    assert_eq!(arch.detected_app_name.as_deref(), Some("shop-server"));
    assert_eq!(arch.build_tool_label, "Go Modules");
    assert!(arch.architecture_pattern.contains("Echo"));
    assert_eq!(arch.modules[0].source_files, 2);
    assert!(arch.modules[0].rel_path.ends_with("cmd/server"));
    let names: Vec<_> = arch.external_components.iter().map(|c| &c.name).collect();
    assert_eq!(names, ["PostgreSQL", "Redis"]);

    // The main package is unknown behind another launcher, so no rename is suggested.
    svc.command = "air".into();
    let arch = inspect_service_architecture(&svc, None, &[], None).unwrap();
    assert_eq!(arch.detected_app_name, None);
}

#[test]
fn go_artifact_ignores_dotfiles_and_non_executables_and_checks_working_dir_bin() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("svc-repo");
    let pkg_wd = root.join("cmd/worker");
    let bin_dir = pkg_wd.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::write(root.join("go.mod"), "module acme.dev/worker\n").unwrap();
    fs::write(pkg_wd.join("main.go"), "package main\nfunc main() {}\n").unwrap();

    // Only non-binary files in bin/ must neither mark build output nor appear as artifacts.
    fs::write(bin_dir.join(".DS_Store"), b"finder").unwrap();
    fs::write(bin_dir.join(".gitkeep"), b"").unwrap();
    fs::write(bin_dir.join("README"), b"docs").unwrap();

    let svc = Service {
        id: "svc-go-bin".into(),
        project_id: "p".into(),
        name: "worker".into(),
        kind: "go".into(),
        root_dir: root.to_string_lossy().to_string(),
        working_dir: pkg_wd.to_string_lossy().to_string(),
        module_name: "cmd/worker".into(),
        command: "go run .".into(),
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
        created_at: String::new(),
        updated_at: String::new(),
    };

    let arch_empty = inspect_service_architecture(&svc, None, &[], None).unwrap();
    assert!(!arch_empty.modules[0].has_build_output);
    assert!(arch_empty.latest_artifact.is_none());

    // Add a real Go binary in working_dir/bin/, then make .DS_Store newer than it.
    let bin_name = if cfg!(windows) {
        "worker.exe"
    } else {
        "worker"
    };
    let bin_path = bin_dir.join(bin_name);
    fs::write(&bin_path, b"#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&bin_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&bin_path, perms).unwrap();
    }
    let later = SystemTime::now() + Duration::from_secs(30);
    fs::File::options()
        .write(true)
        .open(bin_dir.join(".DS_Store"))
        .unwrap()
        .set_modified(later)
        .unwrap();

    let arch = inspect_service_architecture(&svc, None, &[], None).unwrap();
    assert!(
        arch.modules[0].has_build_output,
        "working_dir/bin binary should mark has_build_output even when module_dir != working_dir"
    );
    assert_eq!(
        arch.latest_artifact.as_ref().map(|a| a.name.as_str()),
        Some(bin_name),
        "dotfiles and non-executable files must never shadow a built Go binary"
    );
}
