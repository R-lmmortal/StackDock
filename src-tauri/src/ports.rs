use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

use crate::error::{AppError, AppResult};
use crate::models::{PortEntry, Service};

#[derive(Debug, Clone)]
struct RawSocketEntry {
    port: u16,
    local_addr: String,
    pid: u32,
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::mem::{offset_of, size_of};
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::os::windows::process::CommandExt;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    use super::RawSocketEntry;
    use crate::error::{AppError, AppResult};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn fetch_table_bytes(af: u32) -> Option<Vec<u64>> {
        let mut size: u32 = 0;
        unsafe {
            let ret = GetExtendedTcpTable(
                ptr::null_mut(),
                &mut size,
                0,
                af,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            if ret != ERROR_INSUFFICIENT_BUFFER && ret != NO_ERROR {
                return None;
            }
            if size == 0 {
                return None;
            }

            for _ in 0..3 {
                let padded = (size as usize) + 4096;
                let words = padded.div_ceil(size_of::<u64>());
                let mut buf = vec![0u64; words];
                let mut actual_size = (words * size_of::<u64>()) as u32;
                let r = GetExtendedTcpTable(
                    buf.as_mut_ptr() as *mut c_void,
                    &mut actual_size,
                    0,
                    af,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                );
                if r == NO_ERROR {
                    return Some(buf);
                }
                if r == ERROR_INSUFFICIENT_BUFFER {
                    size = actual_size;
                    continue;
                }
                return None;
            }
            None
        }
    }

    pub fn scan_raw_tcp_listeners() -> AppResult<Vec<RawSocketEntry>> {
        let mut out = Vec::new();

        // IPv4 listeners
        if let Some(buf) = fetch_table_bytes(AF_INET as u32) {
            let total_bytes = buf.len() * size_of::<u64>();
            if total_bytes >= size_of::<MIB_TCPTABLE_OWNER_PID>() {
                unsafe {
                    let table = buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
                    let count = (*table).dwNumEntries as usize;
                    let base_offset = offset_of!(MIB_TCPTABLE_OWNER_PID, table);
                    let max_rows = (total_bytes.saturating_sub(base_offset))
                        / size_of::<MIB_TCPROW_OWNER_PID>();
                    let safe_count = count.min(max_rows);
                    let rows_ptr =
                        (buf.as_ptr() as *const u8).add(base_offset) as *const MIB_TCPROW_OWNER_PID;
                    let rows = std::slice::from_raw_parts(rows_ptr, safe_count);
                    for row in rows {
                        let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                        if port == 0 {
                            continue;
                        }
                        let addr = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string();
                        out.push(RawSocketEntry {
                            port,
                            local_addr: addr,
                            pid: row.dwOwningPid,
                        });
                    }
                }
            }
        }

        // IPv6 listeners
        if let Some(buf) = fetch_table_bytes(AF_INET6 as u32) {
            let total_bytes = buf.len() * size_of::<u64>();
            if total_bytes >= size_of::<MIB_TCP6TABLE_OWNER_PID>() {
                unsafe {
                    let table = buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID;
                    let count = (*table).dwNumEntries as usize;
                    let base_offset = offset_of!(MIB_TCP6TABLE_OWNER_PID, table);
                    let max_rows = (total_bytes.saturating_sub(base_offset))
                        / size_of::<MIB_TCP6ROW_OWNER_PID>();
                    let safe_count = count.min(max_rows);
                    let rows_ptr = (buf.as_ptr() as *const u8).add(base_offset)
                        as *const MIB_TCP6ROW_OWNER_PID;
                    let rows = std::slice::from_raw_parts(rows_ptr, safe_count);
                    for row in rows {
                        let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                        if port == 0 {
                            continue;
                        }
                        let addr = Ipv6Addr::from(row.ucLocalAddr).to_string();
                        out.push(RawSocketEntry {
                            port,
                            local_addr: addr,
                            pid: row.dwOwningPid,
                        });
                    }
                }
            }
        }

        Ok(out)
    }

    pub fn lookup_process_info(pid: u32) -> (String, String) {
        if pid == 0 {
            return ("System Idle".into(), String::new());
        }
        if pid == 4 {
            return ("System".into(), String::new());
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return (
                    crate::tf!("PID {pid} (受保护进程)", "PID {pid} (Protected)"),
                    String::new(),
                );
            }
            let mut buf = vec![0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            if ok != 0 && len > 0 {
                let full_path = String::from_utf16_lossy(&buf[..len as usize]);
                let name = std::path::Path::new(&full_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&full_path)
                    .to_string();
                return (name, full_path);
            }
            (format!("PID {pid}"), String::new())
        }
    }

    pub fn terminate_pid_force(pid: u32) -> AppResult<()> {
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                let ok = TerminateProcess(handle, 1);
                CloseHandle(handle);
                if ok != 0 {
                    return Ok(());
                }
            }
        }
        // Fallback to taskkill /F in case OpenProcess needs elevation or special handling
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/F", "/T"])
            .creation_flags(CREATE_NO_WINDOW);
        let output = cmd.output().map_err(|e| {
            AppError::Internal(crate::tf!(
                "调用 taskkill 结束进程 {pid} 失败：{e}",
                "Failed to invoke taskkill for PID {pid}: {e}"
            ))
        })?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            Err(AppError::Internal(crate::tf!(
                "无法结束进程 PID {pid}（可能需要管理员权限）：{} {}",
                "Unable to terminate PID {pid} (administrator rights may be required): {} {}",
                stderr.trim(),
                stdout.trim()
            )))
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::{c_int, c_void, CStr};
    use std::mem::{size_of, zeroed};
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::path::Path;

    use super::RawSocketEntry;
    use crate::error::{AppError, AppResult};

    const PROC_PIDLISTFDS: c_int = 1;
    const PROC_PIDFDSOCKETINFO: c_int = 3;
    const PROX_FDTYPE_SOCKET: u32 = 2;
    const PROC_PIDPATHINFO_MAXSIZE: u32 = 4096;
    const SOCKINFO_TCP: c_int = 2;
    const TSI_S_LISTEN: c_int = 1;
    const INI_IPV4: u8 = 0x1;
    const INI_IPV6: u8 = 0x2;

    // Darwin LP64 (arm64 & x86_64) layout of `struct socket_fdinfo` from `<sys/proc_info.h>`.
    const SOCKET_FDINFO_SIZE: usize = 792;
    const OFF_SOI_FAMILY: usize = 184;
    const OFF_SOI_KIND: usize = 256;
    const OFF_INSI_LPORT: usize = 268;
    const OFF_INSI_VFLAG: usize = 288;
    const OFF_INSI_LADDR6: usize = 312;
    const OFF_INSI_LADDR4: usize = 324;
    const OFF_TCPSI_STATE: usize = 344;

    #[repr(C, align(8))]
    struct RawSocketFdInfo {
        bytes: [u8; SOCKET_FDINFO_SIZE],
    }

    impl RawSocketFdInfo {
        fn read_i32(&self, offset: usize) -> i32 {
            i32::from_ne_bytes(self.bytes[offset..offset + 4].try_into().unwrap())
        }
    }

    extern "C" {
        fn proc_listallpids(buffer: *mut c_void, buffersize: c_int) -> c_int;
        fn proc_pidinfo(
            pid: c_int,
            flavor: c_int,
            arg: u64,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_pidfdinfo(
            pid: c_int,
            fd: c_int,
            flavor: c_int,
            buffer: *mut c_void,
            buffersize: c_int,
        ) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
        fn proc_name(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
    }

    fn list_all_pids() -> Vec<c_int> {
        unsafe {
            let count = proc_listallpids(std::ptr::null_mut(), 0);
            if count <= 0 {
                return Vec::new();
            }
            let capacity = (count as usize).saturating_add(64);
            let mut pids = vec![0 as c_int; capacity];
            let actual = proc_listallpids(
                pids.as_mut_ptr() as *mut c_void,
                (pids.len() * size_of::<c_int>()) as c_int,
            );
            if actual <= 0 {
                return Vec::new();
            }
            pids.truncate((actual as usize).min(pids.len()));
            pids.into_iter().filter(|&p| p > 0).collect()
        }
    }

    pub fn scan_raw_tcp_listeners() -> AppResult<Vec<RawSocketEntry>> {
        let mut out = Vec::new();
        for pid in list_all_pids() {
            let bytes = unsafe { proc_pidinfo(pid, PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
            if bytes <= 0 {
                continue;
            }
            let fd_count = ((bytes as usize) / size_of::<libc::proc_fdinfo>()).saturating_add(16);
            let mut fds: Vec<libc::proc_fdinfo> = vec![unsafe { zeroed() }; fd_count];
            let filled = unsafe {
                proc_pidinfo(
                    pid,
                    PROC_PIDLISTFDS,
                    0,
                    fds.as_mut_ptr() as *mut c_void,
                    (fds.len() * size_of::<libc::proc_fdinfo>()) as c_int,
                )
            };
            if filled <= 0 {
                continue;
            }
            let actual_fds = ((filled as usize) / size_of::<libc::proc_fdinfo>()).min(fds.len());
            for fd in &fds[..actual_fds] {
                if fd.proc_fdtype != PROX_FDTYPE_SOCKET {
                    continue;
                }
                let mut si = RawSocketFdInfo {
                    bytes: [0u8; SOCKET_FDINFO_SIZE],
                };
                let ret = unsafe {
                    proc_pidfdinfo(
                        pid,
                        fd.proc_fd,
                        PROC_PIDFDSOCKETINFO,
                        si.bytes.as_mut_ptr() as *mut c_void,
                        SOCKET_FDINFO_SIZE as c_int,
                    )
                };
                if ret != SOCKET_FDINFO_SIZE as c_int {
                    continue;
                }
                if si.read_i32(OFF_SOI_KIND) != SOCKINFO_TCP {
                    continue;
                }
                if si.read_i32(OFF_TCPSI_STATE) != TSI_S_LISTEN {
                    continue;
                }
                let port = u16::from_be((si.read_i32(OFF_INSI_LPORT) & 0xFFFF) as u16);
                if port == 0 {
                    continue;
                }
                let vflag = si.bytes[OFF_INSI_VFLAG];
                let family = si.read_i32(OFF_SOI_FAMILY);
                let local_addr = if (vflag & INI_IPV4) != 0 {
                    let raw: [u8; 4] = si.bytes[OFF_INSI_LADDR4..OFF_INSI_LADDR4 + 4]
                        .try_into()
                        .unwrap();
                    Ipv4Addr::from(raw).to_string()
                } else if (vflag & INI_IPV6) != 0 {
                    let raw: [u8; 16] = si.bytes[OFF_INSI_LADDR6..OFF_INSI_LADDR6 + 16]
                        .try_into()
                        .unwrap();
                    Ipv6Addr::from(raw).to_string()
                } else if family == libc::AF_INET6 {
                    "::".to_string()
                } else {
                    "0.0.0.0".to_string()
                };
                out.push(RawSocketEntry {
                    port,
                    local_addr,
                    pid: pid as u32,
                });
            }
        }
        Ok(out)
    }

    pub fn lookup_process_info(pid: u32) -> (String, String) {
        if pid == 0 {
            return ("kernel_task".into(), String::new());
        }
        if pid == 1 {
            return ("launchd".into(), "/sbin/launchd".into());
        }
        unsafe {
            let mut path_buf = vec![0u8; PROC_PIDPATHINFO_MAXSIZE as usize];
            let len = proc_pidpath(
                pid as c_int,
                path_buf.as_mut_ptr() as *mut c_void,
                PROC_PIDPATHINFO_MAXSIZE,
            );
            if len > 0 {
                let slice = &path_buf[..(len as usize).min(path_buf.len())];
                let full_path = String::from_utf8_lossy(slice).into_owned();
                let name = Path::new(&full_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&full_path)
                    .to_string();
                return (name, full_path);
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
                    let name = cstr.to_string_lossy().into_owned();
                    if !name.is_empty() {
                        return (name, String::new());
                    }
                }
            }
        }
        (format!("PID {pid}"), String::new())
    }

    pub fn terminate_pid_force(pid: u32) -> AppResult<()> {
        let raw_pid = libc::pid_t::try_from(pid).map_err(|_| {
            AppError::BadRequest(crate::tf!("无效进程 PID：{pid}", "Invalid PID: {pid}"))
        })?;
        if raw_pid <= 1 {
            return Err(AppError::BadRequest(
                crate::i18n::tr(
                    "禁止终止操作系统核心进程（PID 0 / PID 1）",
                    "Cannot terminate critical OS process (PID 0 / PID 1)",
                )
                .into(),
            ));
        }
        let rc = unsafe { libc::kill(raw_pid, libc::SIGKILL) };
        if rc == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        if err.raw_os_error() == Some(libc::EPERM) {
            return Err(AppError::Internal(crate::tf!(
                "无法结束进程 PID {pid}（权限不足）",
                "Unable to terminate PID {pid} (permission denied)"
            )));
        }
        Err(AppError::Internal(crate::tf!(
            "结束进程 PID {pid} 失败：{err}",
            "Failed to terminate PID {pid}: {err}"
        )))
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
mod platform {
    use std::process::Command;

    use super::RawSocketEntry;
    use crate::error::{AppError, AppResult};

    pub fn scan_raw_tcp_listeners() -> AppResult<Vec<RawSocketEntry>> {
        let mut out = Vec::new();
        if let Ok(output) = Command::new("lsof")
            .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pn"])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                let mut cur_pid = 0u32;
                for line in text.lines() {
                    if let Some(p) = line.strip_prefix('p') {
                        cur_pid = p.parse().unwrap_or(0);
                    } else if let Some(n) = line.strip_prefix('n') {
                        if let Some((addr, port_s)) = n.rsplit_once(':') {
                            if let Ok(port) = port_s.parse::<u16>() {
                                if port > 0 && cur_pid > 0 {
                                    out.push(RawSocketEntry {
                                        port,
                                        local_addr: addr.trim_matches(['[', ']']).to_string(),
                                        pid: cur_pid,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn lookup_process_info(pid: u32) -> (String, String) {
        if let Ok(out) = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .output()
        {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !name.is_empty() {
                return (name, String::new());
            }
        }
        (format!("PID {pid}"), String::new())
    }

    pub fn terminate_pid_force(pid: u32) -> AppResult<()> {
        let raw_pid = libc::pid_t::try_from(pid).map_err(|_| {
            AppError::BadRequest(crate::tf!("无效进程 PID：{pid}", "Invalid PID: {pid}"))
        })?;
        if raw_pid <= 1 {
            return Err(AppError::BadRequest(
                crate::i18n::tr(
                    "禁止终止操作系统核心进程（PID 0 / PID 1）",
                    "Cannot terminate critical OS process (PID 0 / PID 1)",
                )
                .into(),
            ));
        }
        let rc = unsafe { libc::kill(raw_pid, libc::SIGKILL) };
        if rc == 0 {
            Ok(())
        } else {
            Err(AppError::Internal(crate::tf!(
                "结束进程 PID {pid} 失败",
                "Failed to terminate PID {pid}"
            )))
        }
    }
}

/// Maps each locally listening TCP port to the unique PIDs that hold it.
pub fn listener_pids_by_port() -> AppResult<HashMap<u16, Vec<u32>>> {
    Ok(group_listener_pids(platform::scan_raw_tcp_listeners()?))
}

fn group_listener_pids(entries: Vec<RawSocketEntry>) -> HashMap<u16, Vec<u32>> {
    let mut by_port: HashMap<u16, Vec<u32>> = HashMap::new();
    for entry in entries {
        let pids = by_port.entry(entry.port).or_default();
        if !pids.contains(&entry.pid) {
            pids.push(entry.pid);
        }
    }
    by_port
}

/// Scans all locally listening TCP ports (IPv4 + IPv6) and correlates each entry with:
/// - StackDock managed service trees (via active Job Object PID mapping)
/// - StackDock configured `expected_port` services (to highlight conflicts immediately)
pub fn scan_listening_ports(
    services: &[Service],
    managed_pid_to_service_id: &HashMap<u32, String>,
) -> AppResult<Vec<PortEntry>> {
    let raw_list = platform::scan_raw_tcp_listeners()?;
    let self_pid = std::process::id();

    let svc_name_by_id: HashMap<&str, &str> = services
        .iter()
        .map(|s| (s.id.as_str(), s.name.as_str()))
        .collect();

    let mut expected_by_port: HashMap<u16, Vec<String>> = HashMap::new();
    for svc in services {
        if let Some(p) = svc.expected_port {
            expected_by_port
                .entry(p)
                .or_default()
                .push(svc.name.clone());
        }
    }

    // Deduplicate same (port, pid) across dual-stack IPv4 + IPv6 sockets, preferring IPv4 display
    let mut seen: HashSet<(u16, u32)> = HashSet::new();
    let mut pid_info_cache: HashMap<u32, (String, String)> = HashMap::new();
    let mut entries: Vec<PortEntry> = Vec::new();

    // Sort IPv4 before IPv6 before deduping so IPv4 local_addr wins for dual-stack listeners
    let mut sorted_raw = raw_list;
    sorted_raw.sort_by_key(|r| (r.port, r.pid, r.local_addr.contains(':')));

    for item in sorted_raw {
        if !seen.insert((item.port, item.pid)) {
            continue;
        }
        let (process_name, executable_path) = pid_info_cache
            .entry(item.pid)
            .or_insert_with(|| platform::lookup_process_info(item.pid))
            .clone();

        let managed_service_id = managed_pid_to_service_id.get(&item.pid).cloned();
        let managed_service_name = managed_service_id
            .as_deref()
            .and_then(|sid| svc_name_by_id.get(sid).copied())
            .map(str::to_string);

        let expected_by_services = expected_by_port
            .get(&item.port)
            .cloned()
            .unwrap_or_default();

        entries.push(PortEntry {
            port: item.port,
            protocol: "TCP".into(),
            local_addr: item.local_addr,
            pid: item.pid,
            process_name,
            executable_path,
            managed_service_id,
            managed_service_name,
            expected_by_services,
            is_self: item.pid == self_pid,
        });
    }

    // Sort conflicts first (unmanaged process occupying an expected_port), then managed, then port ascending
    entries.sort_by(|a, b| {
        let a_conflict = a.managed_service_id.is_none() && !a.expected_by_services.is_empty();
        let b_conflict = b.managed_service_id.is_none() && !b.expected_by_services.is_empty();
        b_conflict
            .cmp(&a_conflict)
            .then_with(|| {
                b.managed_service_id
                    .is_some()
                    .cmp(&a.managed_service_id.is_some())
            })
            .then_with(|| a.port.cmp(&b.port))
            .then_with(|| a.pid.cmp(&b.pid))
    });

    Ok(entries)
}

/// Safely terminates an unmanaged process by PID after enforcing system/self guards.
pub fn kill_unmanaged_pid(pid: u32) -> AppResult<()> {
    #[cfg(windows)]
    if pid == 0 || pid == 4 {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "禁止终止操作系统核心进程（PID 0 / PID 4）",
                "Cannot terminate critical OS process (PID 0 / PID 4)",
            )
            .into(),
        ));
    }
    #[cfg(not(windows))]
    if pid == 0 || pid == 1 {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "禁止终止操作系统核心进程（PID 0 / PID 1）",
                "Cannot terminate critical OS process (PID 0 / PID 1)",
            )
            .into(),
        ));
    }
    #[cfg(not(windows))]
    if libc::pid_t::try_from(pid).is_err() {
        return Err(AppError::BadRequest(crate::tf!(
            "无效进程 PID：{pid}",
            "Invalid PID: {pid}"
        )));
    }
    if pid == std::process::id() {
        return Err(AppError::BadRequest(
            crate::i18n::tr(
                "禁止终止 StackDock 自身进程",
                "Cannot terminate StackDock itself",
            )
            .into(),
        ));
    }
    platform::terminate_pid_force(pid)
}

// Keep unused imports silent on non-windows targets
#[allow(dead_code)]
fn _keep_types_used() {
    let _ = (Ipv4Addr::LOCALHOST, Ipv6Addr::LOCALHOST, Path::new(""));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn scans_local_listening_port_and_flags_conflict() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral test port");
        let port = listener.local_addr().unwrap().port();
        let self_pid = std::process::id();

        let fake_service = Service {
            id: "svc-conflict".into(),
            project_id: "p1".into(),
            name: "mall-gateway".into(),
            kind: "java_maven".into(),
            root_dir: ".".into(),
            working_dir: ".".into(),
            module_name: String::new(),
            command: "mvnw.cmd spring-boot:run".into(),
            pre_command: String::new(),
            jdk_id: None,
            runtime_id: None,
            jvm_args: String::new(),
            spring_profile: String::new(),
            env_json: "{}".into(),
            expected_port: Some(port),
            auto_start_order: 0,
            auto_build_before_start: false,
            sort_order: 0,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let entries = scan_listening_ports(&[fake_service], &HashMap::new()).unwrap();
        let found = entries
            .iter()
            .find(|e| e.port == port && e.pid == self_pid)
            .expect("should detect test TcpListener port and PID");

        assert!(found.is_self);
        assert_eq!(found.expected_by_services, vec!["mall-gateway"]);
        assert!(found.managed_service_id.is_none());
        #[cfg(target_os = "macos")]
        {
            assert!(!found.process_name.is_empty());
            assert!(!found.executable_path.is_empty());
        }

        drop(listener);
    }

    #[test]
    fn refuses_to_kill_system_or_self_pid() {
        assert!(kill_unmanaged_pid(0).is_err());
        #[cfg(windows)]
        assert!(kill_unmanaged_pid(4).is_err());
        #[cfg(not(windows))]
        {
            assert!(kill_unmanaged_pid(1).is_err());
            assert!(kill_unmanaged_pid(u32::MAX).is_err());
            assert!(kill_unmanaged_pid((i32::MAX as u32) + 1).is_err());
        }
        assert!(kill_unmanaged_pid(std::process::id()).is_err());
    }

    #[test]
    fn group_listener_pids_deduplicates_dual_stack_sockets() {
        let grouped = group_listener_pids(vec![
            RawSocketEntry {
                port: 8080,
                local_addr: "0.0.0.0".into(),
                pid: 4242,
            },
            RawSocketEntry {
                port: 8080,
                local_addr: "::".into(),
                pid: 4242,
            },
            RawSocketEntry {
                port: 8080,
                local_addr: "127.0.0.1".into(),
                pid: 9999,
            },
        ]);
        assert_eq!(grouped.get(&8080), Some(&vec![4242, 9999]));
    }
}
