use super::*;

impl ProcessManager {
    pub(super) fn spawn_internal(
        self: &Arc<Self>,
        launch: ChainStartContext,
        step: LaunchStep,
        db: &Arc<Database>,
    ) -> AppResult<ServiceRuntimeSnapshot> {
        let handoff = match step {
            LaunchStep::Resume(id) => Some(id),
            _ => None,
        };
        let chain_after = matches!(&step, LaunchStep::Build(_, _, true)).then(|| launch.clone());
        let build_step = match step {
            LaunchStep::Build(cmd, label, _) => Some((cmd, label)),
            _ => None,
        };
        let is_prebuild = build_step.is_some();
        let service = &launch.service;
        let prepare_start = Instant::now();
        let mut effective = service.clone();
        let workflow = crate::workflow::Workflow::load(db, &service.project_id)?;
        workflow.apply(&mut effective)?;
        let service = &effective;
        let _guard = self.launch_gate.lock().unwrap_or_else(|p| p.into_inner());
        if orchestration::BATCH_GENERATION
            .try_with(|gen| !self.is_project_batch_current(&service.project_id, *gen))
            .unwrap_or(false)
        {
            return Err(AppError::BadRequest(
                crate::i18n::tr("批量启动已取消", "Batch launch cancelled").into(),
            ));
        }
        self.check_launch(service, handoff)?;

        let cmd_override = build_step.as_ref().map(|(c, _)| c.as_str());

        let prepared = prepare_service_launch(
            service,
            launch.project.as_ref(),
            &launch.toolchains,
            launch.secrets.as_ref(),
            launch.java_utf8,
            cmd_override,
            &self.support_dir,
        )?;

        let git_branch = crate::git::current_branch(&prepared.working_dir);

        // Left over from the previous run, it would start an outdated application.
        let launch_script = gradle_launch_script(&self.support_dir, &service.id);
        remove_gradle_launch_files(&launch_script)?;

        let mut cmd = platform::build_shell_command(&format!(
            "{}{}",
            prepared.shell_setup, prepared.command_line
        ));
        cmd.current_dir(&prepared.working_dir);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        for (k, v) in &prepared.env_overrides {
            cmd.env(k, v);
        }

        let buf_cap = self.current_buffer_lines();
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        if entries.get(&service.id).and_then(|e| e.handoff) != handoff {
            return Err(AppError::BadRequest(
                crate::i18n::tr("启动已取消", "Launch cancelled").into(),
            ));
        }
        if db.get_service(&service.id)?.is_none() {
            return Err(AppError::NotFound(
                crate::i18n::tr("服务已删除", "Service was deleted").into(),
            ));
        }
        let prepared_at = Instant::now();
        let mut child = cmd.spawn().map_err(|e| {
            AppError::Internal(crate::tf!(
                "启动服务「{}」失败（目录：{}）：{e}",
                "Failed to start \"{}\" (cwd: {}): {e}",
                service.name,
                prepared.working_dir.display()
            ))
        })?;

        let pid = child.id();
        let tree_handle = match ProcessTreeHandle::create_and_assign(&child) {
            Ok(h) => Arc::new(h),
            Err(err) => {
                let _ = child.start_kill();
                return Err(AppError::Internal(crate::tf!(
                    "绑定进程树失败，已中止启动：{err}",
                    "Failed to bind process tree, launch aborted: {err}"
                )));
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let run_id = self.next_run_id.fetch_add(1, Ordering::AcqRel);
        let (exit_tx, exit_rx) = oneshot::channel::<Option<i32>>();
        let started_at_sys = SystemTime::now();

        let snap = {
            let entry = entries
                .entry(service.id.clone())
                .or_insert_with(|| ServiceRuntimeEntry::empty(&service.id, buf_cap));
            entry.handoff = None;
            entry.last_run = run_id;
            entry.stop_requested = false;
            if handoff.is_none() {
                entry.retries_left = workflow
                    .retries
                    .get(&service.id)
                    .copied()
                    .unwrap_or(0)
                    .min(crate::workflow::MAX_RETRIES);
            }
            entry.telemetry.clear();
            entry.health_history.clear();
            entry.last_cpu_sample = None;
            entry.last_processes.clear();
            entry.logged_endpoints.clear();
            entry.snapshot = ServiceRuntimeSnapshot {
                health: None,
                service_id: service.id.clone(),
                // A silent worker may never write to either pipe. Workflow
                // readiness probes are evaluated separately by orchestration.
                status: if !is_prebuild
                    && pid.is_some()
                    && service.expected_port.is_none()
                    && matches!(service.kind.as_str(), "python" | "custom")
                {
                    "running"
                } else {
                    "starting"
                }
                .into(),
                pid,
                exit_code: None,
                started_at: Some(utc_now_iso()),
                ready_at: None,
                detected_urls: Vec::new(),
                detected_ports: Vec::new(),
                resolved_jdk: prepared.resolved_jdk_label.clone(),
                git_branch: git_branch.clone(),
                is_prebuilding: is_prebuild,
                memory_mb: None,
                cpu_percent: None,
                process_count: 1,
                stale_kind: None,
                stale_reason: None,
            };
            let start_seq = entry.logs.next_seq();
            entry.active = Some(RunningProcess {
                probe: health::Probe::new(service, &workflow),
                run_id,
                start_seq,
                handle: Arc::clone(&tree_handle),
                exit_rx: Mutex::new(Some(exit_rx)),
                stop_done: Mutex::new(None),
                started_at_sys,
                is_prebuild,
                gradle_launch_script: (service.kind == "java_gradle").then_some(launch_script),
            });
            entry.snapshot.clone()
        };

        drop(entries);
        drop(_guard);
        let retry = (!is_prebuild && workflow.retries.get(&service.id).is_some_and(|n| *n > 0))
            .then_some(launch);
        let action_label = build_step
            .as_ref()
            .map(|(_, lbl)| *lbl)
            .unwrap_or_else(|| crate::i18n::tr("启动", "Start"));
        let runtime_banner = prepared
            .resolved_jdk_label
            .as_ref()
            .map(|j| format!(" | JDK: {j}"))
            .or_else(|| prepared.runtime_label.as_ref().map(|r| format!(" | {r}")))
            .unwrap_or_default();
        let git_banner = git_branch
            .map(|b| format!(" | Git: {b}"))
            .unwrap_or_default();
        self.append_log_line(
            &service.id,
            "system",
            crate::tf!(
                "▶ {action_label}「{}」(PID: {}){runtime_banner}{git_banner}",
                "▶ {action_label} \"{}\" (PID: {}){runtime_banner}{git_banner}",
                service.name,
                pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())
            ),
        );
        self.append_log_line(
            &service.id,
            "system",
            format!(
                "  cwd: {} | cmd: {}",
                prepared.working_dir.display(),
                prepared.command_line
            ),
        );

        self.append_log_line(
            &service.id,
            "system",
            crate::tf!(
                "  环境准备 {} ms · 创建进程 {} ms",
                "  prepare {} ms · spawn {} ms",
                prepared_at.duration_since(prepare_start).as_millis(),
                prepared_at.elapsed().as_millis()
            ),
        );
        self.emit_status(&snap);
        self.emit("state-changed", json!({ "kind": "process_started" }));
        db.record_activity(
            "info",
            "service",
            &crate::tf!(
                "{action_label}「{}」{runtime_banner}",
                "{action_label} \"{}\"{runtime_banner}",
                service.name
            ),
        );

        // Spawn stdout reader
        if let Some(out) = stdout {
            let pm = Arc::clone(self);
            let sid = service.id.clone();
            tokio::spawn(async move {
                read_stream_lines(out, pm, (sid, "stdout", Some(run_id))).await;
            });
        }

        // Spawn stderr reader
        if let Some(err) = stderr {
            let pm = Arc::clone(self);
            let sid = service.id.clone();
            tokio::spawn(async move {
                read_stream_lines(err, pm, (sid, "stderr", Some(run_id))).await;
            });
        }

        exit::ExitMonitor {
            sid: service.id.clone(),
            sname: service.name.clone(),
            db_clone: db.clone(),
            step_lbl: action_label,
            run_id,
            is_prebuild,
            prepared_at,
            child,
            exit_tx,
            chain_after,
            retry,
        }
        .watch(self.clone());
        info!(service = %service.name, pid = ?pid, "started managed service");
        Ok(snap)
    }
}
