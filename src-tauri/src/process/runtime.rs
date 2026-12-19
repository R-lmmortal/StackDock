use super::*;
impl ProcessManager {
    pub fn get_snapshots(&self) -> Vec<ServiceRuntimeSnapshot> {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        entries.values().map(|e| e.snapshot.clone()).collect()
    }

    pub fn get_snapshot(&self, service_id: &str) -> ServiceRuntimeSnapshot {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        entries
            .get(service_id)
            .map(|e| e.snapshot.clone())
            .unwrap_or_else(|| ServiceRuntimeSnapshot::stopped(service_id))
    }

    pub fn running_and_crashed_counts(&self) -> (i64, i64) {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let mut running = 0i64;
        let mut crashed = 0i64;
        for e in entries.values() {
            match e.snapshot.status.as_str() {
                "running" | "starting" => running += 1,
                "crashed" => crashed += 1,
                _ => {}
            }
        }
        (running, crashed)
    }

    pub fn total_memory_mb(&self) -> f64 {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        let sum: f64 = entries
            .values()
            .filter(|e| matches!(e.snapshot.status.as_str(), "running" | "starting"))
            .filter_map(|e| e.snapshot.memory_mb)
            .sum();
        (sum * 10.0).round() / 10.0
    }

    /// Maps every live child/grandchild PID inside all managed Job Objects to its `service_id`.
    pub fn all_managed_pids(&self) -> HashMap<u32, String> {
        let active_handles: Vec<(String, Arc<ProcessTreeHandle>)> = {
            let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            entries
                .iter()
                .filter_map(|(sid, entry)| {
                    entry
                        .active
                        .as_ref()
                        .map(|a| (sid.clone(), Arc::clone(&a.handle)))
                })
                .collect()
        };

        let mut pid_map = HashMap::new();
        for (sid, handle) in active_handles {
            for pid in handle.list_pids() {
                pid_map.insert(pid, sid.clone());
            }
        }
        pid_map
    }

    pub fn active_started_at(&self, service_id: &str) -> Option<SystemTime> {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        entries
            .get(service_id)
            .and_then(|e| e.active.as_ref())
            .filter(|a| !a.is_prebuild)
            .map(|a| a.started_at_sys)
    }

    pub async fn stop_all(self: &Arc<Self>, db: &Arc<Database>) -> AppResult<()> {
        {
            let mut gens = self
                .project_batch_gen
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            for v in gens.values_mut() {
                v.generation = v.generation.wrapping_add(1);
                v.progress = None;
            }
        }
        self.emit("launch-progress", Value::Null);
        let active_ids: Vec<String> = {
            let _launch = self.launch_gate.lock().unwrap_or_else(|p| p.into_inner());
            let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            entries
                .iter()
                .filter(|(_, e)| e.active.is_some() || e.handoff.is_some())
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut set = tokio::task::JoinSet::new();
        for sid in active_ids {
            let pm = Arc::clone(self);
            let db_c = Arc::clone(db);
            set.spawn(async move {
                let _ = pm.stop_service(&db_c, &sid).await;
            });
        }
        while set.join_next().await.is_some() {}
        Ok(())
    }

    /// Synchronous immediate termination of every active Job Object / process group.
    /// Invoked during app exit, tray quit, and Drop so zero orphan `node.exe` / `java.exe` survive.
    pub fn stop_all_blocking(&self) {
        {
            let mut gens = self
                .project_batch_gen
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            gens.clear();
        }
        let handles: Vec<Arc<ProcessTreeHandle>> = {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            let mut out = Vec::new();
            for entry in entries.values_mut() {
                entry.handoff = None;
                if let Some(active) = entry.active.take() {
                    out.push(active.handle);
                }
                entry.last_cpu_sample = None;
                entry.last_processes.clear();
                entry.snapshot.health = None;
                entry.snapshot.status = "stopped".into();
                entry.snapshot.pid = None;
                entry.snapshot.is_prebuilding = false;
                entry.snapshot.memory_mb = None;
                entry.snapshot.cpu_percent = None;
                entry.snapshot.process_count = 0;
                entry.snapshot.stale_kind = None;
                entry.snapshot.stale_reason = None;
            }
            out
        };

        for handle in handles {
            handle.terminate_tree();
        }
    }
}
