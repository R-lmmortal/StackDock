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
