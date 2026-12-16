use super::*;

impl ProcessManager {
    /// Samples RSS memory (MB), CPU % across every running managed process tree, per-PID details,
    /// and performs lightweight mtime staleness checks (JAR / deps / sibling module source changes).
    pub fn sample_all_memory(&self, db: Option<&Database>) -> Vec<ServiceMetricPoint> {
        let active_handles: Vec<(String, Arc<ProcessTreeHandle>, SystemTime, bool, u64)> = {
            let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            entries
                .iter()
                .filter_map(|(sid, entry)| {
                    if matches!(entry.snapshot.status.as_str(), "running" | "starting") {
                        entry.active.as_ref().map(|a| {
                            (
                                sid.clone(),
                                Arc::clone(&a.handle),
                                a.started_at_sys,
                                a.is_prebuild,
                                a.run_id,
                            )
                        })
                    } else {
                        None
                    }
                })
                .collect()
        };

        if active_handles.is_empty() {
            return Vec::new();
        }
        self.refresh_detected_endpoints();

        let services_by_id: HashMap<String, Service> = db
            .and_then(|d| d.list_services(None).ok())
            .map(|list| list.into_iter().map(|s| (s.id.clone(), s)).collect())
            .unwrap_or_default();

        let num_cpus = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0)
            .max(1.0);
        let now_inst = Instant::now();
        let now_iso = utc_now_iso();

        struct RawSample {
            run_id: u64,
            sid: String,
            memory_mb: Option<f64>,
            process_count: u32,
            cpu_100ns: u64,
            details: Vec<ServiceProcessDetail>,
            stale_kind: Option<String>,
            stale_reason: Option<String>,
        }

        let mut cache = self.changes.lock().unwrap_or_else(|e| e.into_inner());
        cache.retain_roots(&services_by_id);
        let mut samples = Vec::with_capacity(active_handles.len());
        for (sid, handle, started_at_sys, is_prebuild, run_id) in active_handles {
            let (memory_mb, process_count, cpu_100ns, details) = handle.sample_metrics();
            let (stale_kind, stale_reason) = if !is_prebuild {
                if let Some(svc) = services_by_id.get(&sid) {
                    match cache.check(svc, started_at_sys) {
                        Some((k, r)) => (Some(k.to_string()), Some(r)),
                        None => (None, None),
                    }
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };
            samples.push(RawSample {
                run_id,
                sid,
                memory_mb,
                process_count,
                cpu_100ns,
                details,
                stale_kind,
                stale_reason,
            });
        }

        drop(cache);
        let mut points = Vec::with_capacity(samples.len());
        {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            for s in samples {
                let Some(entry) = entries.get(&s.sid) else {
                    continue;
                };
                if entry.active.as_ref().map(|a| a.run_id) != Some(s.run_id) {
                    continue;
                }
                let stats = entry.logs.stats.clone();
                let mut cpu_percent: Option<f64> = None;
                if let Some(entry) = entries.get_mut(&s.sid) {
                    if entry.active.is_some() {
                        if let Some((prev_t, prev_cpu)) = entry.last_cpu_sample {
                            let elapsed_secs =
                                now_inst.saturating_duration_since(prev_t).as_secs_f64();
                            if elapsed_secs >= 0.25 && s.cpu_100ns >= prev_cpu {
                                let delta_100ns = (s.cpu_100ns - prev_cpu) as f64;
                                let pct = (delta_100ns / (elapsed_secs * 10_000_000.0 * num_cpus)
                                    * 100.0)
                                    .clamp(0.0, 100.0);
                                cpu_percent = Some((pct * 10.0).round() / 10.0);
                            } else {
                                cpu_percent = Some(0.0);
                            }
                        } else {
                            cpu_percent = Some(0.0);
                        }
                        entry.last_cpu_sample = Some((now_inst, s.cpu_100ns));
                        entry.last_processes = s.details;
                        entry.snapshot.memory_mb = s.memory_mb;
                        entry.snapshot.cpu_percent = cpu_percent;
                        entry.snapshot.process_count = s.process_count;
                        entry.snapshot.stale_kind = s.stale_kind.clone();
                        entry.snapshot.stale_reason = s.stale_reason.clone();

                        if entry.telemetry.len() >= MAX_TELEMETRY_POINTS {
                            entry.telemetry.pop_front();
                        }
                        entry.telemetry.push_back(ServiceTelemetryPoint {
                            ts: now_iso.clone(),
                            memory_mb: s.memory_mb.unwrap_or(0.0),
                            cpu_percent: cpu_percent.unwrap_or(0.0),
                            process_count: s.process_count,
                        });
                    }
                }
                points.push(ServiceMetricPoint {
                    log_stats: stats,
                    service_id: s.sid,
                    ts: now_iso.clone(),
                    memory_mb: s.memory_mb,
                    cpu_percent,
                    process_count: s.process_count,
                    stale_kind: s.stale_kind,
                    stale_reason: s.stale_reason,
                });
            }
        }

        if let Ok(v) = serde_json::to_value(&points) {
            self.emit("service-metrics", v);
        }

        points
    }
}
