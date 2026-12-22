use super::*;
use crate::toolchain::probe_toolchain_path;
use std::os::unix::fs::{symlink, PermissionsExt};

fn executable(file: &Path, output: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, format!("#!/bin/sh\necho '{output}'\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

fn environment(service: &Service, tools: &[Toolchain]) -> HashMap<String, String> {
    let launch = prepare_service_launch(
        service,
        None,
        tools,
        &InMemorySecretStore::new(),
        true,
        None,
        Path::new(&service.root_dir),
    )
    .unwrap();
    assert_eq!(launch.command_line, service.command);
    launch.env_overrides.into_iter().collect()
}

#[test]
fn explicit_conda_prefix_beats_local_venv_and_default_python() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    let local = tmp.path().join(".venv");
    executable(&local.join("bin/python"), "Python 3.11.0");
    let prefix = tmp.path().join("envs/中文 app");
    fs::create_dir_all(prefix.join("conda-meta")).unwrap();
    fs::create_dir_all(prefix.join("bin")).unwrap();
    let py = prefix.join("bin/python");
    symlink(local.join("bin/python"), &py).unwrap();
    let command = format!("'{}' -u run.py", py.display());
    let mut svc = test_service(&db, tmp.path(), "python", &command, "");
    let defaults = vec![db
        .upsert_toolchain(probe_toolchain_path("python", &local).unwrap())
        .unwrap()];
    let vars = environment(&svc, &defaults);
    assert_eq!(Path::new(&vars["CONDA_PREFIX"]), prefix);
    assert_eq!(vars["CONDA_DEFAULT_ENV"], "中文 app");
    assert!(!vars.contains_key("VIRTUAL_ENV"));
    let paths: Vec<_> = env::split_paths(&vars["PATH"]).collect();
    assert_eq!(paths[0], prefix.join("bin"));
    assert!(!paths.contains(&local.join("bin")));
    let tool = probe_toolchain_path("python", &py).unwrap();
    assert_eq!(Path::new(&tool.home_path), prefix);
    assert!(tool.name.contains("Conda") && tool.name.contains("中文 app"));
    let overview = crate::inspector::inspect_service_architecture(&svc, None, &[], None).unwrap();
    assert_eq!(overview.build_tool_label, "Python (Conda: 中文 app)");
    svc.kind = "custom".into();
    svc.command = format!("exec {command}");
    let vars = environment(&svc, &defaults);
    assert_eq!(Path::new(&vars["CONDA_PREFIX"]), prefix);
    svc.kind = "python".into();
    svc.command = "python run.py".into();
    let vars = environment(&svc, &defaults);
    assert_eq!(Path::new(&vars["VIRTUAL_ENV"]), local);
    assert!(!vars.contains_key("CONDA_PREFIX"));
    let other = tmp.path().join("other");
    fs::create_dir(&other).unwrap();
    svc.working_dir = other.display().to_string();
    svc.root_dir = svc.working_dir.clone();
    let global = db.upsert_toolchain(tool).unwrap();
    db.set_default_toolchain(&global.id).unwrap();
    let vars = environment(&svc, &db.list_toolchains(None).unwrap());
    assert_eq!(Path::new(&vars["CONDA_PREFIX"]), prefix);
    assert_eq!(
        env::split_paths(&vars["PATH"]).next().unwrap(),
        prefix.join("bin")
    );
}
