use super::*;
#[cfg(windows)]
fn is_windows_pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

/// Real integration test: spawns a nested grandchild process inside a service managed by
/// Win32 Job Object, records the grandchild PID, stops the service, and verifies the
/// grandchild PID is completely terminated with zero orphan process left behind.
#[cfg(windows)]
#[tokio::test]
async fn win32_job_object_kills_nested_grandchild_process_on_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let pid_file = tmp.path().join("grandchild.pid");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());

    let project = db
        .create_project(ProjectCreateIn {
            name: "JobTest".into(),
            root_dir: tmp.path().to_string_lossy().into_owned(),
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

    // Spawn powershell -> nested long-running powershell grandchild, write grandchild PID to file
    let script = format!(
        "powershell -NoProfile -Command \"$p = Start-Process -FilePath powershell -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 60' -WindowStyle Hidden -PassThru; Set-Content -Path '{}' -Value $p.Id; Write-Output ('GRANDCHILD_PID=' + $p.Id); Start-Sleep -Seconds 60\"",
        pid_file.to_string_lossy()
    );

    let svc = db
        .create_service(ServiceCreateIn {
            project_id: project.id.clone(),
            name: "nested-tree".into(),
            kind: "custom".into(),
            root_dir: tmp.path().to_string_lossy().into_owned(),
            working_dir: tmp.path().to_string_lossy().into_owned(),
            module_name: String::new(),
            command: script,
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

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();

    // Wait up to 8 seconds for grandchild PID file to appear
    let mut grandchild_pid: Option<u32> = None;
    for _ in 0..80 {
        if let Ok(content) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = content.trim().parse::<u32>() {
                grandchild_pid = Some(pid);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let gc_pid = grandchild_pid.expect("grandchild process should have written its PID");
    assert!(
        is_windows_pid_alive(gc_pid),
        "grandchild PID {gc_pid} should be alive before stopping service"
    );

    // Verify Job Object PID tracking & RSS memory sampling cover the nested tree
    let managed_pids = pm.all_managed_pids();
    assert_eq!(
        managed_pids.get(&gc_pid).map(String::as_str),
        Some(svc.id.as_str()),
        "all_managed_pids should track grandchild PID inside the Job Object"
    );
    let metrics = pm.sample_all_memory(Some(&db));
    let svc_metric = metrics
        .iter()
        .find(|m| m.service_id == svc.id)
        .expect("should sample RSS memory for running service");
    assert!(
        svc_metric.memory_mb.unwrap_or(0.0) > 0.0,
        "sampled RSS memory should be positive"
    );
    assert!(
        svc_metric.process_count >= 2,
        "process tree count should include nested grandchild"
    );

    // Stop the service -> Win32 Job Object must kill the entire process tree
    pm.stop_service(&db, &svc.id).await.unwrap();

    // Wait briefly for OS process table cleanup
    let mut still_alive = true;
    for _ in 0..30 {
        if !is_windows_pid_alive(gc_pid) {
            still_alive = false;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !still_alive,
        "grandchild PID {gc_pid} survived service stop — Job Object tree cleanup failed!"
    );
}

/// A process spawned by the service before it is bound to the Job Object would be orphaned.
/// Delays the binding on purpose and verifies the command cannot run in that window.
#[cfg(windows)]
#[tokio::test]
async fn win32_child_does_not_run_before_job_object_is_bound() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("ran.txt");
    let mut cmd = platform::build_shell_command("echo ran>ran.txt");
    cmd.current_dir(tmp.path());
    let mut child = cmd.spawn().unwrap();

    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        !marker.exists(),
        "command ran before being bound to the job"
    );

    let _tree = ProcessTreeHandle::create_and_assign(&child).unwrap();
    tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .expect("child should be resumed after binding")
        .unwrap();
    assert!(marker.exists());
}

#[cfg(windows)]
#[tokio::test]
async fn win32_wrapper_in_working_dir_runs_despite_inherited_lookup_restriction() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("gradlew.bat"), "@exit /b 7\r\n").unwrap();
    std::env::set_var("NoDefaultCurrentDirectoryInExePath", "1");

    let mut cmd = platform::build_shell_command("gradlew.bat :start:bootRun");
    cmd.current_dir(tmp.path());
    let mut child = cmd.spawn().unwrap();
    let _tree = ProcessTreeHandle::create_and_assign(&child).unwrap();
    let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .expect("wrapper should exit")
        .unwrap();
    assert_eq!(status.code(), Some(7), "the wrapper itself should have run");
}

#[cfg(unix)]
fn is_unix_pid_alive(pid: u32) -> bool {
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(unix)]
#[tokio::test]
async fn unix_process_group_kills_nested_grandchild_process_on_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let pid_file = tmp.path().join("grandchild.pid");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());

    let project = db
        .create_project(ProjectCreateIn {
            name: "PgrpTest".into(),
            root_dir: tmp.path().to_string_lossy().into_owned(),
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

    let script = format!(
        "sleep 60 & child=$!; echo $child > '{}'; echo GRANDCHILD_PID=$child; wait $child",
        pid_file.to_string_lossy()
    );

    let svc = db
        .create_service(ServiceCreateIn {
            project_id: project.id.clone(),
            name: "nested-tree".into(),
            kind: "custom".into(),
            root_dir: tmp.path().to_string_lossy().into_owned(),
            working_dir: tmp.path().to_string_lossy().into_owned(),
            module_name: String::new(),
            command: script,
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

    pm.start_service(&db, &secrets, &svc.id).await.unwrap();

    let mut grandchild_pid: Option<u32> = None;
    for _ in 0..80 {
        if let Ok(content) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = content.trim().parse::<u32>() {
                grandchild_pid = Some(pid);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let gc_pid = grandchild_pid.expect("grandchild process should have written its PID");
    assert!(
        is_unix_pid_alive(gc_pid),
        "grandchild PID {gc_pid} should be alive before stopping service"
    );

    let managed_pids = pm.all_managed_pids();
    assert_eq!(
        managed_pids.get(&gc_pid).map(String::as_str),
        Some(svc.id.as_str()),
        "all_managed_pids should track grandchild PID inside the process group"
    );
    let metrics = pm.sample_all_memory(Some(&db));
    let svc_metric = metrics
        .iter()
        .find(|m| m.service_id == svc.id)
        .expect("should sample RSS memory for running service");
    assert!(
        svc_metric.memory_mb.unwrap_or(0.0) > 0.0,
        "sampled RSS memory should be positive"
    );
    assert!(
        svc_metric.process_count >= 2,
        "process tree count should include nested grandchild"
    );

    pm.stop_service(&db, &svc.id).await.unwrap();

    let mut still_alive = true;
    for _ in 0..40 {
        if !is_unix_pid_alive(gc_pid) {
            still_alive = false;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !still_alive,
        "grandchild PID {gc_pid} survived service stop — process group cleanup failed!"
    );
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn macos_cpu_sampling_reports_nonzero_on_busy_process() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(InMemorySecretStore::new());
    let pm = ProcessManager::new(500, tmp.path().to_path_buf());

    let svc = test_service(
        &db,
        tmp.path(),
        "custom",
        "i=0; while [ $i -lt 2000000 ]; do i=$((i + 1)); done; sleep 30",
        "",
    );
    pm.start_service(&db, &secrets, &svc.id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = pm.sample_all_memory(Some(&db));
    tokio::time::sleep(Duration::from_millis(350)).await;
    let second = pm.sample_all_memory(Some(&db));
    pm.stop_all_blocking();

    let pt = second
        .iter()
        .find(|m| m.service_id == svc.id)
        .expect("busy process should produce a telemetry sample");
    assert!(
        pt.cpu_percent.unwrap_or(0.0) > 0.0,
        "expected positive CPU percent from mach timebase sampling, got {:?}",
        pt.cpu_percent
    );
}
