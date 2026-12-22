use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::models::ServiceProcessDetail;
use tokio::process::{Child, Command};

#[cfg(target_os = "macos")]
mod darwin {
    use std::ffi::{c_int, c_void, CStr};
    use std::mem::{size_of, zeroed};
    use std::path::Path;
    use std::sync::OnceLock;

    use crate::models::ServiceProcessDetail;

    const PROC_PIDTASKINFO: c_int = 4;
    const PROC_PIDPATHINFO_MAXSIZE: u32 = 4096;

    #[repr(C)]
    struct ProcTaskInfo {
        pti_virtual_size: u64,
        pti_resident_size: u64,
        pti_total_user: u64,
        pti_total_system: u64,
        pti_threads_user: u64,
        pti_threads_system: u64,
        pti_policy: i32,
        pti_faults: i32,
        pti_pageins: i32,
        pti_cow_faults: i32,
        pti_messages_sent: i32,
        pti_messages_received: i32,
        pti_syscalls_mach: i32,
        pti_syscalls_unix: i32,
        pti_csw: i32,
        pti_threadnum: i32,
        pti_numrunning: i32,
        pti_priority: i32,
    }

    #[repr(C)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    extern "C" {
        fn proc_listpgrppids(pgrpid: libc::pid_t, buffer: *mut c_void, buffersize: c_int) -> c_int;
        fn proc_pidinfo(
            pid: c_int,
            flavor: c_int,
            arg: u64,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
        fn proc_name(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> c_int;
    }

    fn timebase() -> (u64, u64) {
        static TIMEBASE: OnceLock<(u64, u64)> = OnceLock::new();
        *TIMEBASE.get_or_init(|| unsafe {
            let mut info = MachTimebaseInfo { numer: 1, denom: 1 };
            if mach_timebase_info(&mut info) == 0 && info.denom > 0 {
                (info.numer as u64, info.denom as u64)
            } else {
                (1, 1)
            }
        })
    }

    /// Converts Mach absolute time ticks (from `proc_taskinfo`) into 100ns units matching
    /// `ProcessManager::sample_all_memory`'s CPU calculation.
    fn mach_ticks_to_100ns(ticks: u64) -> u64 {
        let (numer, denom) = timebase();
        let ns = (ticks as u128)
            .saturating_mul(numer as u128)
            .checked_div(denom as u128)
            .unwrap_or(0);
        (ns / 100).min(u64::MAX as u128) as u64
    }

    pub fn list_pgrp_pids(pgid: i32) -> Vec<u32> {
        if pgid <= 0 {
            return Vec::new();
        }
        unsafe {
            // Unlike `proc_listpids`, `proc_listpgrppids` returns a count of PIDs (not bytes).
            let count_hint = proc_listpgrppids(pgid, std::ptr::null_mut(), 0);
            if count_hint <= 0 {
                return Vec::new();
            }
            let capacity = (count_hint as usize).saturating_add(16);
            let mut buf = vec![0 as libc::pid_t; capacity];
            let filled_count = proc_listpgrppids(
                pgid,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * size_of::<libc::pid_t>()) as c_int,
            );
            if filled_count <= 0 {
                return Vec::new();
            }
            buf.truncate((filled_count as usize).min(buf.len()));
            let mut pids: Vec<u32> = buf
                .into_iter()
                .filter_map(|p| u32::try_from(p).ok().filter(|&v| v > 0))
                .collect();
            pids.sort_unstable();
            pids.dedup();
            pids
        }
    }

    fn query_process_basename(pid: u32) -> String {
        unsafe {
            let mut path_buf = vec![0u8; PROC_PIDPATHINFO_MAXSIZE as usize];
            let len = proc_pidpath(
                pid as c_int,
                path_buf.as_mut_ptr() as *mut c_void,
                PROC_PIDPATHINFO_MAXSIZE,
            );
            if len > 0 {
                let slice = &path_buf[..(len as usize).min(path_buf.len())];
                let full = String::from_utf8_lossy(slice);
                if let Some(name) = Path::new(full.as_ref())
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                {
                    return name.to_string();
                }
            }

            let mut name_buf = [0u8; 256];
            let nlen = proc_name(
                pid as c_int,
                name_buf.as_mut_ptr() as *mut c_void,
                name_buf.len() as u32,
            );
            if nlen > 0 {
                name_buf[name_buf.len() - 1] = 0;
                if let Ok(cstr) = CStr::from_bytes_until_nul(&name_buf) {
                    let s = cstr.to_string_lossy();
                    if !s.is_empty() {
                        return s.into_owned();
                    }
                }
            }
        }
        format!("pid-{pid}")
    }

    pub fn sample_pgrp_metrics(pgid: i32) -> (Option<f64>, u32, u64, Vec<ServiceProcessDetail>) {
        let pids = list_pgrp_pids(pgid);
        if pids.is_empty() {
            return (None, 0, 0, Vec::new());
        }

        let mut total_bytes: u64 = 0;
        let mut total_cpu_100ns: u64 = 0;
        let mut sampled: u32 = 0;
        let mut details = Vec::with_capacity(pids.len());

        for &pid in &pids {
            let mut info: ProcTaskInfo = unsafe { zeroed() };
            let ret = unsafe {
                proc_pidinfo(
                    pid as c_int,
                    PROC_PIDTASKINFO,
                    0,
                    &mut info as *mut ProcTaskInfo as *mut c_void,
                    size_of::<ProcTaskInfo>() as c_int,
                )
            };
            let proc_mb = if ret == size_of::<ProcTaskInfo>() as c_int {
                total_bytes = total_bytes.saturating_add(info.pti_resident_size);
                let cpu_ticks = info.pti_total_user.saturating_add(info.pti_total_system);
                total_cpu_100ns = total_cpu_100ns.saturating_add(mach_ticks_to_100ns(cpu_ticks));
                sampled += 1;
                (info.pti_resident_size as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0
            } else {
                0.0
            };

            details.push(ServiceProcessDetail {
                pid,
                name: query_process_basename(pid),
                memory_mb: proc_mb,
                is_root: pid == pgid as u32,
            });
        }

        details.sort_by(|a, b| {
            b.memory_mb
                .partial_cmp(&a.memory_mb)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        if sampled == 0 {
            return (None, pids.len() as u32, total_cpu_100ns, details);
        }
        let mb = (total_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        (Some(mb), pids.len() as u32, total_cpu_100ns, details)
    }
}

pub struct ProcessTreeHandle {
    pgid: AtomicI32,
}

impl ProcessTreeHandle {
    #[cfg(target_os = "macos")]
    pub(super) fn from_host(pid: u32) -> Self {
        Self {
            pgid: AtomicI32::new(pid as i32),
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn release_group(&self) {
        self.pgid.store(0, Ordering::Release);
    }

    pub fn create_and_assign(child: &Child) -> Result<Self, String> {
        let pid = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .filter(|&id| id > 0)
            .ok_or_else(|| {
                crate::i18n::tr("无法获取子进程 PID", "Failed to acquire child process PID")
                    .to_string()
            })?;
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
        if pgid <= 0 {
            return false;
        }
        #[cfg(target_os = "macos")]
        {
            if !darwin::list_pgrp_pids(pgid).is_empty() {
                return true;
            }
        }
        let rc = unsafe { libc::killpg(pgid, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    pub fn list_pids(&self) -> Vec<u32> {
        let pgid = self.pgid.load(Ordering::Acquire);
        if pgid <= 0 {
            return Vec::new();
        }
        #[cfg(target_os = "macos")]
        {
            darwin::list_pgrp_pids(pgid)
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Ok(out) = std::process::Command::new("ps")
                .args(["-o", "pid=", "-g", &pgid.to_string()])
                .output()
            {
                if out.status.success() {
                    return String::from_utf8_lossy(&out.stdout)
                        .split_whitespace()
                        .filter_map(|s| s.parse::<u32>().ok())
                        .collect();
                }
            }
            if self.is_tree_alive() {
                vec![pgid as u32]
            } else {
                Vec::new()
            }
        }
    }

    pub fn sample_metrics(&self) -> (Option<f64>, u32, u64, Vec<ServiceProcessDetail>) {
        let pgid = self.pgid.load(Ordering::Acquire);
        if pgid <= 0 {
            return (None, 0, 0, Vec::new());
        }
        #[cfg(target_os = "macos")]
        {
            darwin::sample_pgrp_metrics(pgid)
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Ok(out) = std::process::Command::new("ps")
                .args(["-o", "pid=,rss=,comm=", "-g", &pgid.to_string()])
                .output()
            {
                let mut total_kb: u64 = 0;
                let mut details = Vec::new();
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let trimmed = line.trim();
                    let mut parts = trimmed.splitn(3, char::is_whitespace);
                    let Some(pid_s) = parts.next() else { continue };
                    let rest = trimmed[pid_s.len()..].trim_start();
                    let Some(rss_end) = rest.find(char::is_whitespace) else {
                        continue;
                    };
                    let rss_s = &rest[..rss_end];
                    let raw_comm = rest[rss_end..].trim();
                    let name = Path::new(raw_comm)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("proc")
                        .to_string();
                    if let (Ok(pid), Ok(kb)) = (pid_s.parse::<u32>(), rss_s.parse::<u64>()) {
                        total_kb = total_kb.saturating_add(kb);
                        details.push(ServiceProcessDetail {
                            pid,
                            name,
                            memory_mb: (kb as f64 / 1024.0 * 10.0).round() / 10.0,
                            is_root: pid == pgid as u32,
                        });
                    }
                }
                if !details.is_empty() {
                    details.sort_by(|a, b| {
                        b.memory_mb
                            .partial_cmp(&a.memory_mb)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    let mb = (total_kb as f64 / 1024.0 * 10.0).round() / 10.0;
                    let cnt = details.len() as u32;
                    return (Some(mb), cnt, 0, details);
                }
            }
            (None, 0, 0, Vec::new())
        }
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
    let shell = if Path::new("/bin/sh").is_file() {
        "/bin/sh"
    } else {
        "sh"
    };
    let mut cmd = Command::new(shell);
    cmd.arg("-c").arg(command_line);
    cmd.process_group(0);
    cmd
}
