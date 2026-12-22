use super::*;
pub(super) enum Source {
    Child(tokio::process::Child),
    #[cfg(target_os = "macos")]
    Host(tokio::task::JoinHandle<Option<i32>>),
}
pub(super) struct ExitMonitor {
    pub sid: String,
    pub sname: String,
    pub db_clone: Arc<Database>,
    pub step_lbl: &'static str,
    pub run_id: u64,
    pub is_prebuild: bool,
    pub prepared_at: Instant,
    pub child: Source,
    pub exit_tx: oneshot::Sender<Option<i32>>,
    pub chain_after: Option<ChainStartContext>,
    pub retry: Option<ChainStartContext>,
}
impl ExitMonitor {
    pub(super) fn watch(self, pm: Arc<ProcessManager>) {
        let Self {
            sid,
            sname,
            db_clone,
            step_lbl,
            run_id,
            is_prebuild,
            prepared_at,
            child,
            exit_tx,
            chain_after,
            retry,
        } = self;
        tokio::spawn(async move {
            let exit_code = match child {
                Source::Child(mut child) => child.wait().await.ok().and_then(|s| s.code()),
                #[cfg(target_os = "macos")]
                Source::Host(reader) => reader.await.ok().flatten(),
            };
            let _ = exit_tx.send(exit_code);
            let mut chain_after = chain_after.filter(|_| exit_code == Some(0));

            let (final_snap, old_active) = {
                let mut entries = pm.entries.lock().unwrap_or_else(|p| p.into_inner());
                let Some(entry) = entries.get_mut(&sid) else {
                    return;
                };
                let is_current = entry
                    .active
                    .as_ref()
                    .map(|a| a.run_id == run_id)
                    .unwrap_or(false);
                if !is_current {
                    return;
                }
                let was_stopping = entry.snapshot.status == "stopping";
                if was_stopping {
                    // `stop_service` owns waiting for child processes to finish cleanup and
                    // finalizing `active` / `stopped` status so nothing can respawn prematurely.
                    entry.snapshot.exit_code = exit_code;
                    return;
                }
                if exit_code != Some(0) && entry.retries_left > 0 && retry.is_some() {
                    entry.retries_left -= 1;
                    chain_after = retry;
                }
                let continues = chain_after.is_some();
                let old_active = entry.active.take();
                entry.snapshot.health = None;
                entry.last_cpu_sample = None;
                entry.last_processes.clear();
                entry.snapshot.pid = None;
                entry.snapshot.exit_code = exit_code;
                entry.handoff = continues.then_some(run_id);
                entry.snapshot.is_prebuilding = continues && is_prebuild;
                entry.snapshot.memory_mb = None;
                entry.snapshot.cpu_percent = None;
                entry.snapshot.process_count = 0;
                entry.snapshot.stale_kind = None;
                entry.snapshot.stale_reason = None;
                entry.snapshot.status = if continues {
                    // Stay "building" until the main service is spawned just below, so nobody
                    // observes a stopped service in between.
                    "starting".into()
                } else if exit_code == Some(0) {
                    "stopped".into()
                } else {
                    "crashed".into()
                };
                (Some((entry.snapshot.clone(), was_stopping)), old_active)
            };
            drop(old_active);

            if let Some((snap, was_stopping)) = final_snap {
                // Chain stage 2: if stage-1 build succeeded and wasn't cancelled, launch main service!
                if !was_stopping {
                    if let Some(chain) = chain_after {
                        let msg = if is_prebuild {
                            crate::tf!(
                                "✓ {step_lbl}成功 (exit=0)，耗时 {} ms，正在启动主服务「{sname}」...",
                                "✓ {step_lbl} succeeded (exit=0) in {} ms, starting \"{sname}\"...",
                                prepared_at.elapsed().as_millis()
                            )
                        } else {
                            crate::tf!(
                                "✖ 服务异常退出 ({exit_code:?})，即将自动重试「{sname}」",
                                "✖ Service crashed ({exit_code:?}), retrying \"{sname}\"..."
                            )
                        };
                        pm.append_output(&sid, "system", msg, Some(run_id));
                        pm.flush_pending_logs();
                        if !is_prebuild {
                            pm.emit_status(&snap);
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        }
                        if pm.check_launch(&chain.service, Some(run_id)).is_err() {
                            return;
                        }
                        if let Err(err) =
                            pm.spawn_internal(chain, LaunchStep::Resume(run_id), &db_clone)
                        {
                            pm.append_output(
                                &sid,
                                "system",
                                crate::tf!(
                                    "✖ 启动主服务失败：{err}",
                                    "✖ Failed to start service: {err}"
                                ),
                                Some(run_id),
                            );
                            pm.flush_pending_logs();
                            let failed = {
                                let mut entries =
                                    pm.entries.lock().unwrap_or_else(|p| p.into_inner());
                                entries
                                    .get_mut(&sid)
                                    .filter(|e| e.handoff == Some(run_id))
                                    .map(|e| {
                                        e.handoff = None;
                                        e.snapshot.status = "crashed".into();
                                        e.snapshot.is_prebuilding = false;
                                        e.snapshot.clone()
                                    })
                            };
                            if let Some(failed) = failed {
                                pm.emit_status(&failed);
                                pm.emit("state-changed", json!({ "kind": "process_exited" }));
                            }
                        }
                        return;
                    }
                }

                let msg = if is_prebuild {
                    if exit_code == Some(0) {
                        crate::tf!(
                            "✓ {step_lbl}完成「{sname}」(exit=0)",
                            "✓ {step_lbl} completed for \"{sname}\" (exit=0)"
                        )
                    } else if was_stopping {
                        crate::tf!(
                            "■ {step_lbl}已手动停止「{sname}」",
                            "■ {step_lbl} stopped manually for \"{sname}\""
                        )
                    } else {
                        let code_str = exit_code
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "killed".into());
                        crate::tf!(
                            "✖ {step_lbl}失败「{sname}」(exit={code_str})",
                            "✖ {step_lbl} failed for \"{sname}\" (exit={code_str})"
                        )
                    }
                } else if was_stopping {
                    crate::tf!("■ 服务「{sname}」已停止", "■ Service \"{sname}\" stopped")
                } else if exit_code == Some(0) {
                    crate::tf!(
                        "■ 服务「{sname}」正常退出 (exit=0)",
                        "■ Service \"{sname}\" exited cleanly (exit=0)"
                    )
                } else {
                    let code_str = exit_code
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "signal".into());
                    crate::tf!(
                        "✖ 服务「{sname}」异常退出 (exit={code_str})",
                        "✖ Service \"{sname}\" crashed (exit={code_str})"
                    )
                };

                pm.append_output(&sid, "system", msg.clone(), Some(run_id));
                pm.flush_pending_logs();
                pm.emit_status(&snap);
                pm.emit("state-changed", json!({ "kind": "process_exited" }));

                let act_level = if snap.status == "crashed" {
                    "error"
                } else {
                    "info"
                };
                db_clone.record_activity(act_level, "service", &msg);
            }
        });
    }
}
