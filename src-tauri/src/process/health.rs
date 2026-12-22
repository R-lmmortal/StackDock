use super::*;
use crate::models::HealthSample;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthConfig {
    pub enabled: bool,
    pub interval_secs: u64,
    pub timeout_ms: u64,
    pub threshold: u32,
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 15,
            timeout_ms: 2000,
            threshold: 3,
        }
    }
}

impl HealthConfig {
    pub fn valid(self) -> bool {
        (5..=300).contains(&self.interval_secs)
            && (200..=5000).contains(&self.timeout_ms)
            && (1..=10).contains(&self.threshold)
    }
}

// Keep the target tied to the launched configuration, like the process environment.
#[derive(Clone)]
pub(super) struct Probe {
    pub(super) port: Option<u16>,
    path: Option<String>,
    external: bool,
}

impl Probe {
    pub(super) fn new(service: &Service, flow: &crate::workflow::Workflow) -> Self {
        Self {
            port: service.expected_port,
            path: flow
                .probes
                .get(&service.id)
                .map(|p| p.http_path.trim().to_owned())
                .filter(|p| !p.is_empty()),
            external: flow.external.contains(&service.id),
        }
    }

    /// Whether the listeners of a port count as the service `id`: its own processes or, when
    /// allowed, only processes outside every managed service.
    pub(super) fn accepts(&self, id: &str, pids: &[u32], managed: &HashMap<u32, String>) -> bool {
        pids.iter()
            .any(|pid| managed.get(pid).is_some_and(|owner| owner == id))
            || (self.external && pids.iter().all(|pid| !managed.contains_key(pid)))
    }
}

struct Target {
    id: String,
    run: u64,
    port: u16,
    probe: Probe,
}

impl Target {
    async fn check(&self, owned: bool, timeout: Duration) -> HealthSample {
        let start = Instant::now();
        let mut code = None;
        let reason = if !owned {
            Some("listener")
        } else {
            let request = async {
                if let Some(path) = &self.probe.path {
                    match probe_http_with_timeout(self.port, path, timeout).await {
                        Ok(status) => {
                            code = Some(status);
                            (!(200..400).contains(&status)).then_some("http")
                        }
                        Err(_) => Some("connection"),
                    }
                } else {
                    (!local_tcp_with_timeout(self.port, timeout).await).then_some("connection")
                }
            };
            tokio::time::timeout(timeout, request)
                .await
                .unwrap_or(Some("timeout"))
        };
        HealthSample {
            port: self.port,
            http: self.probe.path.is_some(),
            code,
            latency_ms: start.elapsed().as_millis() as u64,
            failures: 0,
            unhealthy: false,
            reason: reason.map(String::from),
            checked_at: utc_now_iso(),
        }
    }
}

impl HealthSample {
    fn record(&mut self, prev: Option<&Self>, threshold: u32) -> bool {
        let prev = prev.filter(|p| p.port == self.port);
        if self.reason.is_some() {
            self.failures = prev.map_or(0, |p| p.failures).saturating_add(1);
        }
        self.unhealthy = self.failures >= threshold;
        self.unhealthy && !prev.is_some_and(|p| p.unhealthy)
    }
}

const MAX_HEALTH_SAMPLES: usize = 60;

impl ServiceRuntimeEntry {
    fn record_health(&mut self, mut sample: HealthSample, threshold: u32) -> bool {
        let alert = sample.record(self.snapshot.health.as_ref(), threshold);
        if self.health_history.len() == MAX_HEALTH_SAMPLES {
            self.health_history.pop_front();
        }
        self.health_history.push_back(sample.clone());
        self.snapshot.health = Some(sample);
        alert
    }
}

impl ProcessManager {
    pub fn health_config(&self) -> HealthConfig {
        *self.health.borrow()
    }

    pub(crate) fn configure_health(&self, cfg: HealthConfig) {
        self.health.send_if_modified(|old| {
            let changed = *old != cfg;
            *old = cfg;
            changed
        });
    }

    pub(crate) async fn monitor_health(self: Arc<Self>) {
        let mut rx = self.health.subscribe();
        loop {
            let config = *rx.borrow_and_update();
            if !config.enabled {
                self.clear_health();
                if rx.changed().await.is_err() {
                    return;
                }
                continue;
            }
            // A settings change cancels even a slow probe and its queued siblings.
            tokio::select! {
                _ = rx.changed() => (),
                _ = async {
                    let next = tokio::time::sleep(Duration::from_secs(config.interval_secs));
                    self.health_round(config).await;
                    next.await;
                } => (),
            }
        }
    }

    fn clear_health(&self) {
        let changed: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values_mut()
            .filter_map(|entry| {
                entry.health_history.clear();
                entry.snapshot.health.take().map(|_| entry.snapshot.clone())
            })
            .collect();
        for snap in changed {
            self.emit_status(&snap);
        }
    }

    pub(super) async fn health_round(self: &Arc<Self>, config: HealthConfig) {
        let targets: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter_map(|(id, entry)| {
                let active = entry.active.as_ref()?;
                if active.is_prebuild || entry.snapshot.status == "stopping" {
                    return None;
                }
                let port = active
                    .probe
                    .port
                    .or_else(|| entry.snapshot.detected_ports.first().copied())
                    .or_else(|| entry.snapshot.health.as_ref().map(|h| h.port))?;
                Some(Target {
                    id: id.clone(),
                    run: active.run_id,
                    port,
                    probe: active.probe.clone(),
                })
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let pm = self.clone();
        let Ok(Ok((listeners, managed))) = tokio::task::spawn_blocking(move || {
            crate::ports::listener_pids_by_port()
                .map(|listeners| (listeners, pm.all_managed_pids()))
        })
        .await
        else {
            return;
        };

        let mut tasks = tokio::task::JoinSet::new();
        let mut pending = targets.into_iter();
        loop {
            while tasks.len() < 8 {
                let Some(target) = pending.next() else { break };
                let owned = listeners
                    .get(&target.port)
                    .is_some_and(|pids| target.probe.accepts(&target.id, pids, &managed));
                tasks.spawn(async move {
                    let sample = target
                        .check(owned, Duration::from_millis(config.timeout_ms))
                        .await;
                    (target, sample)
                });
            }
            let Some(result) = tasks.join_next().await else {
                break;
            };
            let Ok((target, sample)) = result else {
                continue;
            };
            let (snap, alert) = {
                let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
                let Some(entry) = entries.get_mut(&target.id) else {
                    continue;
                };
                if entry.active.as_ref().map(|a| a.run_id) != Some(target.run)
                    || entry.snapshot.status == "stopping"
                    || self.health_config() != config
                {
                    continue;
                }
                let alert = entry.record_health(sample, config.threshold);
                (entry.snapshot.clone(), alert)
            };
            self.emit_status(&snap);
            if alert {
                self.emit("service-unhealthy", json!(target.id));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tcp_ownership_timeout_and_recovery() {
        let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let mut t = Target {
            id: "id".into(),
            run: 1,
            port,
            probe: Probe {
                port: Some(port),
                path: None,
                external: false,
            },
        };
        let timeout = Duration::from_millis(100);
        assert_eq!(
            t.check(false, timeout).await.reason.as_deref(),
            Some("listener")
        );
        let mut ok = t.check(true, timeout).await;
        assert!(ok.reason.is_none());
        t.probe.path = Some("/ready".into());
        let mut slow = t.check(true, timeout).await;
        assert_eq!(slow.reason.as_deref(), Some("timeout"));
        assert!(slow.record(None, 1));
        assert!(!ok.record(Some(&slow), 1));
        assert!(slow.record(Some(&ok), 1));
    }

    #[test]
    fn bounded_history_is_cleared_when_disabled() {
        let pm = ProcessManager::new(500, PathBuf::new());
        let mut entry = ServiceRuntimeEntry::empty("a", 500);
        for n in 0..=MAX_HEALTH_SAMPLES {
            entry.record_health(
                HealthSample {
                    port: 8080,
                    http: false,
                    code: None,
                    latency_ms: n as u64,
                    failures: 0,
                    unhealthy: false,
                    reason: None,
                    checked_at: utc_now_iso(),
                },
                3,
            );
        }
        assert_eq!(entry.health_history.len(), MAX_HEALTH_SAMPLES);
        assert_eq!(entry.health_history.front().unwrap().latency_ms, 1);
        pm.entries.lock().unwrap().insert("a".into(), entry);
        pm.clear_health();
        let entries = pm.entries.lock().unwrap();
        assert!(entries["a"].health_history.is_empty());
        assert!(entries["a"].snapshot.health.is_none());
    }

    #[test]
    fn settings_are_opt_in_and_bounded() {
        let mut config = HealthConfig::default();
        assert!(!config.enabled && config.valid());
        config.interval_secs = 0;
        assert!(!config.valid());
        config.interval_secs = 5;
        config.timeout_ms = 6000;
        assert!(!config.valid());
        config.timeout_ms = 500;
        config.threshold = 0;
        assert!(!config.valid());
    }
}
