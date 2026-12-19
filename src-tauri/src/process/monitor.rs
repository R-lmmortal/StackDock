use super::*;

impl ProcessManager {
    /// Collects live monitoring telemetry, process tree breakdown, port bindings,
    /// log level counts, and TCP loopback latency for a single service.
    pub fn get_service_monitor(
        &self,
        service_id: &str,
        service: Option<&Service>,
        all_services: &[Service],
    ) -> ServiceMonitorData {
        let (snapshot, history, health_history, active_handle, log_stats, cached_procs) = {
            let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(entry) = entries.get(service_id) {
                let stats = entry.logs.stats.clone();
                (
                    entry.snapshot.clone(),
                    entry.telemetry.iter().cloned().collect::<Vec<_>>(),
                    entry.health_history.iter().cloned().collect(),
                    entry.active.as_ref().map(|a| Arc::clone(&a.handle)),
                    stats,
                    entry.last_processes.clone(),
                )
            } else {
                (
                    ServiceRuntimeSnapshot::stopped(service_id),
                    Vec::new(),
                    Vec::new(),
                    None,
                    ServiceLogStats::default(),
                    Vec::new(),
                )
            }
        };

        let processes = if let Some(handle) = active_handle {
            let (_, _, _, fresh) = handle.sample_metrics();
            if fresh.is_empty() {
                cached_procs
            } else {
                fresh
            }
        } else {
            Vec::new()
        };

        let managed_pids = self.all_managed_pids();
        let expected_port = service.and_then(|s| s.expected_port);
        let probe_port = expected_port.or_else(|| snapshot.detected_ports.first().copied());

        let ports: Vec<PortEntry> = crate::ports::scan_listening_ports(all_services, &managed_pids)
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.managed_service_id.as_deref() == Some(service_id)
                    || expected_port.map(|ep| ep == p.port).unwrap_or(false)
                    || snapshot.detected_ports.contains(&p.port)
            })
            .collect();

        let tcp_latency_ms = probe_port.and_then(|port| {
            let addrs = [
                SocketAddr::from(([127, 0, 0, 1], port)),
                SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], port)),
            ];
            for addr in addrs {
                let t0 = Instant::now();
                if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(160)).is_ok() {
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    return Some((ms * 10.0).round() / 10.0);
                }
            }
            None
        });

        let peak_memory_mb = history
            .iter()
            .map(|h| h.memory_mb)
            .filter(|v| *v > 0.0)
            .reduce(f64::max)
            .or(snapshot.memory_mb);
        let avg_memory_mb = {
            let vals: Vec<f64> = history
                .iter()
                .map(|h| h.memory_mb)
                .filter(|v| *v > 0.0)
                .collect();
            if vals.is_empty() {
                snapshot.memory_mb
            } else {
                let avg = vals.iter().sum::<f64>() / vals.len() as f64;
                Some((avg * 10.0).round() / 10.0)
            }
        };
        let peak_cpu_percent = history
            .iter()
            .map(|h| h.cpu_percent)
            .reduce(f64::max)
            .or(snapshot.cpu_percent);

        ServiceMonitorData {
            service_id: service_id.to_string(),
            snapshot,
            history,
            health_history,
            processes,
            ports,
            log_stats,
            peak_memory_mb,
            avg_memory_mb,
            peak_cpu_percent,
            tcp_latency_ms,
        }
    }

    pub fn export_service_logs(
        &self,
        service_id: &str,
        target_path: &Path,
        strip_ansi_codes: bool,
    ) -> AppResult<usize> {
        let entries = self.get_logs(service_id, None);
        let content = format_logs_for_export(&entries, strip_ansi_codes);
        if let Some(parent) = target_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    AppError::Internal(crate::tf!(
                        "创建导出目录失败：{e}",
                        "Failed to create export directory: {e}"
                    ))
                })?;
            }
        }
        fs::write(target_path, content.as_bytes()).map_err(|e| {
            AppError::Internal(crate::tf!(
                "写入日志文件失败：{e}",
                "Failed to write log file: {e}"
            ))
        })?;
        Ok(entries.len())
    }

    pub fn get_logs(&self, service_id: &str, limit: Option<usize>) -> Vec<LogEntry> {
        let entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        match entries.get(service_id) {
            Some(e) => e.logs.tail(limit.unwrap_or(usize::MAX)),
            None => Vec::new(),
        }
    }
}
