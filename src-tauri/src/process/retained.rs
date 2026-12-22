//! Opt-in local scripts: a small headless child owns the pipes and process group.
//! No launch agent, login item or disk log. The GUI can detach and reconnect
//! without making a running Python writer fail with a broken pipe.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::UnixStream as StdStream;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, watch};

fn host_dir(data: &Path) -> io::Result<PathBuf> {
    let dir = data.join("runs");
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

fn socket_path(data: &Path, id: &str) -> io::Result<PathBuf> {
    let id = uuid::Uuid::parse_str(id).map_err(io::Error::other)?;
    Ok(host_dir(data)?.join(URL_SAFE_NO_PAD.encode(id.as_bytes())))
}

fn nonblocking(stream: StdStream) -> io::Result<UnixStream> {
    stream.set_nonblocking(true)?;
    UnixStream::from_std(stream)
}

pub(super) fn prepare(
    data: &Path,
    service: &Service,
    command: &str,
    keep: bool,
    cmd: &mut tokio::process::Command,
) -> AppResult<Option<UnixStream>> {
    let fail = |e: io::Error| AppError::Internal(format!("Script host: {e}"));
    if !keep && !data.join("runs").exists() {
        return Ok(None);
    }
    let socket = socket_path(data, &service.id).map_err(fail)?;
    if socket.exists() {
        match StdStream::connect(&socket) {
            Ok(_) => {
                return Err(AppError::BadRequest(
                    crate::i18n::tr(
                        "脚本已在后台运行，请重新打开应用",
                        "The script is already running. Reopen the app.",
                    )
                    .into(),
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                std::fs::remove_file(&socket).map_err(fail)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(fail(e)),
        }
    }
    if !keep {
        return Ok(None);
    }
    let (gui, host) = StdStream::pair().map_err(fail)?;
    *cmd = tokio::process::Command::new(std::env::current_exe().map_err(fail)?);
    cmd.arg("--script-host")
        .arg(socket)
        .arg(command)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(host)))
        .stderr(Stdio::piped());
    Ok(Some(nonblocking(gui).map_err(fail)?))
}

type Line = (&'static str, String);
async fn read_pipe(
    reader: impl AsyncRead + Unpin,
    stream: &'static str,
    tx: mpsc::Sender<Line>,
) -> io::Result<()> {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    while let Some(text) = logs::read_bounded(&mut reader, &mut buf).await? {
        if tx.send((stream, text)).await.is_err() {
            break;
        }
    }
    Ok(())
}

// A slow or absent viewer must never block the child. A new viewer receives
// the bounded backlog, then follows by sequence number without losing a wakeup.
async fn transmit(
    mut stream: UnixStream,
    ring: Arc<Mutex<RingLogBuffer>>,
    mut changed: watch::Receiver<()>,
) -> io::Result<()> {
    let mut next = 0u64;
    loop {
        changed.borrow_and_update();
        let mut bytes = Vec::new();
        {
            let log = ring.lock().unwrap_or_else(|p| p.into_inner());
            let skip = log
                .entries
                .front()
                .map(|e| next.saturating_sub(e.seq) as usize)
                .unwrap_or(0);
            for entry in log.entries.iter().skip(skip) {
                serde_json::to_writer(&mut bytes, &(&entry.stream, &entry.text))?;
                bytes.push(b'\n');
            }
            next = log.next_seq();
        }
        stream.write_all(&bytes).await?;
        if changed.changed().await.is_err() {
            return Ok(());
        }
    }
}

async fn host(path: PathBuf, command: String) -> io::Result<i32> {
    let first = nonblocking(StdStream::from(io::stdout().as_fd().try_clone_to_owned()?))?;
    let listener = UnixListener::bind(&path)?;
    let mut child = tokio::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let (tx, mut rx) = mpsc::channel(64);
    let out = child.stdout.take().expect("stdout piped");
    let err = child.stderr.take().expect("stderr piped");
    tokio::spawn(read_pipe(out, "stdout", tx.clone()));
    tokio::spawn(read_pipe(err, "stderr", tx));
    let ring = Arc::new(Mutex::new(RingLogBuffer::new(512)));
    let (changed, watcher) = watch::channel(());
    let mut sender = tokio::spawn(transmit(first, ring.clone(), watcher));
    let code = loop {
        tokio::select! {
            status = child.wait() => break status?.code().unwrap_or(1),
            Some((key, text)) = rx.recv() => {
                ring.lock().unwrap_or_else(|p| p.into_inner()).push(key, "", text);
                changed.send_replace(());
            }
            peer = listener.accept() => {
                let (mut peer, _) = peer?;
                // A liveness check made before a duplicate start must not evict
                // the current viewer. Only a restoring GUI requests a subscription.
                if !matches!(tokio::time::timeout(Duration::from_millis(250), peer.read_u8()).await, Ok(Ok(1))) {
                    continue;
                }
                sender.abort();
                sender = tokio::spawn(transmit(peer, ring.clone(), changed.subscribe()));
            }
        }
    };
    drop(listener);
    let _ = std::fs::remove_file(path);
    // Drain output already in the pipes without waiting for inherited handles forever.
    let _ = tokio::time::timeout(Duration::from_millis(300), async {
        while let Some((key, text)) = rx.recv().await {
            ring.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(key, "", text);
        }
    })
    .await;
    ring.lock()
        .unwrap_or_else(|p| p.into_inner())
        .push("exit", "", code.to_string());
    changed.send_replace(());
    drop(changed);
    let _ = tokio::time::timeout(Duration::from_secs(1), sender).await;
    Ok(code)
}

pub fn run_host() -> io::Result<i32> {
    let mut args = std::env::args_os().skip(2);
    let path = PathBuf::from(
        args.next()
            .ok_or_else(|| io::Error::other("Missing script socket"))?,
    );
    let command = args
        .next()
        .and_then(|v| v.into_string().ok())
        .ok_or_else(|| io::Error::other("Missing command"))?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(host(path, command))
}

pub(super) async fn receive(
    stream: UnixStream,
    pm: Arc<ProcessManager>,
    sid: String,
    run: u64,
) -> Option<i32> {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let count = (&mut reader)
            .take((MAX_LINE_BYTES * 6 + 1024) as u64)
            .read_until(b'\n', &mut buf)
            .await
            .ok()?;
        if count == 0 || buf.last() != Some(&b'\n') {
            return None;
        }
        let (key, text): (String, String) = serde_json::from_slice(&buf).ok()?;
        match key.as_str() {
            "exit" => return text.parse().ok(),
            "stderr" | "stdout" => pm.append_stream_output(&sid, &key, text, Some(run)),
            _ => return None,
        }
    }
}

// Never restore from a PID file: identify the live socket peer and its group
// through the kernel. A stale socket left after SIGKILL cannot name a new PID.
fn owner(stream: &StdStream) -> io::Result<(u32, SystemTime)> {
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of_val(&pid) as libc::socklen_t;
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    unsafe {
        if libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            (&mut pid as *mut libc::pid_t).cast(),
            &mut len,
        ) != 0
            || pid <= 1
            || libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            ) != size
            || info.pbi_uid != libc::geteuid()
            || info.pbi_pgid != pid as u32
            || info.pbi_pid != pid as u32
        {
            return Err(io::Error::other(
                "Cannot verify local script host process group",
            ));
        }
    }
    Ok((
        pid as u32,
        SystemTime::UNIX_EPOCH
            + Duration::from_secs(info.pbi_start_tvsec)
            + Duration::from_micros(info.pbi_start_tvusec),
    ))
}

impl ProcessManager {
    pub(crate) fn detach_scripts(&self) {
        let _gate = self.launch_gate.lock().unwrap_or_else(|p| p.into_inner());
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        for entry in entries.values_mut() {
            if !entry.stop_requested && entry.active.as_ref().is_some_and(|a| a.retained) {
                if let Some(active) = entry.active.take() {
                    active.handle.release_group();
                }
            }
        }
    }

    pub async fn restore_scripts(self: &Arc<Self>, db: &Arc<Database>) -> AppResult<()> {
        if !self.support_dir.join("runs").exists() {
            return Ok(());
        }
        for service in db.list_services(None)? {
            if let Err(e) = self.restore_script(db, &service) {
                db.record_activity(
                    "error",
                    "service",
                    &format!("Restore {}: {e}", service.name),
                );
            }
        }
        Ok(())
    }

    fn restore_script(self: &Arc<Self>, db: &Arc<Database>, service: &Service) -> AppResult<()> {
        let sid = service.id.clone();
        let path =
            socket_path(&self.support_dir, &sid).map_err(|e| AppError::Internal(e.to_string()))?;
        if !path.exists() {
            return Ok(());
        }
        if self
            .entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&sid)
            .is_some_and(|e| e.active.is_some())
        {
            return Ok(());
        }
        let mut socket = match StdStream::connect(&path) {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                return Ok(())
            }
            Err(e) => {
                return Err(AppError::Internal(e.to_string()));
            }
        };
        let (pid, started) = owner(&socket).map_err(|e| AppError::Internal(e.to_string()))?;
        let flow = crate::workflow::Workflow::load(db, &service.project_id)?;
        std::io::Write::write_all(&mut socket, &[1])
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let stream = nonblocking(socket).map_err(|e| AppError::Internal(e.to_string()))?;
        let run_id = self.next_run_id.fetch_add(1, Ordering::AcqRel);
        let (exit_tx, exit_rx) = oneshot::channel();
        let mut entry = ServiceRuntimeEntry::empty(&sid, self.current_buffer_lines());
        entry.last_run = run_id;
        entry.snapshot.status = "running".into();
        entry.snapshot.pid = Some(pid);
        entry.snapshot.started_at =
            Some(chrono::DateTime::<chrono::Utc>::from(started).to_rfc3339());
        entry.active = Some(RunningProcess {
            probe: health::Probe::new(service, &flow),
            run_id,
            start_seq: entry.logs.next_seq(),
            handle: Arc::new(ProcessTreeHandle::from_host(pid)),
            exit_rx: Mutex::new(Some(exit_rx)),
            stop_done: Mutex::new(None),
            started_at_sys: started,
            is_prebuild: false,
            retained: true,
            gradle_launch_script: None,
        });
        self.entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(sid.clone(), entry);
        self.ensure_flusher_running();
        let source = tokio::spawn(receive(stream, self.clone(), sid.clone(), run_id));
        exit::ExitMonitor {
            sid,
            sname: service.name.clone(),
            db_clone: db.clone(),
            step_lbl: "script",
            run_id,
            is_prebuild: false,
            prepared_at: Instant::now(),
            child: exit::Source::Host(source),
            exit_tx,
            chain_after: None,
            retry: None,
        }
        .watch(self.clone());
        Ok(())
    }
}
