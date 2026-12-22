use std::collections::{HashMap, VecDeque};
use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use regex::Regex;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::db::{utc_now_iso, Database};
use crate::error::{AppError, AppResult};
use crate::models::{
    LogBatchEvent, LogEntry, PortEntry, Project, Service, ServiceLogStats, ServiceMetricPoint,
    ServiceMonitorData, ServiceProcessDetail, ServiceRuntimeSnapshot, ServiceTelemetryPoint,
    Toolchain,
};
use crate::secrets::SecretStore;
use crate::toolchain::{resolve_build_toolchain, resolve_effective_jdk, resolve_runtime};

pub type SharedEmitter = Arc<dyn Fn(&str, Value) + Send + Sync>;

const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_LOGGED_ENDPOINTS: usize = 64;
const ENDPOINT_REFRESH_IDLE: u8 = 0;
const ENDPOINT_REFRESH_RUNNING: u8 = 1;
const ENDPOINT_REFRESH_DIRTY: u8 = 2;
const GRACEFUL_STOP_TIMEOUT_MS: u64 = 3000;
const LOG_FLUSH_INTERVAL_MS: u64 = 50;
const PORT_READY_TIMEOUT_SECS: u64 = 60;

// =============================================================================
// Platform Process Tree Handle (Win32 Job Object / Unix Process Group)
// =============================================================================

#[cfg(windows)]
#[path = "process/windows.rs"]
mod platform;

#[cfg(unix)]
#[path = "process/unix.rs"]
mod platform;

use platform::ProcessTreeHandle;

mod actions;
mod build;
mod changes;
mod control;
mod exit;
mod go;
mod gradle;
mod health;
pub use health::HealthConfig;
mod launcher;
mod logs;
mod metrics;
mod monitor;
mod orchestration;
mod output;
mod parse;
pub(crate) mod probe;
mod runtime;
mod spawn;
mod staleness;

use build::build_action_label;
pub use build::derive_build_command;
pub(crate) use go::{go_package_dir, parse_go_run};
use gradle::*;
pub use launcher::*;
pub use logs::RingLogBuffer;
use logs::{read_stream_lines, LogInterest};
pub use orchestration::{Batch, LaunchProgress};
pub use parse::*;
pub use staleness::detect_service_staleness;

struct RunningProcess {
    probe: health::Probe,
    run_id: u64,
    start_seq: u64,
    handle: Arc<ProcessTreeHandle>,
    exit_rx: Mutex<Option<oneshot::Receiver<Option<i32>>>>,
    stop_done: Mutex<Option<tokio::sync::watch::Receiver<bool>>>,
    started_at_sys: SystemTime,
    is_prebuild: bool,
    /// Set for Gradle services. Until this file exists, the tree is run by Gradle's daemon, which
    /// ignores Ctrl+C (and so does an app it forks): after the client exits there is nothing left
    /// worth waiting for.
    gradle_launch_script: Option<PathBuf>,
}

const MAX_TELEMETRY_POINTS: usize = 60;

struct ServiceRuntimeEntry {
    snapshot: ServiceRuntimeSnapshot,
    logs: RingLogBuffer,
    active: Option<RunningProcess>,
    handoff: Option<u64>,
    last_run: u64,
    // A manual stop and an early clean exit can both have exit code zero.
    stop_requested: bool,
    retries_left: u8,
    telemetry: VecDeque<ServiceTelemetryPoint>,
    health_history: VecDeque<crate::models::HealthSample>,
    last_cpu_sample: Option<(Instant, u64)>,
    last_processes: Vec<ServiceProcessDetail>,
    /// Local ports mentioned in the output, with the first URL seen for each. A service also logs
    /// addresses it only talks to (a proxy target, say), so these are candidates, not its own ports.
    logged_endpoints: Vec<(u16, String)>,
}

impl ServiceRuntimeEntry {
    fn empty(id: &str, capacity: usize) -> Self {
        Self {
            snapshot: ServiceRuntimeSnapshot::stopped(id),
            logs: RingLogBuffer::new(capacity),
            active: None,
            handoff: None,
            last_run: 0,
            stop_requested: false,
            retries_left: 0,
            telemetry: VecDeque::with_capacity(MAX_TELEMETRY_POINTS),
            health_history: VecDeque::new(),
            last_cpu_sample: None,
            last_processes: Vec::new(),
            logged_endpoints: Vec::new(),
        }
    }

    /// The probe of a run that is up but not yet known to listen on its expected port.
    fn awaited_port(&self) -> Option<(u16, health::Probe)> {
        let active = self.active.as_ref().filter(|a| !a.is_prebuild)?;
        if self.snapshot.ready_at.is_some() || self.snapshot.status == "stopping" {
            return None;
        }
        Some((active.probe.port?, active.probe.clone()))
    }
}
pub struct ProcessManager {
    native_console: AtomicBool,
    health: tokio::sync::watch::Sender<HealthConfig>,
    entries: Mutex<HashMap<String, ServiceRuntimeEntry>>,
    interest: Mutex<LogInterest>,
    emitter: Mutex<Option<SharedEmitter>>,
    changes: Mutex<changes::ChangeCache>,
    launch_gate: Mutex<()>,
    next_run_id: AtomicU64,
    flusher_started: AtomicBool,
    endpoint_refresh_state: AtomicU8,
    paused: AtomicBool,
    default_buffer_lines: Mutex<usize>,
    project_batch_gen: Mutex<HashMap<String, orchestration::ProjectBatch>>,
    /// StackDock's own data directory, for generated helper files.
    support_dir: PathBuf,
}

impl ProcessManager {
    pub fn set_native_console(&self, enabled: bool) {
        self.native_console.store(enabled, Ordering::Relaxed);
    }

    pub fn new(buffer_lines: usize, support_dir: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            native_console: AtomicBool::new(false),
            health: tokio::sync::watch::channel(HealthConfig::default()).0,
            entries: Mutex::new(HashMap::new()),
            interest: Mutex::default(),
            emitter: Mutex::new(None),
            changes: Mutex::default(),
            launch_gate: Mutex::new(()),
            next_run_id: AtomicU64::new(1),
            flusher_started: AtomicBool::new(false),
            endpoint_refresh_state: AtomicU8::new(ENDPOINT_REFRESH_IDLE),
            paused: AtomicBool::new(false),
            default_buffer_lines: Mutex::new(buffer_lines.clamp(200, 20000)),
            project_batch_gen: Mutex::new(HashMap::new()),
            support_dir,
        })
    }

    fn check_launch(&self, service: &Service, handoff: Option<u64>) -> AppResult<()> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let current = entries.get(&service.id);
        if current.and_then(|e| e.handoff) != handoff || current.is_some_and(|e| e.active.is_some())
        {
            return Err(AppError::BadRequest(crate::tf!(
                "服务「{}」正在运行或启动已取消",
                "Service \"{}\" is already running or launch was cancelled",
                service.name
            )));
        }
        Ok(())
    }

    pub fn pause_logs(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    pub fn set_emitter(&self, emitter: SharedEmitter) {
        let mut g = self.emitter.lock().unwrap_or_else(|p| p.into_inner());
        *g = Some(emitter);
    }

    pub fn set_buffer_lines(&self, lines: usize) {
        let clamped = lines.clamp(200, 20000);
        *self
            .default_buffer_lines
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = clamped;
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        for entry in entries.values_mut() {
            entry.logs.set_capacity(clamped);
        }
    }

    fn current_buffer_lines(&self) -> usize {
        *self
            .default_buffer_lines
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    fn emit(&self, event: &str, payload: Value) {
        let cb = self
            .emitter
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(f) = cb {
            f(event, payload);
        }
    }

    fn emit_status(&self, snapshot: &ServiceRuntimeSnapshot) {
        if let Ok(v) = serde_json::to_value(snapshot) {
            self.emit("service-status", v);
        }
    }

    pub(crate) fn bump_project_batch_gen(&self, project_id: &str) -> u64 {
        let mut gens = self
            .project_batch_gen
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let entry = gens.entry(project_id.to_string()).or_default();
        entry.generation = entry.generation.wrapping_add(1);
        let generation = entry.generation;
        let cancelled = entry.progress.take().is_some();
        drop(gens);
        if cancelled {
            self.emit("launch-progress", Value::Null);
        }
        generation
    }

    fn is_project_batch_current(&self, project_id: &str, expected_gen: u64) -> bool {
        let gens = self
            .project_batch_gen
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        gens.get(project_id).map(|b| b.generation) == Some(expected_gen)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum TierWaitOutcome {
    Ready,
    TimedOut(Option<String>),
    Conflict(String),
    Cancelled,
    /// Name of a service in the tier that crashed
    Failed(String),
}

enum LaunchStep {
    Run,
    Build(String, &'static str, bool),
    Resume(u64),
}
#[derive(Clone)]
struct ChainStartContext {
    service: Service,
    project: Option<Project>,
    toolchains: Vec<Toolchain>,
    secrets: Arc<dyn SecretStore>,
    java_utf8: bool,
}

async fn is_local_tcp_port_open(port: u16) -> bool {
    local_tcp_with_timeout(port, Duration::from_millis(200)).await
}

async fn local_tcp_with_timeout(port: u16, timeout: Duration) -> bool {
    let addrs = [
        SocketAddr::from(([127, 0, 0, 1], port)),
        SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
    ];
    for addr in addrs {
        if tokio::time::timeout(timeout, TcpStream::connect(addr))
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

async fn probe_local_http(port: u16, path: &str) -> Result<u16, String> {
    probe_http_with_timeout(port, path, Duration::from_secs(2)).await
}

async fn probe_http_with_timeout(port: u16, path: &str, timeout: Duration) -> Result<u16, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addrs = [
        SocketAddr::from(([127, 0, 0, 1], port)),
        SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
    ];
    let mut last_err = String::from("connection refused");
    for addr in addrs {
        let attempt = tokio::time::timeout(timeout, async {
            let mut stream = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
            let host = if addr.is_ipv6() {
                format!("[::1]:{port}")
            } else {
                format!("127.0.0.1:{port}")
            };
            let req = format!(
                "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: StackDock-Probe/1\r\nAccept: */*\r\nConnection: close\r\n\r\n"
            );
            stream
                .write_all(req.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            let mut buf = [0u8; 4096];
            let mut read = 0usize;
            while read < buf.len() {
                let n = stream
                    .read(&mut buf[read..])
                    .await
                    .map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                read += n;
                if buf[..read].contains(&b'\n') {
                    break;
                }
            }
            let head = String::from_utf8_lossy(&buf[..read]);
            let status_line = head.lines().next().unwrap_or("");
            if !status_line.starts_with("HTTP/") {
                return Err("invalid HTTP response".into());
            }
            status_line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u16>().ok())
                .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))
        })
        .await;
        match attempt {
            Ok(Ok(code)) => return Ok(code),
            Ok(Err(e)) => last_err = e,
            Err(_) => last_err = "request timed out".into(),
        }
    }
    Err(last_err)
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        self.stop_all_blocking();
    }
}

/// After Ctrl+C, cmd.exe asks whether to abort a batch file such as `gradlew.bat`. With no input to
/// read it aborts at once, so the question means nothing to the user.
fn is_batch_abort_prompt(line: &str) -> bool {
    let rest = ["终止批处理操作吗(Y/N)?", "Terminate batch job (Y/N)?"]
        .iter()
        .fold(line.to_string(), |text, prompt| text.replace(prompt, ""));
    rest.len() < line.len() && rest.trim().is_empty()
}

// =============================================================================
// Unit & Integration Tests
// =============================================================================

#[cfg(test)]
mod tests;
