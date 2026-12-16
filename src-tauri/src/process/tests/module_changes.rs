use super::*;

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn manifest(root: &Path, path: &str, content: &str) {
    write(root, path, content);
    fs::File::options()
        .write(true)
        .open(root.join(path))
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH)
        .unwrap();
}

fn check(root: &Path, kind: &str, modules: &[&str]) -> Vec<Option<&'static str>> {
    let db = Database::open_in_memory().unwrap();
    let mut svc = test_service(&db, root, kind, "echo", "");
    let mut cache = changes::ChangeCache::default();
    modules
        .iter()
        .map(|module| {
            svc.module_name = module.to_string();
            let cached = cache.check(&svc, SystemTime::UNIX_EPOCH);
            assert_eq!(
                cached,
                detect_service_staleness(&svc, SystemTime::UNIX_EPOCH)
            );
            cached.map(|(kind, _)| kind)
        })
        .collect()
}

#[test]
fn maven_scopes_transitive_changes_and_root_pom() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for (dir, id, dep) in [
        ("services/api", "api", "lib"),
        ("lib", "lib", "core"),
        ("shared", "core", ""),
        ("web", "web", ""),
    ] {
        manifest(root, &format!("{dir}/pom.xml"), &format!(
            "<project><artifactId>{id}</artifactId><dependencies><dependency><artifactId>{dep}</artifactId></dependency></dependencies></project>"));
    }
    let ids = ["services/api", "web", "lib", "shared"];
    write(root, "shared/src/main/java/X.java", "");
    let source = Some("source");
    assert_eq!(
        vec![source, None, source, source],
        check(root, "java_maven", &ids)
    );
    write(root, "web/target/web.jar", "");
    assert_eq!(
        vec![source, Some("jar"), source, source],
        check(root, "java_maven", &ids)
    );
    write(root, "services/pom.xml", "<project/>");
    assert_eq!(Some("deps"), check(root, "java_maven", &ids)[0]);
    write(root, "pom.xml", "<project/>");
    assert_eq!(vec![Some("deps"); 4], check(root, "java_maven", &ids));
}

#[test]
fn gradle_scopes_custom_dirs_and_transitive_dependencies() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    manifest(
        root,
        "settings.gradle.kts",
        r#"include(":apps:api", ":lib", ":base", ":web")
        project(":base").projectDir = file("shared/core")"#,
    );
    manifest(
        root,
        "apps/api/build.gradle.kts",
        r#"implementation(project(":lib"))"#,
    );
    manifest(root, "lib/build.gradle", "api project(':base')");
    manifest(root, "shared/core/build.gradle", "api project(':lib')");
    manifest(
        root,
        "web/build.gradle",
        "// implementation project(':lib')",
    );
    write(
        root,
        "shared/core/src/main/resources/application.yml",
        "test",
    );
    let ids = [":apps:api", ":web", ":lib", ":base"];
    let source = Some("source");
    assert_eq!(
        vec![source, None, source, source],
        check(root, "java_gradle", &ids)
    );
    write(root, "web/build.gradle", "dependencies {}");
    assert_eq!(
        vec![source, Some("deps"), source, source],
        check(root, "java_gradle", &ids)
    );
    write(root, "build.gradle.kts", "allprojects {}");
    assert_eq!(vec![Some("deps"); 4], check(root, "java_gradle", &ids));
}
