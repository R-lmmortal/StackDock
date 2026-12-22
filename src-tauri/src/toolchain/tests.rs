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

fn managed(kind: &str, home: &Path, vars: &[(&str, &Path)]) -> Vec<PathBuf> {
    let var = |name: &str| {
        let found = vars.iter().find(|(key, _)| *key == name);
        found.map(|(_, path)| path.to_path_buf())
    };
    let env = ManagerEnv {
        home: Some(home),
        var: &var,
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
