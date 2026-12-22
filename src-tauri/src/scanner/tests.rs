use super::*;

#[test]
fn scans_maven_multi_module_gradle_and_node_pnpm() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // 1. Maven multi-module backend under `backend/` (2-level nesting + library module with web starter)
    let backend = root.join("backend");
    fs::create_dir_all(backend.join("gateway/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(backend.join("gateway/src/main/resources")).unwrap();
    fs::create_dir_all(backend.join("services/user-service/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(backend.join("services/user-service/src/main/resources")).unwrap();
    fs::create_dir_all(backend.join("common-web/src/main/java/com/demo")).unwrap();
    fs::write(backend.join("mvnw.cmd"), "@echo off\n").unwrap();
    fs::write(
        backend.join("pom.xml"),
        r#"<project>
                <artifactId>mall-parent</artifactId>
                <packaging>pom</packaging>
                <modules>
                    <module>gateway</module>
                    <module>services</module>
                    <module>common-web</module>
                    <!-- <module>ignored-commented</module> -->
                </modules>
            </project>"#,
    )
    .unwrap();
    fs::write(
            backend.join("gateway/pom.xml"),
            r#"<project>
                <parent><artifactId>mall-parent</artifactId></parent>
                <artifactId>mall-gateway</artifactId>
                <build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build>
            </project>"#,
        )
        .unwrap();
    fs::write(
            backend.join("gateway/src/main/java/com/demo/GatewayApplication.java"),
            "@SpringBootApplication\npublic class GatewayApplication { public static void main(String[] args) {} }",
        )
        .unwrap();
    fs::write(
        backend.join("gateway/src/main/resources/application.yml"),
        "spring:\n  redis:\n    port: 6379\nserver:\n  port: 8080\n",
    )
    .unwrap();
    fs::write(
        backend.join("services/pom.xml"),
        r#"<project>
                <artifactId>mall-services</artifactId>
                <packaging>pom</packaging>
                <modules><module>user-service</module></modules>
            </project>"#,
    )
    .unwrap();
    fs::write(
            backend.join("services/user-service/pom.xml"),
            r#"<project>
                <parent><artifactId>mall-services</artifactId></parent>
                <artifactId>user-service</artifactId>
                <dependencies><dependency><artifactId>spring-boot-starter-web</artifactId></dependency></dependencies>
            </project>"#,
        )
        .unwrap();
    fs::write(
        backend.join("services/user-service/src/main/java/com/demo/UserApp.java"),
        "@SpringBootApplication\npublic class UserApp {}",
    )
    .unwrap();
    fs::write(
        backend.join("services/user-service/src/main/resources/application.properties"),
        "server.port=8082\n",
    )
    .unwrap();
    // Library module that declares spring-boot-starter-web ONLY for annotations (no @SpringBootApplication)
    fs::write(
            backend.join("common-web/pom.xml"),
            r#"<project><artifactId>common-web</artifactId><dependencies><dependency><artifactId>spring-boot-starter-web</artifactId></dependency></dependencies></project>"#,
        )
        .unwrap();
    fs::write(
        backend.join("common-web/src/main/java/com/demo/BaseController.java"),
        "public class BaseController {}",
    )
    .unwrap();

    // 2. COLA / DDD Gradle multi-project (app / controller / infrastructure libraries + runnable start module)
    let gradle = root.join("cola-demo");
    fs::create_dir_all(gradle.join("demo-app/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(gradle.join("demo-controller/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(gradle.join("demo-infrastructure/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(gradle.join("start/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(gradle.join("start/src/main/resources")).unwrap();
    fs::write(gradle.join("gradlew.bat"), "@echo off\n").unwrap();
    fs::write(
            gradle.join("settings.gradle"),
            "rootProject.name = 'cola-demo'\ninclude 'demo-app', 'demo-controller', 'demo-infrastructure', 'start'\n",
        )
        .unwrap();
    // DDD library modules depend on spring-boot-starter, NOT boot plugin & NO @SpringBootApplication
    fs::write(
        gradle.join("demo-app/build.gradle"),
        "dependencies { implementation 'org.springframework.boot:spring-boot-starter' }\n",
    )
    .unwrap();
    fs::write(
        gradle.join("demo-controller/build.gradle"),
        "dependencies { implementation 'org.springframework.boot:spring-boot-starter-web' }\n",
    )
    .unwrap();
    fs::write(
        gradle.join("demo-infrastructure/build.gradle"),
        "plugins { id 'org.springframework.boot' }\nbootJar { enabled = false }\n",
    )
    .unwrap();
    // Real runnable `start` module
    fs::write(
        gradle.join("start/build.gradle"),
        "plugins { id 'org.springframework.boot' version '3.3.0' }\n",
    )
    .unwrap();
    fs::write(
            gradle.join("start/src/main/java/com/demo/Application.java"),
            "@SpringBootApplication\npublic class Application { public static void main(String[] args) {} }\n",
        )
        .unwrap();
    fs::write(
        gradle.join("start/src/main/resources/application.yml"),
        "server:\n  port: 8787\n",
    )
    .unwrap();

    // 3. Node.js frontend with pnpm-lock.yaml under `frontend/`
    let fe = root.join("frontend");
    fs::create_dir_all(&fe).unwrap();
    fs::write(fe.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    fs::write(
        fe.join("package.json"),
        r#"{"name":"admin-web","scripts":{"dev":"vite --port 5175","build":"vite build"}}"#,
    )
    .unwrap();

    let res = scan_directory(root).unwrap();

    // Maven checks: gateway & user-service recommended, common-web library NOT recommended
    let gw = res
        .candidates
        .iter()
        .find(|c| c.name == "mall-gateway")
        .unwrap();
    assert_eq!(gw.expected_port, Some(8080)); // Did NOT falsely grab redis port 6379
    assert!(gw.recommended);

    let user = res
        .candidates
        .iter()
        .find(|c| c.name == "user-service")
        .unwrap();
    assert_eq!(user.module_name, "services/user-service");
    assert!(user.recommended);

    let common_web = res
        .candidates
        .iter()
        .find(|c| c.name == "common-web")
        .unwrap();
    assert!(
        !common_web.recommended,
        "library module with starter-web must NOT be recommended"
    );

    // COLA / DDD Gradle checks: ONLY `:start` is recommended, AND its generic name `start`
    // resolves to the real project/service name (`cola-demo`) instead of bare `start`.
    let start = res
        .candidates
        .iter()
        .find(|c| c.module_name == ":start")
        .unwrap();
    assert_eq!(start.name, "cola-demo");
    assert!(start.recommended);
    assert_eq!(start.expected_port, Some(8787));
    assert!(start.command.contains(":start:bootRun"));
    assert!(start.description.contains("Application"));

    // Verify `spring.application.name` takes highest precedence when declared
    fs::write(
        gradle.join("start/src/main/resources/application.yml"),
        "spring:\n  application:\n    name: ${APP_NAME:demo-core-backend}\nserver:\n  port: 8787\n",
    )
    .unwrap();
    let res2 = scan_directory(&gradle).unwrap();
    let start2 = res2
        .candidates
        .iter()
        .find(|c| c.module_name == ":start")
        .unwrap();
    assert_eq!(start2.name, "demo-core-backend");

    for lib_name in ["demo-app", "demo-controller", "demo-infrastructure"] {
        let lib = res.candidates.iter().find(|c| c.name == lib_name).unwrap();
        assert!(
            !lib.recommended,
            "DDD library module `{lib_name}` must NOT be marked recommended"
        );
        assert!(
            !lib.command.contains("bootRun"),
            "library module `{lib_name}` should not default to bootRun"
        );
    }

    // Node pnpm frontend
    let web = res
        .candidates
        .iter()
        .find(|c| c.name == "admin-web")
        .unwrap();
    assert_eq!(web.command, "pnpm run dev");
    assert_eq!(web.expected_port, Some(5175));
    assert!(web.recommended);
}

#[test]
fn scans_python_fastapi_uv_django_and_skips_libraries_and_venv() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // 1. FastAPI + uv service under `services/ai-agent`
    let fastapi = root.join("services/ai-agent");
    fs::create_dir_all(fastapi.join("app")).unwrap();
    fs::create_dir_all(fastapi.join(".venv/Scripts")).unwrap();
    fs::write(fastapi.join("uv.lock"), "version = 1\n").unwrap();
    fs::write(
        fastapi.join("pyproject.toml"),
        r#"[project]
name = "ai-agent-api"
dependencies = ["fastapi>=0.115", "uvicorn[standard]"]
"#,
    )
    .unwrap();
    fs::write(
        fastapi.join("app/main.py"),
        "from fastapi import FastAPI\napp = FastAPI()\n",
    )
    .unwrap();
    fs::write(fastapi.join(".env"), "PORT=8099\n").unwrap();

    // 2. Django service under `cms`
    let django = root.join("cms");
    fs::create_dir_all(&django).unwrap();
    fs::write(django.join("manage.py"), "#!/usr/bin/env python\n").unwrap();
    fs::write(django.join("requirements.txt"), "Django==5.1\n").unwrap();

    // 3. Pure Python utility library without runnable entry -> must be ignored
    let lib = root.join("shared-py-utils");
    fs::create_dir_all(lib.join("pkg")).unwrap();
    fs::write(lib.join("pyproject.toml"), "[project]\nname = \"py-lib\"\n").unwrap();

    let res = scan_directory(root).unwrap();
    let api = res
        .candidates
        .iter()
        .find(|c| c.name == "ai-agent-api")
        .expect("FastAPI service must be discovered");
    assert_eq!(api.kind, "python");
    assert_eq!(
        api.command,
        "uv run uvicorn app.main:app --reload --host 0.0.0.0 --port 8099"
    );
    assert_eq!(api.pre_command, "uv sync");
    assert_eq!(api.expected_port, Some(8099));
    assert!(api.recommended);

    let cms = res
        .candidates
        .iter()
        .find(|c| c.name == "cms")
        .expect("Django service must be discovered");
    assert_eq!(cms.kind, "python");
    if cfg!(windows) {
        assert_eq!(cms.command, "python manage.py runserver 0.0.0.0:8000");
        assert_eq!(cms.pre_command, "pip install -r requirements.txt");
    } else {
        assert_eq!(cms.command, "python3 manage.py runserver 0.0.0.0:8000");
        assert_eq!(
            cms.pre_command,
            "python3 -m pip install -r requirements.txt"
        );
    }
    assert_eq!(cms.expected_port, Some(8000));

    assert!(
        res.candidates.iter().all(|c| c.name != "py-lib"),
        "non-runnable Python library must not pollute candidates"
    );
}

#[test]
fn scans_spaced_paths_uppercase_jar_yaml_placeholders_and_python_frameworks() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("项目 空间");
    fs::create_dir_all(&root).unwrap();

    // 1. Maven multi-module with space in module path + uppercase .JAR in target
    let mvn = root.join("java backend");
    fs::create_dir_all(mvn.join("order api/src/main/java/com/demo")).unwrap();
    fs::create_dir_all(mvn.join("order api/src/main/resources")).unwrap();
    fs::create_dir_all(mvn.join("order api/target")).unwrap();
    fs::write(
            mvn.join("pom.xml"),
            "<project><artifactId>root</artifactId><packaging>pom</packaging><modules><module>order api</module></modules></project>",
        )
        .unwrap();
    fs::write(
            mvn.join("order api/pom.xml"),
            "<project><artifactId>order-api</artifactId><build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build></project>",
        )
        .unwrap();
    fs::write(
        mvn.join("order api/src/main/java/com/demo/OrderApp.java"),
        "@SpringBootApplication\npublic class OrderApp {}",
    )
    .unwrap();
    fs::write(
            mvn.join("order api/src/main/resources/application.yml"),
            "server:\n  port: ${PORT:8091} # inline comment\n---\nspring:\n  application:\n    name: order-core\n",
        )
        .unwrap();
    fs::write(mvn.join("order api/target/My Service.JAR"), b"jar").unwrap();

    // 2. Python Flask & Streamlit services
    let flask = root.join("flask-web");
    fs::create_dir_all(&flask).unwrap();
    fs::write(flask.join("requirements.txt"), "Flask==3.0\n").unwrap();
    fs::write(flask.join("app.py"), "from flask import Flask\n").unwrap();

    let st = root.join("dash-ui");
    fs::create_dir_all(&st).unwrap();
    fs::write(st.join("requirements.txt"), "streamlit==1.40\n").unwrap();
    fs::write(st.join("Home.py"), "import streamlit as st\n").unwrap();

    let res = scan_directory(&root).unwrap();

    let order = res
        .candidates
        .iter()
        .find(|c| c.kind == "java_maven" && c.module_name == "order api")
        .expect("spaced Maven module must be scanned");
    assert_eq!(order.name, "order-core");
    assert_eq!(order.expected_port, Some(8091));
    assert!(order.command.contains("-pl \"order api\""));
    assert!(order.pre_command.contains("-pl \"order api\""));

    let jar = res
        .candidates
        .iter()
        .find(|c| c.kind == "java_jar")
        .expect("uppercase .JAR must be scanned");
    assert_eq!(jar.name, "My Service (JAR)");
    assert_eq!(jar.command, "java -jar \"My Service.JAR\"");

    let flask_svc = res
        .candidates
        .iter()
        .find(|c| c.name == "flask-web")
        .expect("Flask app must be scanned");
    assert_eq!(flask_svc.expected_port, Some(5000));
    assert!(flask_svc.command.contains("flask --app app run"));

    let st_svc = res
        .candidates
        .iter()
        .find(|c| c.name == "dash-ui")
        .expect("Streamlit app must be scanned");
    assert_eq!(st_svc.expected_port, Some(8501));
    assert!(st_svc
        .command
        .contains("streamlit run Home.py --server.port 8501"));
}

#[cfg(unix)]
#[test]
fn scanner_terminates_and_deduplicates_on_symlink_cycles_and_self_modules() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // 1. Java Maven project with self-referential `<module>.</module>`, duplicate module,
    //    and a symlink cycle inside `src/main/java`.
    let mvn = root.join("backend");
    fs::create_dir_all(mvn.join("api/src/main/java/com/demo")).unwrap();
    fs::write(
            mvn.join("pom.xml"),
            "<project><artifactId>root</artifactId><packaging>pom</packaging><modules><module>.</module><module>api</module><module>api-link</module></modules></project>",
        )
        .unwrap();
    fs::write(
            mvn.join("api/pom.xml"),
            "<project><artifactId>demo-api</artifactId><build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build></project>",
        )
        .unwrap();
    fs::write(
        mvn.join("api/src/main/java/com/demo/DemoApp.java"),
        "@SpringBootApplication\npublic class DemoApp {}",
    )
    .unwrap();
    // Symlink loop inside Java source tree + symlinked duplicate module + broken symlink
    symlink(
        mvn.join("api/src/main/java"),
        mvn.join("api/src/main/java/com/demo/loop"),
    )
    .unwrap();
    symlink(mvn.join("api"), mvn.join("api-link")).unwrap();
    symlink(
        mvn.join("nonexistent-target"),
        mvn.join("api/src/main/java/broken"),
    )
    .unwrap();

    // 2. Container subdir `apps` containing a symlink back to `root` + a real web package.
    let web = root.join("apps/web");
    fs::create_dir_all(&web).unwrap();
    fs::write(
        web.join("package.json"),
        r#"{"name":"web-app","scripts":{"dev":"vite --port 5173"}}"#,
    )
    .unwrap();
    symlink(root, root.join("apps/self-root")).unwrap();
    symlink(root, root.join("root-loop")).unwrap();

    let res = scan_directory(root).expect("scan_directory must not hang on symlink cycles");
    let maven_matches: Vec<_> = res
        .candidates
        .iter()
        .filter(|c| c.kind == "java_maven")
        .collect();
    assert_eq!(
        maven_matches.len(),
        1,
        "duplicate/self/symlinked Maven modules must be deduplicated: {maven_matches:?}"
    );
    let node_matches: Vec<_> = res.candidates.iter().filter(|c| c.kind == "node").collect();
    assert_eq!(
        node_matches.len(),
        1,
        "symlink cycle under apps/ must not duplicate Node apps: {node_matches:?}"
    );
}

fn write_file(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn scans_go_modules_commands_workspaces_and_skips_libraries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let main = "package main\n\nfunc main() {}\n";

    // 1. Module with a server, a one-off command and noise that must not be offered.
    let shop = root.join("shop");
    write_file(
        &shop.join("go.mod"),
        "module github.com/acme/shop/v2 // main\n\ngo 1.24\n\nrequire (\n\tgithub.com/gin-gonic/gin v1.10.0\n\tgoogle.golang.org/grpc v1.60.0 // indirect\n)\n",
    );
    write_file(
        &shop.join("cmd/server/main.go"),
        "// Command server.\npackage main\n\nimport \"github.com/gin-gonic/gin\"\n\nfunc main() {\n\tredis := \"localhost:6379\"\n\t// r.Run(\":1111\")\n\tgin.Default().Run(\":8088\")\n}\n",
    );
    write_file(&shop.join("cmd/migrate/main.go"), main);
    write_file(&shop.join("examples/demo/main.go"), main);
    write_file(&shop.join("internal/user/user.go"), "package user\n");
    write_file(&shop.join("cmd/server/main_test.go"), "package main\n");
    write_file(
        &shop.join("mage.go"),
        "//go:build ignore\n\npackage main\n\nfunc main() {}\n",
    );

    // 2. go.work project whose modules sit below directories the generic walk does not visit.
    let mesh = root.join("mesh");
    write_file(
        &mesh.join("go.work"),
        "go 1.24\n\nuse (\n\t./platform/orders // orders\n\t./platform/shared\n)\n",
    );
    let orders = mesh.join("platform/orders");
    write_file(&orders.join("go.mod"), "module acme.dev/orders\n");
    write_file(&orders.join("main.go"), main);
    write_file(
        &orders.join("configs/config.yaml"),
        "server:\n  http:\n    addr: 0.0.0.0:8000\n",
    );
    write_file(
        &mesh.join("platform/shared/go.mod"),
        "module acme.dev/shared\n",
    );
    write_file(&mesh.join("platform/shared/log.go"), "package shared\n");

    // 3. go-zero layout: config is read from `etc/` next to the main package.
    let zero = root.join("services/account");
    write_file(
        &zero.join("go.mod"),
        "module account\n\nrequire github.com/zeromicro/go-zero v1.7.0\n",
    );
    write_file(&zero.join("user/user.go"), main);
    write_file(
        &zero.join("user/etc/user-api.yaml"),
        "Name: user-api\nHost: 0.0.0.0\nPort: 8888\n",
    );

    let res = scan_directory(root).unwrap();
    let mut names: Vec<_> = res.candidates.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["migrate", "orders", "shop-server", "user"]);
    let get = |name: &str| res.candidates.iter().find(|c| c.name == name).unwrap();

    let server = get("shop-server");
    assert_eq!(server.kind, "go");
    assert_eq!(server.command, "go run ./cmd/server");
    assert_eq!(server.module_name, "shop/cmd/server");
    assert_eq!(server.expected_port, Some(8088));
    assert!(server.working_dir.ends_with("shop"));
    assert!(server.description.contains("Gin"));
    assert!(server.recommended);

    assert!(!get("migrate").recommended);
    assert_eq!(get("migrate").expected_port, None);

    assert_eq!(get("orders").command, "go run .");
    assert_eq!(get("orders").expected_port, Some(8000));

    let user = get("user");
    assert_eq!(user.command, "go run .");
    assert!(user.working_dir.ends_with("user"));
    assert_eq!(user.expected_port, Some(8888));
    assert!(user.description.contains("go-zero"));
}
