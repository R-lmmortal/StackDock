use super::*;

struct StopDoneGuard(tokio::sync::watch::Sender<bool>);

impl Drop for StopDoneGuard {
    fn drop(&mut self) {
        let _ = self.0.send(true);
    }
}

enum StopAction {
    WaitInFlight(Option<tokio::sync::watch::Receiver<bool>>),
    Begin {
        run_id: u64,
        is_prebuild: bool,
        handle: Arc<ProcessTreeHandle>,
        rx: Option<oneshot::Receiver<Option<i32>>>,
        leaves_daemon: bool,
        stopping_snap: Box<ServiceRuntimeSnapshot>,
        done_guard: StopDoneGuard,
    },
}

impl ProcessManager {
    pub async fn stop_service(
        self: &Arc<Self>,
        db: &Arc<Database>,
        service_id: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        let action = {
            let _launch = self.launch_gate.lock().unwrap_or_else(|p| p.into_inner());
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            let Some(entry) = entries.get_mut(service_id) else {
                return Ok(ServiceRuntimeSnapshot::stopped(service_id));
            };
            entry.stop_requested = true;
            let Some(ref active) = entry.active else {
                let cancelled = entry.handoff.take().is_some();
                entry.snapshot.is_prebuilding = false;
                entry.snapshot.status = "stopped".into();
                entry.snapshot.pid = None;
                let snap = entry.snapshot.clone();
                drop(entries);
                drop(_launch);
                if cancelled {
                    self.emit_status(&snap);
                }
                return Ok(snap);
            };
            if entry.snapshot.status == "stopping" {
                let wait_rx = active
                    .stop_done
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                StopAction::WaitInFlight(wait_rx)
            } else {
                let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
                *active.stop_done.lock().unwrap_or_else(|p| p.into_inner()) = Some(stop_rx);
                entry.snapshot.health = None;
                entry.snapshot.status = "stopping".into();
                let run_id = active.run_id;
                let is_prebuild = active.is_prebuild;
                let handle = Arc::clone(&active.handle);
                let rx = active
                    .exit_rx
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .take();
                let snap = entry.snapshot.clone();
                let leaves_daemon = active
                    .gradle_launch_script
                    .as_ref()
                    .is_some_and(|script| !script.exists());
                StopAction::Begin {
                    run_id,
                    is_prebuild,
                    handle,
                    rx,
                    leaves_daemon,
                    stopping_snap: Box::new(snap),
                    done_guard: StopDoneGuard(stop_tx),
                }
            }
        };

        let (run_id, is_prebuild, handle, rx, leaves_daemon, stopping_snap, _done_guard) =
            match action {
                StopAction::WaitInFlight(mut wait_rx) => {
                    if let Some(ref mut rx) = wait_rx {
                        let _ = rx.wait_for(|&done| done).await;
                    }
                    return Ok(self.get_snapshot(service_id));
                }
                StopAction::Begin {
                    run_id,
                    is_prebuild,
                    handle,
                    rx,
                    leaves_daemon,
                    stopping_snap,
                    done_guard,
                } => (
                    run_id,
                    is_prebuild,
                    handle,
                    rx,
                    leaves_daemon,
                    stopping_snap,
                    done_guard,
                ),
            };
        self.append_log_line(
            service_id,
            "system",
            crate::i18n::tr(
                "■ 正在停止服务进程树...",
                "■ Stopping service process tree...",
            )
            .into(),
        );
        self.emit_status(&stopping_snap);

        // 1. Ask the tree to exit and wait for all of it: the root shell may exit before the
        //    actual node / java process has finished its shutdown hooks.
        let h_graceful = Arc::clone(&handle);
        let exited_cleanly = tokio::time::timeout(
            Duration::from_millis(GRACEFUL_STOP_TIMEOUT_MS),
            async move {
                let worker = Arc::clone(&h_graceful);
                let delivered = tokio::task::spawn_blocking(move || worker.request_graceful_stop())
                    .await
                    .unwrap_or(false);
                let Some(rx) = rx.filter(|_| delivered) else {
                    return false;
                };
                let _ = rx.await;
                while !leaves_daemon && h_graceful.is_tree_alive() {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                true
            },
        )
        .await
        .unwrap_or(false);

        // 2. Otherwise force TerminateJobObject / SIGKILL

        if !exited_cleanly {
            let h_kill = Arc::clone(&handle);
            let _ = tokio::task::spawn_blocking(move || {
                h_kill.terminate_tree();
            })
            .await;
            // Give OS a tiny moment to reap & fire monitor
            tokio::time::sleep(Duration::from_millis(80)).await;
        } else {
            // Still ensure Job Object handle is closed cleanly
            handle.terminate_tree();
        }

        let (final_snap, finalized, old_active) = {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(entry) = entries.get_mut(service_id) {
                let matches_run = entry.active.as_ref().is_some_and(|a| a.run_id == run_id);
                if matches_run && entry.snapshot.status == "stopping" {
                    let old_active = entry.active.take();
                    entry.last_cpu_sample = None;
                    entry.last_processes.clear();
                    entry.snapshot.pid = None;
                    entry.snapshot.status = "stopped".into();
                    entry.snapshot.is_prebuilding = false;
                    entry.snapshot.memory_mb = None;
                    entry.snapshot.cpu_percent = None;
                    entry.snapshot.process_count = 0;
                    entry.snapshot.stale_kind = None;
                    entry.snapshot.stale_reason = None;
                    (entry.snapshot.clone(), true, old_active)
                } else {
                    (entry.snapshot.clone(), false, None)
                }
            } else {
                (ServiceRuntimeSnapshot::stopped(service_id), false, None)
            }
        };
        drop(old_active);

        if finalized {
            let svc_name = db.get_service(service_id).ok().flatten().map(|s| s.name);
            if let Some(ref name) = svc_name {
                let msg = if is_prebuild {
                    crate::tf!(
                        "■ 构建已手动停止「{name}」",
                        "■ Build stopped manually for \"{name}\""
                    )
                } else {
                    crate::tf!("■ 服务「{name}」已停止", "■ Service \"{name}\" stopped")
                };
                self.append_output(service_id, "system", msg, Some(run_id));
                db.record_activity(
                    "info",
                    "service",
                    &crate::tf!("停止服务「{name}」", "Stopped service \"{name}\""),
                );
            }
            self.flush_pending_logs();
            self.emit_status(&final_snap);
            self.emit("state-changed", json!({ "kind": "process_stopped" }));
        }
        Ok(final_snap)
    }

    pub async fn restart_service(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        service_id: &str,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        let _ = self.stop_service(db, service_id).await?;
        self.start_service(db, secrets, service_id).await
    }
}
