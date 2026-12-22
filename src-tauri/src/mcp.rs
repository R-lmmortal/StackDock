//! The executable's --mcp mode is a stdio adapter, not another desktop instance.
//! Only the running app touches SQLite, launches children or owns the log buffers.
use crate::error::{AppError, AppResult};
use crate::state::{default_data_dir, AppState};
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

mod tools;

const MAX_REQUEST: usize = 1024 * 1024;
const MAX_RESPONSE: u64 = 4 * 1024 * 1024;

pub(crate) fn private_dir(data: &Path) -> io::Result<PathBuf> {
    let dir = data.join("ipc");
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        other => other?,
    }
    let metadata = dir.symlink_metadata()?;
    if !metadata.is_dir()
        || metadata.mode() & 0o077 != 0
        || metadata.uid() != unsafe { libc::geteuid() }
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "StackDock IPC needs a private directory (0700)",
        ));
    }
    Ok(dir)
}

#[derive(Default)]
pub struct Server {
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl Server {
    pub fn enabled(&self) -> bool {
        self.task
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
    }

    pub fn configure(&self, state: &Arc<AppState>, enabled: bool) -> AppResult<()> {
        let mut task = self.task.lock().unwrap_or_else(|p| p.into_inner());
        if !enabled {
            // Stop serving before anything that can fail, so that "off" always takes effect.
            let server = task.take();
            if let Some(server) = &server {
                server.abort();
            }
            state.db.set_setting("mcp_control", "false")?;
            state.db.set_setting("mcp_enabled", "false")?;
            if server.is_some() {
                // A socket file left behind is harmless: enabling again replaces it.
                let _ = std::fs::remove_file(state.data_dir.join("ipc").join("mcp.sock"));
            }
            return Ok(());
        }
        if task.is_some() {
            return Ok(());
        }
        let fail = |e: io::Error| AppError::Internal(format!("MCP: {e}"));
        let path = private_dir(&state.data_dir).map_err(fail)?.join("mcp.sock");
        if path.exists() {
            match UnixStream::connect(&path) {
                Ok(_) => return Err(AppError::Internal("MCP is already running".into())),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                    std::fs::remove_file(&path).map_err(fail)?
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(fail(e)),
            }
        }
        let listener = UnixListener::bind(path).map_err(fail)?;
        listener.set_nonblocking(true).map_err(fail)?;
        state.db.set_setting("mcp_enabled", "true")?;
        let weak = Arc::downgrade(state);
        *task = Some(tauri::async_runtime::spawn(async move {
            let listener =
                tokio::net::UnixListener::from_std(listener).expect("non-blocking MCP listener");
            let slots = Arc::new(tokio::sync::Semaphore::new(8));
            loop {
                let Ok(permit) = slots.clone().acquire_owned().await else {
                    break;
                };
                let (stream, _) = match listener.accept().await {
                    Ok(peer) => peer,
                    Err(err) => {
                        tracing::warn!("MCP accept: {err}");
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        continue;
                    }
                };
                let Some(state) = weak.upgrade() else { break };
                tokio::spawn(async move {
                    let _permit = permit;
                    if let Err(err) = serve(stream, state).await {
                        tracing::debug!("MCP client disconnected: {err}");
                    }
                });
            }
        }));
        Ok(())
    }
}

async fn serve(stream: tokio::net::UnixStream, state: Arc<AppState>) -> io::Result<()> {
    let mut data = Vec::new();
    let (reader, mut out) = stream.into_split();
    let mut input = BufReader::new(reader.take(MAX_REQUEST as u64 + 1));
    tokio::time::timeout(Duration::from_secs(5), input.read_until(b'\n', &mut data)).await??;
    if data.len() > MAX_REQUEST || data.last() != Some(&b'\n') {
        return Ok(());
    }
    let params: Value = serde_json::from_slice(&data)?;
    if !state.mcp.enabled() || crate::is_quitting() {
        return Ok(());
    }
    let reply = match tools::call(&state, &params).await {
        Ok(data) => json!({"content":[{"type":"text","text":data.to_string()}]}),
        Err(err) => tool_error(&err.to_string()),
    };
    let mut bytes = serde_json::to_vec(&reply)?;
    if bytes.len() as u64 >= MAX_RESPONSE {
        bytes = serde_json::to_vec(&tool_error("Result too large. Narrow your query."))?;
    }
    tokio::time::timeout(Duration::from_secs(5), out.write_all(&bytes)).await??;
    Ok(())
}

fn tool_error(text: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":text}]})
}

fn forward(params: &Value) -> io::Result<Value> {
    let path = private_dir(&default_data_dir())?.join("mcp.sock");
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    serde_json::to_writer(&mut stream, params)?;
    stream.write_all(b"\n")?;
    let mut buf = Vec::new();
    stream.take(MAX_RESPONSE).read_to_end(&mut buf)?;
    Ok(serde_json::from_slice(&buf)?)
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn request(msg: Value) -> Option<Value> {
    let id = msg["id"].clone();
    if msg["jsonrpc"] != "2.0" || !msg["method"].is_string() {
        return Some(error(id, -32600, "Invalid request"));
    }
    msg.get("id")?;
    let params = &msg["params"];
    let result = match msg["method"].as_str()? {
        "initialize" => {
            let version = params["protocolVersion"]
                .as_str()
                .filter(|v| {
                    matches!(
                        *v,
                        "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25"
                    )
                })
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":version, "capabilities":{"tools":{}},
                "serverInfo":{"name":"stackdock","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools::list()}),
        "tools/call" if params["name"].is_string() => forward(params).unwrap_or_else(|e| {
            tool_error(&format!(
                "Start StackDock and enable MCP in Settings. Check status before retrying: {e}"
            ))
        }),
        "tools/call" => return Some(error(id, -32602, "Missing tool name")),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn send(output: &Mutex<io::Stdout>, reply: &Value) -> io::Result<()> {
    let mut output = output.lock().unwrap_or_else(|p| p.into_inner());
    serde_json::to_writer(&mut *output, reply)?;
    output.write_all(b"\n")?;
    output.flush()
}

pub fn stdio() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let output = Arc::new(Mutex::new(io::stdout()));
    let mut calls: Vec<std::thread::JoinHandle<()>> = Vec::new();
    loop {
        let mut data = Vec::new();
        if input
            .by_ref()
            .take(MAX_REQUEST as u64 + 1)
            .read_until(b'\n', &mut data)?
            == 0
        {
            break;
        }
        if data.len() > MAX_REQUEST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "MCP request exceeds 1 MiB",
            ));
        }
        let msg: Value = match serde_json::from_slice(&data) {
            Ok(msg) => msg,
            Err(_) => {
                send(&output, &error(Value::Null, -32700, "Parse error"))?;
                continue;
            }
        };
        if msg["method"] == "tools/call" {
            // Starting a service can take a while; its status and logs stay readable meanwhile.
            let output = Arc::clone(&output);
            calls.retain(|call| !call.is_finished());
            calls.push(std::thread::spawn(move || {
                if let Some(reply) = request(msg) {
                    let _ = send(&output, &reply);
                }
            }));
        } else if let Some(reply) = request(msg) {
            send(&output, &reply)?;
        }
    }
    for call in calls {
        let _ = call.join();
    }
    Ok(())
}
