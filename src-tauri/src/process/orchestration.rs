use super::*;
use crate::workflow::Workflow;

#[derive(Default)]
pub(super) struct ProjectBatch {
    pub generation: u64,
    pub progress: Option<LaunchProgress>,
}

#[derive(Clone, serde::Serialize, PartialEq, Eq)]
pub struct LaunchProgress {
    pub project_id: String,
    pub tier: usize,
    pub total: usize,
    pub services: Vec<String>,
    /// Ids of the services in later tiers, which have not been started yet.
    pub queued: Vec<String>,
    pub waiting: Option<String>,
}

pub struct Batch<'a> {
    pub db: &'a Arc<Database>,
    pub secrets: &'a Arc<dyn SecretStore>,
    pub project: &'a str,
    pub subset: Option<&'a [String]>,
    pub wait: Option<bool>,
    /// Background / tray launches have no waiting invoke caller, so they emit
    /// `project-start-failed`. Foreground commands return the error to the UI instead.
    pub emit_failure: bool,
}

tokio::task_local! {
    pub(super) static BATCH_GENERATION:u64;
}

type Snapshots = Vec<ServiceRuntimeSnapshot>;
#[cfg(test)]
type Target = (String, String, Option<u16>, bool);

pub(super) struct TierTarget {
    pub service_id: String,
    pub service_name: String,
    pub expected_port: Option<u16>,
    pub allow_external: bool,
    pub http_path: Option<String>,
    pub log_regex: Option<Regex>,
}

#[derive(Default)]
struct TargetProbeState {
    run_id: Option<u64>,
    log_matched: bool,
    log_cursor: u64,
}

impl ProcessManager {
    pub fn launch_progress(&self) -> Vec<LaunchProgress> {
        self.project_batch_gen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .filter_map(|b| b.progress.clone())
            .collect()
    }

    fn update_progress(
        &self,
        project: &str,
        gen: u64,
        update: impl FnOnce(&mut Option<LaunchProgress>),
    ) {
        let mut batches = self
            .project_batch_gen
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let Some(batch) = batches.get_mut(project).filter(|b| b.generation == gen) else {
            return;
        };
        let old = batch.progress.clone();
        update(&mut batch.progress);
        if old != batch.progress {
            drop(batches);
            self.emit("launch-progress", Value::Null);
        }
    }

    pub async fn start_project(
        self: &Arc<Self>,
        db: &Arc<Database>,
        secrets: &Arc<dyn SecretStore>,
        project: &str,
        wait: Option<bool>,
    ) -> AppResult<Snapshots> {
        self.start_batch(Batch {
            db,
            secrets,
            project,
            subset: None,
            wait,
            emit_failure: false,
        })
        .await
    }

    pub async fn start_batch(self: &Arc<Self>, batch: Batch<'_>) -> AppResult<Snapshots> {
        let gen = self.bump_project_batch_gen(batch.project);
        self.start_reserved(batch, gen).await
    }

    pub(crate) async fn start_reserved(
        self: &Arc<Self>,
        batch: Batch<'_>,
        gen: u64,
    ) -> AppResult<Snapshots> {
        if !self.is_project_batch_current(batch.project, gen) {
            return Ok(vec![]);
        }
        let project_id = batch.project;
        let emit_failure = batch.emit_failure;
        let result = self.run_reserved(batch, gen).await;
        self.update_progress(project_id, gen, |p| *p = None);
        if emit_failure {
            if let Err(err) = &result {
                if self.is_project_batch_current(project_id, gen) {
                    self.emit("project-start-failed", json!(err.to_string()));
                }
            }
        }
        result
    }

    async fn run_reserved(self: &Arc<Self>, batch: Batch<'_>, gen: u64) -> AppResult<Snapshots> {
        let project = batch.db.get_project(batch.project)?.ok_or_else(|| {
            AppError::NotFound(crate::i18n::tr("项目已删除", "Project was deleted").into())
        })?;
        let flow = Workflow::load(batch.db, batch.project)?;
        let ordered = flow.wait_between_tiers(batch.wait.unwrap_or(project.wait_for_port_ready));
        let tiers = flow.tiers(batch.db.list_services(Some(batch.project))?, batch.subset)?;
        let mut results = vec![];
        for (index, tier) in tiers.iter().enumerate() {
            if !self.is_project_batch_current(batch.project, gen) {
                break;
            }
            self.update_progress(batch.project, gen, |p| {
                *p = Some(LaunchProgress {
                    project_id: batch.project.into(),
                    tier: index + 1,
                    total: tiers.len(),
                    services: tier.iter().map(|svc| svc.name.clone()).collect(),
                    queued: tiers[index + 1..]
                        .iter()
                        .flatten()
                        .map(|svc| svc.id.clone())
                        .collect(),
                    waiting: None,
                })
            });
            let step = self.launch_tier(&batch, tier, gen).await;
            let outcome = match step {
                Err(err) => TierWaitOutcome::Failed(err.to_string()),
                Ok(current) => {
                    results.extend(current);
                    if !ordered || index + 1 == tiers.len() {
                        continue;
                    }
                    self.wait_tier(&batch, tier, gen, &flow).await
                }
            };
            if outcome == TierWaitOutcome::Cancelled
                || !self.is_project_batch_current(batch.project, gen)
            {
                break;
            }
            if let Some(reason) = failure(outcome) {
                let msg = crate::tf!(
                    "「{}」{reason}，已中止本次批量启动",
                    "\"{}\": {reason}; batch launch aborted",
                    project.name
                );
                for svc in tiers[index + 1..].iter().flatten() {
                    self.append_log_line(&svc.id, "system", format!("✖ {msg}"));
                }
                batch.db.record_activity("error", "project", &msg);
                return Err(AppError::BadRequest(msg));
            }
        }
        Ok(results)
    }

    async fn launch_tier(
        self: &Arc<Self>,
        batch: &Batch<'_>,
        tier: &[Service],
        gen: u64,
    ) -> AppResult<Snapshots> {
        let mut tasks = tokio::task::JoinSet::new();
        for svc in tier {
            let pm = self.clone();
            let (db, secrets) = (batch.db.clone(), batch.secrets.clone());
            let (id, project) = (svc.id.clone(), svc.project_id.clone());
            tasks.spawn(async move {
                let snap = pm.get_snapshot(&id);
                if matches!(snap.status.as_str(), "running" | "starting")
                    || !pm.is_project_batch_current(&project, gen)
                {
                    return Ok(snap);
                }
                let result = BATCH_GENERATION
                    .scope(gen, pm.start_single(&db, &secrets, &id))
                    .await;
                if let Err(e) = &result {
                    if !pm.is_project_batch_current(&project, gen) {
                        return Ok(snap);
                    }
                    pm.append_log_line(
                        &id,
                        "system",
                        crate::tf!("✖ 启动失败：{e}", "✖ Launch failed: {e}"),
                    );
                }
                result
            });
        }
        collect(tasks).await
    }

    async fn wait_tier(
        &self,
        batch: &Batch<'_>,
        tier: &[Service],
        gen: u64,
        flow: &Workflow,
    ) -> TierWaitOutcome {
        let mut targets = Vec::with_capacity(tier.len());
        for s in tier {
            let probe = flow.probes.get(&s.id);
            let http_path = probe
                .map(|p| p.http_path.trim().to_string())
                .filter(|p| !p.is_empty());
            let log_regex = match probe.map(|p| p.compile_log_regex()).transpose() {
                Ok(re) => re.flatten(),
                Err(err) => return TierWaitOutcome::Failed(format!("{}: {err}", s.name)),
            };
            targets.push(TierTarget {
                service_id: s.id.clone(),
                service_name: s.name.clone(),
                expected_port: s.expected_port,
                allow_external: flow.external.contains(&s.id),
                http_path,
                log_regex,
            });
        }
        let start = Instant::now();
        let outcome = self
            .wait_for_tier_ready(
                batch.project,
                gen,
                &targets,
                Duration::from_secs(PORT_READY_TIMEOUT_SECS),
            )
            .await;
        if outcome == TierWaitOutcome::Ready {
            for svc in tier {
                self.append_log_line(
                    &svc.id,
                    "system",
                    crate::tf!(
                        "✓ 阶段就绪，等待耗时 {} ms",
                        "✓ Tier ready in {} ms",
                        start.elapsed().as_millis()
                    ),
                );
            }
        }
        outcome
    }

    // Read the process identity, snapshot and logs under one lock. A retry can
    // replace a service while a sibling in the same tier is still starting.
    fn sample_tier(
        &self,
        targets: &[TierTarget],
        states: &mut [TargetProbeState],
    ) -> Result<Snapshots, TierWaitOutcome> {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let mut snaps = Vec::with_capacity(targets.len());
        for (target, state) in targets.iter().zip(states) {
            let Some(entry) = entries.get(&target.service_id) else {
                return Err(TierWaitOutcome::Cancelled);
            };
            if entry.stop_requested || entry.snapshot.status == "stopping" {
                return Err(TierWaitOutcome::Cancelled);
            }
            match entry.snapshot.status.as_str() {
                "crashed" => return Err(TierWaitOutcome::Failed(target.service_name.clone())),
                "stopped" => {
                    return Err(TierWaitOutcome::Failed(crate::tf!(
                        "{} 在就绪前已退出",
                        "{} exited before becoming ready",
                        target.service_name
                    )))
                }
                _ => {}
            }
            snaps.push(entry.snapshot.clone());
            let Some(active) = entry.active.as_ref().filter(|a| !a.is_prebuild) else {
                // No service log is eligible during a build or retry backoff.
                *state = TargetProbeState::default();
                continue;
            };
            if state.run_id != Some(active.run_id) {
                *state = TargetProbeState {
                    run_id: Some(active.run_id),
                    log_matched: target.log_regex.is_none(),
                    log_cursor: active.start_seq,
                };
            }
            if let Some(re) = target.log_regex.as_ref().filter(|_| !state.log_matched) {
                let (matched, last_seen) = entry.logs.scan_pattern_since(state.log_cursor, re);
                state.log_matched = matched;
                state.log_cursor = last_seen.saturating_add(1);
            }
        }
        Ok(snaps)
    }

    async fn check_tier_ready(
        &self,
        targets: &[TierTarget],
        snaps: &[ServiceRuntimeSnapshot],
        states: &[TargetProbeState],
    ) -> Result<Option<TierWaitOutcome>, String> {
        let needs_ports = targets.iter().zip(snaps.iter()).any(|(t, s)| {
            t.expected_port.is_some() || !s.detected_ports.is_empty() || t.http_path.is_some()
        });
        let listeners = if needs_ports {
            match tokio::task::spawn_blocking(crate::ports::listener_pids_by_port).await {
                Ok(Ok(map)) => map,
                Ok(Err(_)) | Err(_) => return Err(String::new()),
            }
        } else {
            HashMap::new()
        };
        let managed = self.all_managed_pids();
        let mut first_pending: Option<String> = None;

        for ((target, snap), state) in targets.iter().zip(snaps.iter()).zip(states.iter()) {
            if snap.pid.is_none() {
                first_pending.get_or_insert_with(|| {
                    crate::tf!(
                        "{} 尚未创建进程",
                        "{}: waiting for process spawn",
                        target.service_name
                    )
                });
                continue;
            }

            let port = target
                .expected_port
                .or_else(|| snap.detected_ports.first().copied());
            if let Some(port) = port {
                let Some(pids) = listeners.get(&port) else {
                    first_pending.get_or_insert_with(|| {
                        crate::tf!(
                            "{} 端口 {port} 尚未监听",
                            "{}: port {port} is not listening yet",
                            target.service_name
                        )
                    });
                    continue;
                };
                let own = pids
                    .iter()
                    .any(|pid| managed.get(pid) == Some(&snap.service_id));
                let outside =
                    target.allow_external && pids.iter().all(|pid| !managed.contains_key(pid));
                if !own && !outside {
                    return Ok(Some(TierWaitOutcome::Conflict(crate::tf!(
                        "{} 端口 {port} 被其他进程占用",
                        "{}: port {port} is already in use by another process",
                        target.service_name
                    ))));
                }
                if !is_local_tcp_port_open(port).await {
                    first_pending.get_or_insert_with(|| {
                        crate::tf!(
                            "{} 端口 {port} 连接未就绪",
                            "{}: port {port} is not accepting connections yet",
                            target.service_name
                        )
                    });
                    continue;
                }
                if let Some(path) = target.http_path.as_deref() {
                    match probe_local_http(port, path).await {
                        Ok(code) if (200..=399).contains(&code) => {}
                        Ok(code) => {
                            first_pending.get_or_insert_with(|| {
                                crate::tf!(
                                    "{} HTTP {path} 返回 {code}",
                                    "{}: HTTP {path} returned {code}",
                                    target.service_name
                                )
                            });
                            continue;
                        }
                        Err(err) => {
                            first_pending.get_or_insert_with(|| {
                                crate::tf!(
                                    "{} HTTP {path} 探测未就绪（{err}）",
                                    "{}: HTTP {path} probe failed ({err})",
                                    target.service_name
                                )
                            });
                            continue;
                        }
                    }
                }
            } else if let Some(path) = target.http_path.as_deref() {
                first_pending.get_or_insert_with(|| {
                    crate::tf!(
                        "{} 等待端口以执行 HTTP {path} 探测",
                        "{}: waiting for port to probe HTTP {path}",
                        target.service_name
                    )
                });
                continue;
            }

            if !state.log_matched {
                first_pending.get_or_insert_with(|| {
                    crate::tf!(
                        "{} 尚未匹配到就绪日志",
                        "{}: readiness log pattern not matched yet",
                        target.service_name
                    )
                });
            }
        }

        if let Some(reason) = first_pending {
            return Err(reason);
        }
        // TCP/HTTP checks can span an exit or a restart. Re-sample on the
        // next iteration before accepting results from a superseded run.
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let current = targets.iter().zip(states).all(|(target, state)| {
            entries.get(&target.service_id).is_some_and(|entry| {
                !entry.stop_requested
                    && entry
                        .active
                        .as_ref()
                        .is_some_and(|active| Some(active.run_id) == state.run_id)
            })
        });
        Ok(current.then_some(TierWaitOutcome::Ready))
    }

    #[cfg(test)]
    pub(super) async fn wait_for_tier_ports_ready(
        &self,
        project: &str,
        gen: u64,
        targets: &[Target],
        timeout: Duration,
    ) -> TierWaitOutcome {
        let converted: Vec<TierTarget> = targets
            .iter()
            .map(|(id, name, port, external)| TierTarget {
                service_id: id.clone(),
                service_name: name.clone(),
                expected_port: *port,
                allow_external: *external,
                http_path: None,
                log_regex: None,
            })
            .collect();
        self.wait_for_tier_ready(project, gen, &converted, timeout)
            .await
    }

    pub(super) async fn wait_for_tier_ready(
        &self,
        project: &str,
        gen: u64,
        targets: &[TierTarget],
        timeout: Duration,
    ) -> TierWaitOutcome {
        let mut states: Vec<TargetProbeState> = targets
            .iter()
            .map(|_| TargetProbeState::default())
            .collect();
        let mut last_pending: Option<String> = None;
        let mut deadline = Instant::now() + timeout;

        loop {
            if !self.is_project_batch_current(project, gen) {
                return TierWaitOutcome::Cancelled;
            }
            let snaps = match self.sample_tier(targets, &mut states) {
                Ok(snaps) => snaps,
                Err(outcome) => return outcome,
            };
            if let Some((target, _)) = targets.iter().zip(&snaps).find(|(_, s)| s.is_prebuilding) {
                self.update_progress(project, gen, |p| {
                    if let Some(p) = p {
                        p.waiting = Some(crate::tf!(
                            "正在构建 {}",
                            "Building {}",
                            target.service_name
                        ));
                    }
                });
                last_pending = None;
                deadline = Instant::now() + timeout;
            } else {
                match self.check_tier_ready(targets, &snaps, &states).await {
                    Ok(Some(result)) => return result,
                    Ok(None) => {}
                    Err(reason) => {
                        if !reason.is_empty() && last_pending.as_ref() != Some(&reason) {
                            self.update_progress(project, gen, |p| {
                                if let Some(p) = p {
                                    p.waiting = Some(reason.clone());
                                }
                            });
                            last_pending = Some(reason);
                        }
                    }
                }
                if Instant::now() >= deadline {
                    return TierWaitOutcome::TimedOut(last_pending);
                }
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
    }

    pub async fn stop_project(
        self: &Arc<Self>,
        db: &Arc<Database>,
        project: &str,
    ) -> AppResult<Snapshots> {
        self.stop_subset(db, project, None).await
    }

    pub async fn stop_subset(
        self: &Arc<Self>,
        db: &Arc<Database>,
        project: &str,
        subset: Option<&[String]>,
    ) -> AppResult<Snapshots> {
        self.bump_project_batch_gen(project);
        let flow = Workflow::load(db, project)?;
        let tiers = flow.tiers(db.list_services(Some(project))?, subset)?;
        let mut out = vec![];
        for tier in tiers.into_iter().rev() {
            let mut tasks = tokio::task::JoinSet::new();
            for svc in tier {
                let (pm, db) = (self.clone(), db.clone());
                tasks.spawn(async move { pm.stop_service(&db, &svc.id).await });
            }
            out.extend(collect(tasks).await?);
        }
        Ok(out)
    }
}

fn failure(outcome: TierWaitOutcome) -> Option<String> {
    match outcome {
        TierWaitOutcome::TimedOut(Some(detail)) => Some(crate::tf!(
            "等待就绪超时（{PORT_READY_TIMEOUT_SECS}s）：{detail}",
            "timed out waiting for readiness ({PORT_READY_TIMEOUT_SECS}s): {detail}"
        )),
        TierWaitOutcome::TimedOut(None) => Some(crate::tf!(
            "等待端口超时（{PORT_READY_TIMEOUT_SECS}s）",
            "timed out waiting for port ({PORT_READY_TIMEOUT_SECS}s)"
        )),
        TierWaitOutcome::Conflict(msg) => Some(msg),
        TierWaitOutcome::Failed(msg) => Some(crate::tf!(
            "服务启动失败：{msg}",
            "service failed to start: {msg}"
        )),
        _ => None,
    }
}

async fn collect(
    mut tasks: tokio::task::JoinSet<AppResult<ServiceRuntimeSnapshot>>,
) -> AppResult<Snapshots> {
    let mut results = vec![];
    while let Some(next) = tasks.join_next().await {
        results.push(next.unwrap_or_else(|err| Err(AppError::Internal(err.to_string()))));
    }
    results.into_iter().collect()
}
