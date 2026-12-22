use super::*;

impl ProcessManager {
    /// Starts the single background 50ms log batch flusher once a Tokio runtime is active.
    pub fn ensure_flusher_running(self: &Arc<Self>) {
        if self
            .flusher_started
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let pm = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(LOG_FLUSH_INTERVAL_MS));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(pm) = pm.upgrade() else { break };
                pm.flush_pending_logs();
            }
        });
    }

    pub(super) fn append_log_line(&self, service_id: &str, stream: &str, text: String) {
        self.append_output(service_id, stream, text, None);
    }

    pub(super) fn append_output(
        &self,
        service_id: &str,
        stream: &str,
        text: String,
        run: Option<u64>,
    ) {
        if self.append_output_inner(service_id, stream, text, run) {
            self.refresh_detected_endpoints();
        }
    }

    /// Appends a child stdout/stderr log line without blocking the Tokio async reader thread
    /// on OS port-table scans (`lsof` / IP Helper).
    pub(super) fn append_stream_output(
        self: &Arc<Self>,
        service_id: &str,
        stream: &str,
        text: String,
        run: Option<u64>,
    ) {
        if self.append_output_inner(service_id, stream, text, run) {
            self.schedule_endpoint_refresh();
        }
    }

    fn append_output_inner(
        &self,
        service_id: &str,
        stream: &str,
        text: String,
        run: Option<u64>,
    ) -> bool {
        let plain = strip_ansi(&text);
        // Loguru writes normal messages to stderr. Keep stream metadata but only
        // mark explicit warnings/errors in native console mode.
        let severity_stream = if stream == "stderr" && self.native_console.load(Ordering::Relaxed) {
            "stdout"
        } else {
            stream
        };
        let level = classify_log_level(severity_stream, &plain);
        let (found_urls, found_ports) = if stream != "system" {
            extract_urls_and_ports(&plain)
        } else {
            (Vec::new(), Vec::new())
        };

        let buf_cap = self.current_buffer_lines();
        let (updated_snapshot, new_endpoint) = {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            if run.is_some_and(|id| entries.get(service_id).map(|e| e.last_run) != Some(id)) {
                return false;
            }
            let entry = entries
                .entry(service_id.to_string())
                .or_insert_with(|| ServiceRuntimeEntry::empty(service_id, buf_cap));
            entry.logs.push(stream, level, text);

            let mut snap_changed = false;
            let mut new_endpoint = false;
            if entry.snapshot.status == "starting" && stream != "system" {
                entry.snapshot.status = "running".to_string();
                snap_changed = true;
            }
            // Port-less scripts run before their first line, so this is separate from the status.
            if stream != "system"
                && entry.snapshot.ready_at.is_none()
                && entry.snapshot.status == "running"
                && entry
                    .active
                    .as_ref()
                    .is_some_and(|a| !a.is_prebuild && a.probe.port.is_none())
            {
                entry.snapshot.ready_at = Some(utc_now_iso());
                snap_changed = true;
            }
            for port in found_ports {
                if entry.logged_endpoints.len() >= MAX_LOGGED_ENDPOINTS {
                    break;
                }
                if entry
                    .logged_endpoints
                    .iter()
                    .any(|(known, _)| *known == port)
                {
                    continue;
                }
                let marker = format!(":{port}");
                if let Some(url) = found_urls.iter().find(|u| {
                    u.split_once("://")
                        .and_then(|(_, rest)| rest.split('/').next())
                        .is_some_and(|host| host.ends_with(&marker))
                }) {
                    entry.logged_endpoints.push((port, url.clone()));
                    new_endpoint = true;
                }
            }
            let snap = if snap_changed {
                Some(entry.snapshot.clone())
            } else {
                None
            };
            (snap, new_endpoint)
        };

        if let Some(snap) = updated_snapshot {
            self.emit_status(&snap);
        }
        new_endpoint
    }

    fn schedule_endpoint_refresh(self: &Arc<Self>) {
        loop {
            match self.endpoint_refresh_state.load(Ordering::Acquire) {
                ENDPOINT_REFRESH_IDLE => {
                    if self
                        .endpoint_refresh_state
                        .compare_exchange(
                            ENDPOINT_REFRESH_IDLE,
                            ENDPOINT_REFRESH_RUNNING,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        if let Ok(handle) = tokio::runtime::Handle::try_current() {
                            let pm = Arc::clone(self);
                            handle.spawn_blocking(move || loop {
                                pm.refresh_detected_endpoints();
                                if pm
                                    .endpoint_refresh_state
                                    .compare_exchange(
                                        ENDPOINT_REFRESH_RUNNING,
                                        ENDPOINT_REFRESH_IDLE,
                                        Ordering::AcqRel,
                                        Ordering::Acquire,
                                    )
                                    .is_ok()
                                {
                                    break;
                                }
                                pm.endpoint_refresh_state
                                    .store(ENDPOINT_REFRESH_RUNNING, Ordering::Release);
                            });
                        } else {
                            self.endpoint_refresh_state
                                .store(ENDPOINT_REFRESH_IDLE, Ordering::Release);
                            self.refresh_detected_endpoints();
                        }
                        return;
                    }
                }
                ENDPOINT_REFRESH_RUNNING => {
                    if self
                        .endpoint_refresh_state
                        .compare_exchange(
                            ENDPOINT_REFRESH_RUNNING,
                            ENDPOINT_REFRESH_DIRTY,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        return;
                    }
                }
                _ => return,
            }
        }
    }

    /// Whether a recently started service is still expected to open its port. Bounded in time, so a
    /// wrong port does not keep the port table being polled while the window is closed.
    pub fn awaits_ready(&self) -> bool {
        const RECENT: Duration = Duration::from_secs(180);
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        entries.values().any(|e| {
            e.awaited_port().is_some()
                && e.active
                    .as_ref()
                    .is_some_and(|a| a.started_at_sys.elapsed().is_ok_and(|t| t < RECENT))
        })
    }

    /// Reports the logged ports a service really listens on. If none is held by its own processes
    /// (the server may run elsewhere, e.g. in a container), a port held by a process that belongs
    /// to no managed service is accepted; one held by another managed service never is.
    /// Also records when a service starts listening on its expected port, which it may never log.
    pub fn refresh_detected_endpoints(&self) {
        let has_candidates = {
            let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            entries.values().any(|e| {
                e.active.is_some() && (!e.logged_endpoints.is_empty() || e.awaited_port().is_some())
            })
        };
        if !has_candidates {
            return;
        }
        let Ok(listeners) = crate::ports::listener_pids_by_port() else {
            return;
        };
        let managed = self.all_managed_pids();

        let mut changed = Vec::new();
        {
            let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            for (sid, entry) in entries.iter_mut() {
                if entry.active.is_none() {
                    continue;
                }
                let became_ready = entry.awaited_port().is_some_and(|(port, probe)| {
                    listeners
                        .get(&port)
                        .is_some_and(|pids| probe.accepts(sid, pids, &managed))
                });
                if became_ready {
                    entry.snapshot.ready_at = Some(utc_now_iso());
                }
                if entry.logged_endpoints.is_empty() {
                    if became_ready {
                        changed.push(entry.snapshot.clone());
                    }
                    continue;
                }
                let held_by = |wanted: Option<&String>| -> Vec<&(u16, String)> {
                    entry
                        .logged_endpoints
                        .iter()
                        .filter(|(port, _)| {
                            listeners.get(port).is_some_and(|pids| {
                                pids.iter().any(|pid| managed.get(pid) == wanted)
                            })
                        })
                        .collect()
                };
                let mut found = held_by(Some(sid));
                if found.is_empty() {
                    found = held_by(None);
                }
                let ports: Vec<u16> = found.iter().map(|(port, _)| *port).collect();
                let urls: Vec<String> = found.iter().map(|(_, url)| url.clone()).collect();
                if became_ready
                    || entry.snapshot.detected_ports != ports
                    || entry.snapshot.detected_urls != urls
                {
                    entry.snapshot.detected_ports = ports;
                    entry.snapshot.detected_urls = urls;
                    changed.push(entry.snapshot.clone());
                }
            }
        }
        for snap in &changed {
            self.emit_status(snap);
        }
    }
}
