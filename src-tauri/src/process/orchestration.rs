use super::*;
use crate::workflow::Workflow;

pub struct Batch<'a> {
    pub db: &'a Arc<Database>,
    pub secrets: &'a Arc<dyn SecretStore>,
    pub project: &'a str,
    pub subset: Option<&'a [String]>,
    pub wait: Option<bool>,
}

tokio::task_local! {
    pub(super) static BATCH_GENERATION:u64;
}

type Snapshots = Vec<ServiceRuntimeSnapshot>;
type Target = (String, String, Option<u16>, bool);
type Probe<'a> = (ServiceRuntimeSnapshot, &'a String, Option<u16>, bool);

impl ProcessManager {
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
        let project = batch.db.get_project(batch.project)?.ok_or_else(|| {
            AppError::NotFound(crate::i18n::tr("项目已删除", "Project was deleted").into())
        })?;
        let flow = Workflow::load(batch.db, batch.project)?;
        let ordered =
            batch.wait.unwrap_or(project.wait_for_port_ready) || !flow.requires.is_empty();
        let tiers = flow.tiers(batch.db.list_services(Some(batch.project))?, batch.subset)?;
        let mut results = vec![];
        for (index, tier) in tiers.iter().enumerate() {
            if !self.is_project_batch_current(batch.project, gen) {
                break;
            }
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
                self.emit("project-start-failed", json!(msg));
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
        let targets = tier
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    s.name.clone(),
                    s.expected_port,
                    flow.external.contains(&s.id),
                )
            })
            .collect::<Vec<_>>();
        let start = Instant::now();
        let outcome = self
            .wait_for_tier_ports_ready(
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

    async fn check_ports(&self, probes: &[Probe<'_>]) -> Option<TierWaitOutcome> {
        let needs_ports = probes
            .iter()
            .any(|(s, _, expected, _)| expected.is_some() || !s.detected_ports.is_empty());
        let listeners = if needs_ports {
            crate::ports::listener_pids_by_port().ok()?
        } else {
            HashMap::new()
        };
        let managed = self.all_managed_pids();
        for (snap, name, expected, external) in probes {
            if matches!(snap.status.as_str(), "stopping" | "stopped") {
                return Some(TierWaitOutcome::Cancelled);
            }
            snap.pid?;
            let Some(port) = expected.or_else(|| snap.detected_ports.first().copied()) else {
                continue;
            };
            let pids = listeners.get(&port)?;
            let own = pids
                .iter()
                .any(|pid| managed.get(pid) == Some(&snap.service_id));
            let outside = *external && pids.iter().all(|pid| !managed.contains_key(pid));
            if !own && !outside {
                return Some(TierWaitOutcome::Conflict(crate::tf!(
                    "{name} 端口 {port} 被其他进程占用",
                    "{name}: port {port} is already in use by another process"
                )));
            }
            if !is_local_tcp_port_open(port).await {
                return None;
            }
        }
        Some(TierWaitOutcome::Ready)
    }

    pub(super) async fn wait_for_tier_ports_ready(
        &self,
        project: &str,
        gen: u64,
        targets: &[Target],
        timeout: Duration,
    ) -> TierWaitOutcome {
        let mut deadline = Instant::now() + timeout;
        loop {
            if !self.is_project_batch_current(project, gen) {
                return TierWaitOutcome::Cancelled;
            }
            let probes = targets
                .iter()
                .map(|(id, name, port, external)| (self.get_snapshot(id), name, *port, *external))
                .collect::<Vec<_>>();
            if let Some((_, name, _, _)) = probes.iter().find(|(s, _, _, _)| s.status == "crashed")
            {
                return TierWaitOutcome::Failed((*name).clone());
            }
            if probes.iter().any(|(s, _, _, _)| s.is_prebuilding) {
                deadline = Instant::now() + timeout;
            } else if let Some(result) = self.check_ports(&probes).await {
                return result;
            } else if Instant::now() >= deadline {
                return TierWaitOutcome::TimedOut;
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
        TierWaitOutcome::TimedOut => Some(crate::tf!(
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
