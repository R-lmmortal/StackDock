use std::sync::atomic::{AtomicI32, Ordering};
use tokio::process::{Child, Command};

pub struct ProcessTreeHandle {
    pgid: AtomicI32,
}

impl ProcessTreeHandle {
    pub fn create_and_assign(child: &Child) -> Result<Self, String> {
        let pid = child.id().unwrap_or(0) as i32;
        Ok(Self {
            pgid: AtomicI32::new(pid),
        })
    }

    pub fn request_graceful_stop(&self) -> bool {
        let pgid = self.pgid.load(Ordering::Acquire);
        pgid > 0 && unsafe { libc::killpg(pgid, libc::SIGTERM) == 0 }
    }

    pub fn is_tree_alive(&self) -> bool {
        let pgid = self.pgid.load(Ordering::Acquire);
        pgid > 0 && unsafe { libc::killpg(pgid, 0) == 0 }
    }

    pub fn list_pids(&self) -> Vec<u32> {
        let pgid = self.pgid.load(Ordering::Acquire);
        if pgid <= 0 {
            return Vec::new();
        }
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-o", "pid=", "-g", &pgid.to_string()])
            .output()
        {
            let pids: Vec<u32> = String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            if !pids.is_empty() {
                return pids;
            }
        }
        vec![pgid as u32]
    }

    pub fn sample_metrics(
        &self,
    ) -> (
        Option<f64>,
        u32,
        u64,
        Vec<crate::models::ServiceProcessDetail>,
    ) {
        let pgid = self.pgid.load(Ordering::Acquire);
        if pgid <= 0 {
            return (None, 0, 0, Vec::new());
        }
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-o", "pid=,rss=,comm=", "-g", &pgid.to_string()])
            .output()
        {
            let mut total_kb: u64 = 0;
            let mut details = Vec::new();
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let mut parts = line.split_whitespace();
                let Some(pid_s) = parts.next() else { continue };
                let Some(rss_s) = parts.next() else { continue };
                let name = parts.next().unwrap_or("proc").to_string();
                if let (Ok(pid), Ok(kb)) = (pid_s.parse::<u32>(), rss_s.parse::<u64>()) {
                    total_kb = total_kb.saturating_add(kb);
                    details.push(crate::models::ServiceProcessDetail {
                        pid,
                        name,
                        memory_mb: (kb as f64 / 1024.0 * 10.0).round() / 10.0,
                        is_root: pid == pgid as u32,
                    });
                }
            }
            if !details.is_empty() {
                let mb = (total_kb as f64 / 1024.0 * 10.0).round() / 10.0;
                let cnt = details.len() as u32;
                return (Some(mb), cnt, 0, details);
            }
        }
        (None, 0, 0, Vec::new())
    }

    pub fn terminate_tree(&self) {
        let pgid = self.pgid.swap(0, Ordering::AcqRel);
        if pgid > 0 {
            unsafe {
                libc::killpg(pgid, libc::SIGKILL);
            }
        }
    }
}

impl Drop for ProcessTreeHandle {
    fn drop(&mut self) {
        self.terminate_tree();
    }
}

pub fn build_shell_command(command_line: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command_line);
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    cmd
}
