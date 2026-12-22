use super::discover::distinct_homes;
use super::*;

fn mk_tc(id: &str, kind: &str, name: &str, version: &str, is_default: bool) -> Toolchain {
    Toolchain {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        version: version.into(),
        home_path: format!(r"C:\tools\{id}"),
        is_default,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn mk_project(default_jdk_id: Option<&str>) -> Project {
    Project {
        id: "p1".into(),
        name: "Demo".into(),
        root_dir: r"E:\demo".into(),
        default_jdk_id: default_jdk_id.map(str::to_string),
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
    }
}

fn mk_service(jdk_id: Option<&str>) -> Service {
    Service {
        id: "s1".into(),
        project_id: "p1".into(),
        name: "api".into(),
        kind: "java_maven".into(),
        root_dir: r"E:\demo".into(),
        working_dir: r"E:\demo".into(),
        module_name: String::new(),
        command: "mvnw.cmd spring-boot:run".into(),
        pre_command: String::new(),
        jdk_id: jdk_id.map(str::to_string),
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
    }
}

#[test]
fn parses_java_8_17_21_and_build_tool_versions() {
    let j8 = "java version \"1.8.0_392\"\nJava(TM) SE Runtime Environment (build 1.8.0_392-b08)";
    let v8 = parse_java_version_output(j8).unwrap();
    assert_eq!(v8, "1.8.0_392");
    assert_eq!(extract_java_major_version(&v8), Some(8));

    let j17 =
        "openjdk version \"17.0.12\" 2024-07-16 LTS\nOpenJDK Runtime Environment Temurin-17.0.12+7";
    let v17 = parse_java_version_output(j17).unwrap();
    assert_eq!(v17, "17.0.12");
    assert_eq!(extract_java_major_version(&v17), Some(17));

    let j21 =
        "openjdk version \"21.0.5\" 2024-10-15 LTS\nOpenJDK 64-Bit Server VM Corretto-21.0.5.11.1";
    let v21 = parse_java_version_output(j21).unwrap();
    assert_eq!(v21, "21.0.5");
    assert_eq!(extract_java_major_version(&v21), Some(21));

    assert_eq!(
        parse_maven_version_output("Apache Maven 3.9.9 (8e8979bf)\nMaven home: C:\\mvn"),
        Some("3.9.9".into())
    );
    assert_eq!(
            parse_gradle_version_output("------------------------------------------------------------\nGradle 8.10.2\n------------------------------------------------------------"),
            Some("8.10.2".into())
        );
    assert_eq!(
        parse_node_version_output("v22.11.0\r\n"),
        Some("22.11.0".into())
    );
    assert_eq!(
        parse_python_version_output("Python 3.12.7\r\n"),
        Some("3.12.7".into())
    );

    let tmp = tempfile::tempdir().unwrap();
    let venv = tmp.path().join(".venv");
    #[cfg(windows)]
    {
        fs::create_dir_all(venv.join("Scripts")).unwrap();
        fs::write(venv.join("Scripts/python.exe"), b"").unwrap();
    }
    #[cfg(not(windows))]
    {
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::write(venv.join("bin/python3"), b"").unwrap();
    }
    assert_eq!(find_local_python_venv(tmp.path(), tmp.path()), Some(venv));
}

#[test]
fn resolves_jdk_with_strict_three_tier_priority() {
    let jdk8 = mk_tc("jdk8", "jdk", "JDK 8", "1.8.0_392", false);
    let jdk17 = mk_tc("jdk17", "jdk", "JDK 17", "17.0.12", false);
    let jdk21 = mk_tc("jdk21", "jdk", "JDK 21", "21.0.5", true);
    let tcs = vec![jdk8.clone(), jdk17.clone(), jdk21.clone()];

    // 1. Service override wins over project default and global default
    let proj = mk_project(Some("jdk17"));
    let svc_override = mk_service(Some("jdk8"));
    let r1 = resolve_effective_jdk(&svc_override, Some(&proj), &tcs);
    assert_eq!(r1.source, ResolutionSource::ServiceOverride);
    assert_eq!(r1.toolchain.unwrap().id, "jdk8");

    // 2. Project default wins over global default when service has no override
    let svc_inherit = mk_service(None);
    let r2 = resolve_effective_jdk(&svc_inherit, Some(&proj), &tcs);
    assert_eq!(r2.source, ResolutionSource::ProjectDefault);
    assert_eq!(r2.toolchain.unwrap().id, "jdk17");

    // 3. Global default used when neither service nor project sets JDK
    let proj_none = mk_project(None);
    let r3 = resolve_effective_jdk(&svc_inherit, Some(&proj_none), &tcs);
    assert_eq!(r3.source, ResolutionSource::GlobalDefault);
    assert_eq!(r3.toolchain.unwrap().id, "jdk21");

    // 4. Fallback to SystemPath when no global default exists
    let tcs_no_default = vec![jdk8, jdk17];
    let r4 = resolve_effective_jdk(&svc_inherit, Some(&proj_none), &tcs_no_default);
    assert_eq!(r4.source, ResolutionSource::SystemPath);
    assert!(r4.toolchain.is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn macos_jdk_normalization_handles_bundles_homebrew_and_skips_apple_stub() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle_home = tmp
        .path()
        .join("temurin-21.jdk")
        .join("Contents")
        .join("Home");
    fs::create_dir_all(bundle_home.join("bin")).unwrap();
    fs::write(bundle_home.join("bin/java"), b"").unwrap();
    fs::write(
        bundle_home.join("release"),
        "JAVA_VERSION=\"21.0.5\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\n",
    )
    .unwrap();

    let probed = probe_toolchain_path("jdk", &tmp.path().join("temurin-21.jdk")).unwrap();
    assert_eq!(probed.version, "21.0.5");
    assert_eq!(PathBuf::from(&probed.home_path), bundle_home);

    let brew_root = tmp.path().join("openjdk@17");
    let brew_home = brew_root
        .join("libexec")
        .join("openjdk.jdk")
        .join("Contents")
        .join("Home");
    fs::create_dir_all(brew_home.join("bin")).unwrap();
    fs::write(brew_home.join("bin/java"), b"").unwrap();
    fs::write(brew_home.join("release"), "JAVA_VERSION=\"17.0.12\"\n").unwrap();

    let probed_brew = probe_toolchain_path("jdk", &brew_root).unwrap();
    assert_eq!(probed_brew.version, "17.0.12");
    assert_eq!(PathBuf::from(&probed_brew.home_path), brew_home);

    assert!(
        probe_toolchain_path("jdk", Path::new("/usr")).is_none(),
        "/usr/bin/java Apple stub must not be registered as a JDK"
    );
}

#[test]
fn probes_go_sdk_from_version_file_and_rejects_shims() {
    assert_eq!(
        parse_go_version_output("go version go1.24.1 windows/amd64\r\n"),
        Some("1.24.1".into())
    );
    assert_eq!(
        parse_go_version_output("go version go1.25rc1 darwin/arm64"),
        Some("1.25rc1".into())
    );

    let tmp = tempfile::tempdir().unwrap();
    let exe = if cfg!(windows) { "go.exe" } else { "go" };
    let sdk = tmp.path().join("go");
    fs::create_dir_all(sdk.join("bin")).unwrap();
    fs::write(sdk.join("bin").join(exe), b"").unwrap();
    fs::write(sdk.join("VERSION"), "go1.23.4\ntime 2024-11-27\n").unwrap();
    let probed = probe_toolchain_path("go", &sdk.join("bin").join(exe)).unwrap();
    assert_eq!(probed.kind, "go");
    assert_eq!(probed.name, "Go 1.23.4");
    assert_eq!(probed.version, "1.23.4");
    assert!(!probed.home_path.ends_with("bin"));

    let shims = tmp.path().join("shims");
    fs::create_dir_all(&shims).unwrap();
    fs::write(shims.join(exe), b"").unwrap();
    assert!(probe_toolchain_path("go", &shims.join(exe)).is_none());
}

fn managed(kind: &str, home: &Path, vars: &[(&str, &Path)]) -> Vec<PathBuf> {
    let var = |name: &str| {
        let found = vars.iter().find(|(key, _)| *key == name);
        found.map(|(_, path)| path.to_path_buf())
    };
    let env = ManagerEnv {
        home: Some(home),
        var: &var,
        // Do not mix a real system installation into the fixture's managed runtimes.
        system_conda_roots: &[],
    };
    managed_candidates(kind, &env)
}

fn make_dir(root: &Path, rel: &str) -> PathBuf {
    let dir: PathBuf = root.join(rel).components().collect();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    // A junction, unlike a symbolic link, needs no extra privilege.
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn lists_every_vfox_version_from_default_shared_and_custom_locations() {
    let tmp = tempfile::tempdir().unwrap();
    let home = make_dir(tmp.path(), "user");
    let shared = make_dir(tmp.path(), "shared");
    let custom = make_dir(tmp.path(), "custom sdks");
    let expected = vec![
        make_dir(&shared, "cache/java/v-21.0.2/java-21.0.2"),
        make_dir(&custom, "cache/java/v-11.0.2/java-11.0.2"),
        make_dir(&custom, "my-jdk/v-8.0.432/my-jdk-8.0.432"),
        make_dir(&home, ".version-fox/cache/java/v-17.0.2/java-17.0.2"),
    ];
    make_dir(&shared, "cache/java/leftover/java-1");
    let config = format!(
        "proxy:\n    enable: false\nstorage:\n    sdkPath: {}\n",
        custom.display()
    );
    fs::write(home.join(".version-fox/config.yaml"), config).unwrap();

    assert_eq!(managed("jdk", &home, &[("VFOX_HOME", &shared)]), expected);
}

#[test]
fn lists_node_versions_of_nvm_fnm_volta_and_mise() {
    let tmp = tempfile::tempdir().unwrap();
    let home = make_dir(tmp.path(), "user");
    let nvm = make_dir(tmp.path(), "nvm");
    let moved = make_dir(tmp.path(), "nodes");
    let roaming = make_dir(tmp.path(), "roaming");
    let local = make_dir(tmp.path(), "local");
    fs::write(
        nvm.join("settings.txt"),
        format!("root: {}\r\npath: ignored\r\n", moved.display()),
    )
    .unwrap();
    let expected = [
        make_dir(&home, ".nvm/versions/node/v18.20.4"),
        make_dir(&moved, "v20.18.0"),
        make_dir(&roaming, "fnm/node-versions/v22.11.0/installation"),
        make_dir(&local, "Volta/tools/image/node/20.9.0"),
        make_dir(&local, "mise/installs/node/23.1.0"),
    ];

    let vars: [(&str, &Path); 3] = [
        ("NVM_HOME", &nvm),
        ("APPDATA", &roaming),
        ("LOCALAPPDATA", &local),
    ];
    let mut found = managed("node", &home, &vars);
    found.sort();
    let mut expected = expected.to_vec();
    expected.sort();
    assert_eq!(found, expected);
}

/// `JAVA_HOME` often names the manager's "active version" link. Saving that link would silently
/// change what the entry means after the next switch.
#[test]
fn active_version_links_resolve_to_the_installed_version() {
    let tmp = tempfile::tempdir().unwrap();
    let home = make_dir(tmp.path(), "user");
    let jdk17 = make_dir(&home, ".sdkman/candidates/java/17.0.2-open");
    let jdk21 = make_dir(&home, ".sdkman/candidates/java/21.0.2-open");
    let current = jdk17.with_file_name("current");
    link_dir(&jdk17, &current);
    let system = make_dir(tmp.path(), "system/jdk-8");
    // Links outside a version manager, such as Homebrew's `opt`, are stable and stay as they are.
    let stable = tmp.path().join("stable");
    link_dir(&system, &stable);

    let homes = distinct_homes(
        "jdk",
        vec![current, stable.clone()],
        managed("jdk", &home, &[]),
    );
    assert_eq!(homes, [jdk17, stable, jdk21]);
}

#[test]
fn lists_uv_python_real_dirs_before_minor_symlinks_and_custom_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let home = make_dir(tmp.path(), "user");
    let custom = make_dir(tmp.path(), "custom-uv");
    let real_312 = make_dir(
        &home,
        ".local/share/uv/python/cpython-3.12.15-macos-aarch64-none",
    );
    let alias_312 = real_312.with_file_name("cpython-3.12-macos-aarch64-none");
    link_dir(&real_312, &alias_312);
    let custom_313 = make_dir(&custom, "cpython-3.13.13-macos-aarch64-none");

    let list = managed("python", &home, &[("UV_PYTHON_INSTALL_DIR", &custom)]);
    let homes = distinct_homes("python", vec![alias_312], list);
    assert_eq!(homes, [real_312, custom_313]);
}

#[cfg(target_os = "macos")]
#[test]
fn homebrew_opt_go_link_stays_stable_over_cellar_bin_in_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let cellar_libexec = make_dir(root, "Cellar/go/1.24.1/libexec");
    fs::create_dir_all(cellar_libexec.join("bin")).unwrap();
    fs::write(cellar_libexec.join("bin/go"), b"").unwrap();
    fs::write(cellar_libexec.join("VERSION"), "go1.24.1\n").unwrap();

    let cellar_bin = make_dir(root, "Cellar/go/1.24.1/bin");
    std::os::unix::fs::symlink("../libexec/bin/go", cellar_bin.join("go")).unwrap();
    let hb_bin = make_dir(root, "bin");
    std::os::unix::fs::symlink("../Cellar/go/1.24.1/bin/go", hb_bin.join("go")).unwrap();
    let opt = make_dir(root, "opt");
    link_dir(&root.join("Cellar/go/1.24.1"), &opt.join("go"));

    // Mirrors `go_candidates`: `/opt/homebrew/opt/go/libexec` precedes `find_in_path(&["go"])`.
    let opt_libexec = opt.join("go/libexec");
    let homes = distinct_homes(
        "go",
        vec![opt_libexec.clone(), hb_bin.join("go")],
        Vec::new(),
    );
    assert_eq!(homes, [opt_libexec]);
}

/// A directory that looks like a conda environment with an interpreter.
fn make_conda_env(root: &Path, rel: &str) -> PathBuf {
    let home = make_dir(root, rel);
    make_dir(root, &format!("{rel}/conda-meta"));
    if cfg!(windows) {
        fs::write(home.join("python.exe"), b"").unwrap();
    } else {
        make_dir(root, &format!("{rel}/bin"));
        fs::write(home.join("bin/python3"), b"").unwrap();
    }
    home
}

#[test]
fn system_conda_roots_include_their_named_environments() {
    let tmp = tempfile::tempdir().unwrap();
    let base = make_conda_env(tmp.path(), "system/miniforge3");
    let named = make_conda_env(&base, "envs/worker");
    let env = ManagerEnv {
        home: None,
        var: &|_| None,
        system_conda_roots: &[base.to_str().unwrap()],
    };
    let found = conda::conda_candidates(&env);
    assert_eq!(found, [base, named]);
}

#[test]
fn finds_conda_envs_recorded_configured_and_next_to_the_base() {
    let tmp = tempfile::tempdir().unwrap();
    let (home, other) = (tmp.path().join("home"), tmp.path().join("other"));
    let base = make_conda_env(&home, "miniforge3");
    make_dir(&home, "miniforge3/condabin");
    let shop = make_conda_env(&home, "miniforge3/envs/shop");
    let recorded = make_conda_env(&other, "project/env");
    let configured = make_conda_env(&other, "conda-envs/ml");
    let inline = make_conda_env(&other, "more-envs/etl");
    let by_exe = make_conda_env(&other, "tools/conda");
    // Not environments: a plain directory next to them and one that was deleted.
    make_dir(&home, "miniforge3/envs/.trash");
    make_dir(&home, ".conda");
    fs::write(
        home.join(".conda/environments.txt"),
        format!(
            "{}\n{}\n",
            recorded.display(),
            other.join("deleted").display()
        ),
    )
    .unwrap();
    fs::write(
        home.join(".condarc"),
        format!(
            "channels:\n  - conda-forge\nenvs_dirs:\n  - {} # shared\nauto_activate_base: false\n",
            other.join("conda-envs").display()
        ),
    )
    .unwrap();
    fs::write(
        base.join(".condarc"),
        format!("envs_dirs: ['{}']\n", other.join("more-envs").display()),
    )
    .unwrap();

    let exe = by_exe.join("condabin").join("conda.bat");
    let found = managed("python", &home, &[("CONDA_EXE", &exe)]);
    let count = |home: &Path| found.iter().filter(|p| p.as_path() == home).count();
    for expected in [&base, &shop, &recorded, &configured, &inline, &by_exe] {
        assert_eq!(count(expected), 1, "{}: {found:?}", expected.display());
    }
    assert_eq!(found.len(), 6, "{found:?}");

    assert_eq!(conda_env_name(&base).as_deref(), Some("base"));
    assert_eq!(conda_env_name(&shop).as_deref(), Some("shop"));
    assert_eq!(conda_env_name(&recorded).as_deref(), Some("env"));
    assert_eq!(conda_env_name(&other), None);
    // `conda` stays available inside its environments.
    let condabin = base.join("condabin");
    assert_eq!(conda::conda_path_dirs(&shop).last(), Some(&condabin));
    assert_eq!(conda::conda_path_dirs(&base).last(), Some(&condabin));
    assert!(!conda::conda_path_dirs(&recorded).contains(&condabin));
    assert_eq!(detect_python_flavor(&shop).as_deref(), Some("Conda: shop"));
}

#[test]
fn conda_variables_include_the_saved_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let named = make_conda_env(tmp.path(), "envs/shop");
    let by_path = make_conda_env(tmp.path(), "project/env");
    fs::write(
        named.join("conda-meta/state"),
        r#"{"version": 1, "env_vars": {"API_MODE": "dev", "OLD": "***unset***"}}"#,
    )
    .unwrap();
    let vars = conda_env_vars(&named);
    assert_eq!(vars["CONDA_PREFIX"], named.to_string_lossy());
    assert_eq!(vars["CONDA_DEFAULT_ENV"], "shop");
    assert_eq!(vars["API_MODE"], "dev");
    assert!(!vars.contains_key("OLD"));
    // Like `conda activate <path>`.
    assert_eq!(
        conda_env_vars(&by_path)["CONDA_DEFAULT_ENV"],
        by_path.to_string_lossy()
    );
}

#[test]
fn runtimes_resolve_from_service_then_project_then_global() {
    let mut service = mk_service(None);
    let mut project = mk_project(None);
    for kind in ["node", "go"] {
        let tools = [
            mk_tc("global", kind, "Global", "", true),
            mk_tc("project", kind, "Project", "", false),
            mk_tc("service", kind, "Service", "", false),
            mk_tc("other", "python", "Other kind", "", false),
        ];
        let id = |service: &Service, project: &Project| {
            resolve_runtime(kind, service, Some(project), &tools)
                .toolchain
                .map(|tc| tc.id)
        };
        service.runtime_id = None;
        project.default_node_id = None;
        project.default_go_id = None;
        assert_eq!(id(&service, &project).as_deref(), Some("global"));
        project.default_node_id = Some("project".into());
        project.default_go_id = Some("project".into());
        assert_eq!(id(&service, &project).as_deref(), Some("project"));
        service.runtime_id = Some("service".into());
        assert_eq!(id(&service, &project).as_deref(), Some("service"));
        // Left over from before the service changed its kind.
        service.runtime_id = Some("other".into());
        assert_eq!(id(&service, &project).as_deref(), Some("project"));
    }
}

#[test]
fn python_prefers_the_service_choice_then_the_project_venv() {
    let tmp = tempfile::tempdir().unwrap();
    let app = make_dir(tmp.path(), "app");
    let mut service = mk_service(None);
    service.kind = "python".into();
    service.root_dir = app.to_string_lossy().into_owned();
    service.working_dir = service.root_dir.clone();
    let mut project = mk_project(None);
    project.default_python_id = Some("project".into());
    let tools: Vec<Toolchain> = ["global", "project", "service"]
        .iter()
        .map(|id| {
            let mut tc = mk_tc(id, "python", id, "", *id == "global");
            tc.home_path = make_conda_env(tmp.path(), &format!("envs/{id}"))
                .to_string_lossy()
                .into_owned();
            tc
        })
        .collect();
    let labels = |service: &Service, project: &Project| -> Vec<(String, bool)> {
        resolve_python_homes(service, Some(project), &tools)
            .into_iter()
            .map(|python| (python.label, python.chosen))
            .collect()
    };
    assert_eq!(labels(&service, &project), [("project".to_string(), true)]);
    let scripts = if cfg!(windows) { "Scripts" } else { "bin" };
    let exe = if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    };
    fs::write(make_dir(&app, &format!(".venv/{scripts}")).join(exe), b"").unwrap();
    assert_eq!(
        labels(&service, &project),
        [
            ("Python (.venv)".to_string(), false),
            ("project".to_string(), true)
        ]
    );
    service.runtime_id = Some("service".into());
    assert_eq!(labels(&service, &project), [("service".to_string(), true)]);
}
