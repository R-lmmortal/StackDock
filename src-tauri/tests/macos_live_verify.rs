#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stackdock_lib::bundle;
use stackdock_lib::db::Database;
use stackdock_lib::fonts;
use stackdock_lib::i18n;
use stackdock_lib::models::{ProjectCreateIn, ServiceCreateIn};
use stackdock_lib::ports;
use stackdock_lib::process::ProcessManager;
use stackdock_lib::rescan;
use stackdock_lib::scanner;
use stackdock_lib::secrets::{KeyringSecretStore, SecretStore, BACKEND_OS_KEYRING};
use stackdock_lib::toolchain;
use stackdock_lib::workflow::{ReadinessProbe, Workflow};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .unwrap()
        .port()
}

fn pid_alive(pid: u32) -> bool {
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[test]
fn macos_live_hardware_full_stack_verification() {
    println!("\n========== [1] macOS Login PATH Hydration & Toolchains ==========");
    let orig_path = std::env::var_os("PATH");
    std::env::set_var("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    toolchain::hydrate_macos_login_path();
    let hydrated = std::env::var("PATH").unwrap_or_default();
    println!("Hydrated PATH entries: {}", hydrated.split(':').count());
    assert!(
        hydrated.contains("/opt/homebrew/bin") || hydrated.contains("/usr/local/bin"),
        "expected Homebrew bin in hydrated PATH: {hydrated}"
    );
    if let Some(p) = orig_path {
        // Merge original shell PATH back so NVM/SDKMAN active shims are also visible.
        let merged = format!("{}:{}", p.to_string_lossy(), hydrated);
        std::env::set_var("PATH", merged);
    }

    let detected = toolchain::detect_local_toolchains();
    println!("Detected {} local toolchains:", detected.len());
    for tc in &detected {
        println!(
            "  - [{}] {} (v{}) -> {}",
            tc.kind, tc.name, tc.version, tc.home_path
        );
    }
    assert!(
        detected.iter().any(|t| t.kind == "jdk"),
        "expected local JDK"
    );
    assert!(
        detected.iter().any(|t| t.kind == "maven"),
        "expected local Maven"
    );
    assert!(
        detected.iter().any(|t| t.kind == "node"),
        "expected local Node.js"
    );
    assert!(
        detected.iter().any(|t| t.kind == "python"),
        "expected local Python"
    );
    assert!(detected.iter().any(|t| t.kind == "go"), "expected local Go");
    assert!(
        detected
            .iter()
            .all(|t| !(t.kind == "jdk" && t.home_path == "/usr")),
        "Apple /usr/bin/java stub must never be detected as a JDK"
    );
    assert!(
        detected
            .iter()
            .all(|t| !t.home_path.contains("/.sdkman/candidates/")
                || !t.home_path.ends_with("/current")),
        "SDKMAN active symlink 'current' must resolve to a concrete version directory"
    );
    for tc in detected
        .iter()
        .filter(|t| t.home_path.contains("/.local/share/uv/python/"))
    {
        assert!(
            !fs::symlink_metadata(&tc.home_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false),
            "uv Python entry {} should resolve to its concrete version dir, not symlink {}",
            tc.name,
            tc.home_path
        );
    }

    println!("\n========== [2] CoreText Fonts & CoreFoundation Locale ==========");
    let sys_fonts = fonts::list_system_fonts();
    let mono_count = sys_fonts.iter().filter(|f| f.monospace).count();
    println!(
        "Detected {} macOS font families ({} monospace)",
        sys_fonts.len(),
        mono_count
    );
    assert!(sys_fonts.len() > 20);
    assert!(mono_count >= 3);

    for k in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        std::env::remove_var(k);
    }
    let locale = i18n::detect_system_locale();
    println!("Detected macOS CoreFoundation preferred locale: {locale:?}");

    println!("\n========== [3] macOS Keychain Secret Store ==========");
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().join("stackdock-data");
    fs::create_dir_all(&data_dir).unwrap();
    let secrets: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::new(data_dir.clone()));
    let secret_key = format!("stackdock_verify_{}", uuid::Uuid::new_v4().simple());
    let secret_val = "macOS-Keychain-Token-OK-98765";
    let backend = secrets.set(&secret_key, secret_val).unwrap();
    println!("Stored secret via backend: {backend}");
    assert_eq!(
        secrets.get(&secret_key).as_deref(),
        Some(secret_val),
        "secret roundtrip failed"
    );
    if backend != BACKEND_OS_KEYRING {
        println!("NOTE: macOS Keychain fell back to {backend}");
    }
    // Exercise the same undo path used on a metadata failure. The services
    // below must still receive the original credential after rollback.
    let (written_to, previous) = secrets
        .replace(&secret_key, "temporary-replacement", Some(backend))
        .unwrap();
    assert_eq!(
        secrets.try_get(&secret_key).unwrap().as_deref(),
        Some("temporary-replacement")
    );
    secrets
        .restore(&secret_key, written_to, previous.as_deref())
        .unwrap();
    assert_eq!(
        secrets.try_get(&secret_key).unwrap().as_deref(),
        Some(secret_val)
    );

    println!("\n========== [4] Live macOS Port Radar ==========");
    let live_ports = ports::scan_listening_ports(&[], &Default::default()).unwrap();
    println!(
        "Detected {} currently listening TCP ports on this Mac",
        live_ports.len()
    );
    for entry in live_ports.iter().take(5) {
        println!(
            "  - {}:{} PID={} {} ({})",
            entry.local_addr, entry.port, entry.pid, entry.process_name, entry.executable_path
        );
    }

    println!("\n========== [5] Full-Stack Scan, Orchestration, JVM/Python/Node/Go E2E ==========");
    let workspace = tmp.path().join("fullstack-demo");
    let py_dir = workspace.join("py-api");
    let web_dir = workspace.join("web-ui");
    let java_dir = workspace.join("java-worker");
    let go_dir = workspace.join("go-api");
    fs::create_dir_all(&py_dir).unwrap();
    fs::create_dir_all(&web_dir).unwrap();
    fs::create_dir_all(&java_dir).unwrap();
    fs::create_dir_all(&go_dir).unwrap();

    let py_port = free_port();
    let web_port = free_port();
    let java_port = free_port();
    let go_port = free_port();

    // 5a. Python FastAPI-like HTTP backend (returns 503 briefly, then 200 on /health)
    fs::write(
        py_dir.join("app.py"),
        format!(
            r#"import http.server, os, signal, sys, time
start = time.time()
cleaned = os.path.join(os.getcwd(), "py-cleaned.txt")
def handle_term(signum, frame):
    with open(cleaned, "w") as f:
        f.write("py-sigterm-ok")
    sys.exit(0)
signal.signal(signal.SIGTERM, handle_term)
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/health":
            if time.time() - start < 0.8:
                self.send_response(503); self.end_headers(); self.wfile.write(b"WARMING")
            else:
                self.send_response(200); self.end_headers(); self.wfile.write(b"OK")
        else:
            self.send_response(200); self.end_headers(); self.wfile.write(os.environ.get("API_TOKEN","").encode())
    def log_message(self, fmt, *args): pass
print(f"INFO:     Python API listening on http://127.0.0.1:{py_port}", flush=True)
http.server.ThreadingHTTPServer(("127.0.0.1", {py_port}), H).serve_forever()
"#
        ),
    )
    .unwrap();
    fs::write(py_dir.join("requirements.txt"), "fastapi\nuvicorn\n").unwrap();

    // 5b. Real compiled Java JAR using this Mac's installed JDK (tests JVM shutdown hook + secret env + log readiness!)
    let jdk = detected.iter().find(|t| t.kind == "jdk").unwrap();
    let javac_bin = Path::new(&jdk.home_path).join("bin/javac");
    let jar_bin = Path::new(&jdk.home_path).join("bin/jar");
    fs::write(
        java_dir.join("DemoServer.java"),
        format!(
            r#"import com.sun.net.httpserver.HttpServer;
import java.io.*;
import java.net.*;
import java.nio.file.*;
public class DemoServer {{
    public static void main(String[] args) throws Exception {{
        Runtime.getRuntime().addShutdownHook(new Thread(() -> {{
            try {{
                Files.writeString(Path.of("java-shutdown-hook.txt"), "jvm-sigterm-ok:" + System.getenv("API_TOKEN"));
            }} catch (Exception ignored) {{}}
        }}));
        HttpServer srv = HttpServer.create(new InetSocketAddress("127.0.0.1", {java_port}), 0);
        srv.createContext("/ping", ex -> {{
            byte[] b = "PONG".getBytes();
            ex.sendResponseHeaders(200, b.length);
            ex.getResponseBody().write(b);
            ex.close();
        }});
        srv.start();
        System.out.println("Tomcat started on port(s): {java_port} (http)");
        System.out.println("JAVA_WORKER_READY token_len=" + String.valueOf(System.getenv("API_TOKEN")).length());
        System.out.flush();
        Thread.sleep(60000);
    }}
}}
"#
        ),
    )
    .unwrap();
    let st = Command::new(&javac_bin)
        .current_dir(&java_dir)
        .arg("DemoServer.java")
        .status()
        .expect("run javac");
    assert!(st.success(), "javac failed");
    let java_target = workspace.join("target");
    fs::create_dir_all(&java_target).unwrap();
    let st = Command::new(&jar_bin)
        .current_dir(&java_dir)
        .args([
            "cfe",
            java_target.join("demo-worker.jar").to_str().unwrap(),
            "DemoServer",
            "DemoServer.class",
        ])
        .status()
        .expect("run jar");
    assert!(st.success(), "jar failed");

    // 5c. Node.js frontend project with package.json
    fs::write(
        web_dir.join("package.json"),
        r#"{"name":"web-ui","private":true,"scripts":{"dev":"node server.mjs"}}"#,
    )
    .unwrap();
    fs::write(
        web_dir.join("server.mjs"),
        format!(
            r#"import http from 'node:http';
import fs from 'node:fs';
process.on('SIGTERM', () => {{
  fs.writeFileSync('node-cleaned.txt', 'node-sigterm-ok');
  process.exit(0);
}});
const srv = http.createServer((_, res) => {{ res.writeHead(200); res.end('web-ok'); }});
srv.listen({web_port}, '127.0.0.1', () => {{
  console.log('  Local:   http://localhost:{web_port}/');
}});
"#
        ),
    )
    .unwrap();

    // 5d. Go HTTP server. `go run` dies on SIGTERM at once while the program it compiled, a separate
    // process, is still shutting down: the delay proves that StackDock waits for that program too.
    fs::write(
        go_dir.join("go.mod"),
        "module example.com/go-api\n\ngo 1.20\n",
    )
    .unwrap();
    fs::write(
        go_dir.join("main.go"),
        format!(
            r#"package main

import (
	"fmt"
	"log"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"
)

func main() {{
	stop := make(chan os.Signal, 1)
	signal.Notify(stop, syscall.SIGTERM)
	go func() {{
		<-stop
		time.Sleep(400 * time.Millisecond)
		os.WriteFile("go-cleaned.txt", []byte("go-sigterm-ok:"+os.Getenv("API_TOKEN")), 0o644)
		os.Exit(0)
	}}()
	os.WriteFile("go-pid.txt", []byte(fmt.Sprint(os.Getpid())), 0o644)
	http.HandleFunc("/health", func(w http.ResponseWriter, _ *http.Request) {{ fmt.Fprint(w, "OK") }})
	log.Println("Go API listening on http://127.0.0.1:{go_port}")
	log.Fatal(http.ListenAndServe("127.0.0.1:{go_port}", nil))
}}
"#
        ),
    )
    .unwrap();
    // Compile once up front: a cold build of net/http must not eat into the readiness timeout.
    let go_sdk = detected.iter().find(|t| t.kind == "go").unwrap();
    let st = Command::new(Path::new(&go_sdk.home_path).join("bin/go"))
        .current_dir(&go_dir)
        .args(["build", "-o", "/dev/null", "."])
        .status()
        .expect("run go build");
    assert!(st.success(), "go build failed");

    // Test Scanner!
    let scan = scanner::scan_directory(&workspace).unwrap();
    println!("Scanner discovered {} candidate(s):", scan.candidates.len());
    for c in &scan.candidates {
        println!("  - [{}] {} cmd=`{}`", c.kind, c.name, c.command);
    }
    assert!(
        scan.candidates.iter().any(|c| c.kind == "node"),
        "scanner should detect Node frontend"
    );
    assert!(
        scan.candidates.iter().any(|c| c.kind == "java_jar"),
        "scanner should detect executable JAR"
    );
    let go_candidate = scan
        .candidates
        .iter()
        .find(|c| c.kind == "go")
        .expect("scanner should detect Go service");
    assert_eq!(go_candidate.command, "go run .");
    assert_eq!(go_candidate.expected_port, Some(go_port));

    // Import into SQLite WAL DB
    let db = Arc::new(Database::open(&data_dir.join("data.db")).unwrap());
    let mut saved_jdk_id = None;
    for tc in detected {
        let saved = db.upsert_toolchain(tc).unwrap();
        if saved.kind == "jdk" && saved_jdk_id.is_none() {
            saved_jdk_id = Some(saved.id);
        }
    }

    let proj = db
        .create_project(ProjectCreateIn {
            name: "macOS-E2E".into(),
            root_dir: workspace.to_string_lossy().into_owned(),
            default_jdk_id: saved_jdk_id,
            default_maven_id: None,
            default_gradle_id: None,
            default_node_id: None,
            default_python_id: None,
            default_go_id: None,
            wait_for_port_ready: true,
            notes: "macOS live verification".into(),
            sort_order: 0,
        })
        .unwrap();

    let env_with_secret = format!(r#"{{"API_TOKEN":"{{{{secret:{secret_key}}}}}"}}"#);
    let svc_py = db
        .create_service(ServiceCreateIn {
            project_id: proj.id.clone(),
            name: "py-api".into(),
            kind: "python".into(),
            root_dir: workspace.to_string_lossy().into_owned(),
            working_dir: py_dir.to_string_lossy().into_owned(),
            module_name: String::new(),
            command: "python3 app.py".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: env_with_secret.clone(),
            expected_port: Some(py_port),
            auto_start_order: 1,
            auto_build_before_start: false,
            sort_order: 0,
        })
        .unwrap();
    let svc_java = db
        .create_service(ServiceCreateIn {
            project_id: proj.id.clone(),
            name: "java-worker".into(),
            kind: "java_jar".into(),
            root_dir: workspace.to_string_lossy().into_owned(),
            working_dir: java_target.to_string_lossy().into_owned(),
            module_name: String::new(),
            command: "java -jar demo-worker.jar".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: "-Xmx128m".into(),
            spring_profile: String::new(),
            env_json: env_with_secret.clone(),
            expected_port: Some(java_port),
            auto_start_order: 1,
            auto_build_before_start: false,
            sort_order: 1,
        })
        .unwrap();
    let svc_go = db
        .create_service(ServiceCreateIn {
            project_id: proj.id.clone(),
            name: go_candidate.name.clone(),
            kind: "go".into(),
            root_dir: workspace.to_string_lossy().into_owned(),
            working_dir: go_dir.to_string_lossy().into_owned(),
            module_name: go_candidate.module_name.clone(),
            command: go_candidate.command.clone(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: env_with_secret,
            expected_port: go_candidate.expected_port,
            auto_start_order: 1,
            auto_build_before_start: false,
            sort_order: 3,
        })
        .unwrap();
    let svc_web = db
        .create_service(ServiceCreateIn {
            project_id: proj.id.clone(),
            name: "web-ui".into(),
            kind: "node".into(),
            root_dir: workspace.to_string_lossy().into_owned(),
            working_dir: web_dir.to_string_lossy().into_owned(),
            module_name: String::new(),
            command: "npm run dev".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(web_port),
            auto_start_order: 2,
            auto_build_before_start: false,
            sort_order: 2,
        })
        .unwrap();

    // Configure workflow: web-ui depends on py-api, java-worker & go-api, with HTTP + log readiness probes!
    let mut flow = Workflow::default();
    flow.requires.insert(
        svc_web.id.clone(),
        vec![svc_py.id.clone(), svc_java.id.clone(), svc_go.id.clone()],
    );
    flow.probes.insert(
        svc_py.id.clone(),
        ReadinessProbe {
            http_path: "/health".into(),
            log_pattern: String::new(),
        },
    );
    flow.probes.insert(
        svc_java.id.clone(),
        ReadinessProbe {
            http_path: "/ping".into(),
            log_pattern: r"JAVA_WORKER_READY".into(),
        },
    );
    flow.probes.insert(
        svc_go.id.clone(),
        ReadinessProbe {
            http_path: "/health".into(),
            log_pattern: String::new(),
        },
    );
    flow.environments = BTreeMap::from([(
        "local".into(),
        BTreeMap::from([("APP_ENV".into(), "macos".into())]),
    )]);
    flow.active = "local".into();
    flow.save(&db, &proj.id).unwrap();

    let pm = ProcessManager::new(1000, data_dir.clone());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let snaps = pm
            .start_project(&db, &secrets, &proj.id, Some(true))
            .await
            .expect("ordered full-stack project start should succeed");
        assert_eq!(snaps.len(), 4);

        // Wait for the final-tier web-ui (`npm run dev` -> `node server.mjs`) to open its port.
        let web_deadline = Instant::now() + Duration::from_secs(15);
        let mut web_ready = false;
        while Instant::now() < web_deadline {
            if tokio::net::TcpStream::connect(("127.0.0.1", web_port))
                .await
                .is_ok()
            {
                web_ready = true;
                break;
            }
            let snap = pm.get_snapshot(&svc_web.id);
            if matches!(snap.status.as_str(), "stopped" | "crashed") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if !web_ready {
            let logs: Vec<String> = pm
                .get_logs(&svc_web.id, Some(50))
                .into_iter()
                .map(|l| format!("[{}] {}", l.stream, l.text))
                .collect();
            panic!(
                "web-ui did not listen on 127.0.0.1:{web_port} in time (status={}); logs:\n{}",
                pm.get_snapshot(&svc_web.id).status,
                logs.join("\n")
            );
        }
        let metrics = pm.sample_all_memory(Some(&db));
        assert_eq!(metrics.len(), 4);
        let all_svcs = db.list_services(Some(&proj.id)).unwrap();
        let managed_pids = pm.all_managed_pids();
        println!(
            "Live managed PIDs across 4 services: {}",
            managed_pids.len()
        );
        let tracked_pids: Vec<u32> = managed_pids.keys().copied().collect();
        let go_pid: u32 = fs::read_to_string(go_dir.join("go-pid.txt"))
            .expect("Go server must have started")
            .parse()
            .unwrap();
        assert!(
            tracked_pids.contains(&go_pid),
            "the program compiled by `go run` (PID {go_pid}) must be managed, not only `go` itself"
        );

        for svc in &all_svcs {
            let mon = pm.get_service_monitor(&svc.id, Some(svc), &all_svcs);
            println!(
                "  Service {:11}: status={} rss={:?}MiB procs={} ports={} latency={:?}ms",
                svc.name,
                mon.snapshot.status,
                mon.snapshot.memory_mb,
                mon.processes.len(),
                mon.ports.len(),
                mon.tcp_latency_ms
            );
            assert!(
                mon.snapshot.memory_mb.unwrap_or(0.0) > 0.0,
                "{} rss > 0",
                svc.name
            );
            assert!(
                !mon.processes.is_empty(),
                "{} has process details",
                svc.name
            );
            assert!(
                !mon.ports.is_empty(),
                "{} listening port detected via libproc",
                svc.name
            );
            assert!(
                mon.tcp_latency_ms.is_some(),
                "{} tcp latency measured",
                svc.name
            );
        }

        // Verify incremental rescan & portable bundle export/preview/import!
        let rescan_res = rescan::rescan_project(&db, &pm, &proj.id, None).unwrap();
        println!(
            "Rescan summary: added={} changed={} unchanged={} missing={}",
            rescan_res.added.len(),
            rescan_res.changed.len(),
            rescan_res.unchanged.len(),
            rescan_res.missing.len()
        );

        let bundle_path = tmp.path().join("macos-e2e.stackdock.json");
        let exp = bundle::export_project_bundle(&db, &proj.id, &bundle_path, true).unwrap();
        println!(
            "Bundle exported: {} services, redacted={:?}",
            exp.service_count, exp.redacted_keys
        );
        assert_eq!(exp.service_count, 4);
        let preview = bundle::preview_project_bundle(&db, secrets.as_ref(), &bundle_path).unwrap();
        assert_eq!(preview.services.len(), 4);
        assert!(
            preview.missing_secrets.is_empty(),
            "Keychain secret should satisfy bundle preview"
        );

        // Graceful reverse-order stop!
        pm.stop_project(&db, &proj.id).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;

        // Verify ALL 4 real runtimes ran their SIGTERM cleanup hooks (including Keychain-injected secret!)
        assert!(
            py_dir.join("py-cleaned.txt").is_file(),
            "Python SIGTERM handler must run"
        );
        assert!(
            web_dir.join("node-cleaned.txt").is_file(),
            "Node SIGTERM handler must run"
        );
        let java_hook = fs::read_to_string(java_target.join("java-shutdown-hook.txt"))
            .expect("JVM ShutdownHook must run on macOS SIGTERM");
        assert_eq!(
            java_hook,
            format!("jvm-sigterm-ok:{secret_val}"),
            "JVM must receive Keychain-injected secret and execute shutdown hook"
        );
        let go_hook = fs::read_to_string(go_dir.join("go-cleaned.txt"))
            .expect("Go SIGTERM handler must finish before the process tree is killed");
        assert_eq!(
            go_hook,
            format!("go-sigterm-ok:{secret_val}"),
            "Go must receive Keychain-injected secret and finish its cleanup"
        );
        println!("Verified graceful SIGTERM hooks for Python, Node.js, Go, and real JVM!");

        // Verify ZERO orphan processes survive!
        for pid in tracked_pids {
            assert!(!pid_alive(pid), "Orphan PID {pid} survived stop_project!");
        }
        for port in [py_port, java_port, go_port, web_port] {
            assert!(
                std::net::TcpStream::connect(("127.0.0.1", port)).is_err(),
                "port {port} still accepts connections after stop_project!"
            );
        }
        println!("Verified ZERO orphan PIDs and released ports after stop_project!");
    });

    // Clean up temporary Keychain entry!
    secrets.delete(&secret_key).unwrap();
    assert_eq!(secrets.get(&secret_key), None);
    println!("Cleaned up temporary macOS Keychain secret cleanly.");
}
