use std::ffi::c_void;
use std::mem::{offset_of, size_of, zeroed};
use std::ptr;
use std::sync::Mutex;

use crate::models::ServiceProcessDetail;
use tokio::process::{Child, Command};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, OpenThread, QueryFullProcessImageNameW, ResumeThread,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, THREAD_SUSPEND_RESUME,
};

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

unsafe fn query_process_basename(h: HANDLE, pid: u32) -> String {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
    if ok != 0 && len > 0 {
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        if let Some(name) = std::path::Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
        {
            return name.to_string();
        }
    }
    format!("pid-{pid}")
}

pub(super) const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub(super) const CREATE_SUSPENDED: u32 = 0x0000_0004;

/// Resumes a process created with `CREATE_SUSPENDED` (it has exactly one thread at that point).
fn resume_suspended_process(pid: u32) -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: THREADENTRY32 = zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut resumed = false;
        let mut has_entry = Thread32First(snapshot, &mut entry) != 0;
        while has_entry {
            if entry.th32OwnerProcessID == pid {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    resumed = ResumeThread(thread) != u32::MAX;
                    CloseHandle(thread);
                }
                break;
            }
            has_entry = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        resumed
    }
}

pub struct ProcessTreeHandle {
    job: Mutex<isize>,
    pid: u32,
}

impl ProcessTreeHandle {
    /// Binds a child from `build_shell_command` to a new Job Object, then lets it run.
    /// The child is created suspended, so nothing it spawns can escape the job.
    pub fn create_and_assign(child: &Child) -> Result<Self, String> {
        let pid = child.id().unwrap_or(0);
        let raw_proc = child.raw_handle().ok_or_else(|| {
            crate::i18n::tr(
                "无法获取子进程 Win32 句柄",
                "Failed to acquire child Win32 process handle",
            )
            .to_string()
        })?;

        unsafe {
            let job = CreateJobObjectW(ptr::null(), ptr::null());
            if job.is_null() {
                return Err(crate::i18n::tr(
                    "CreateJobObjectW 创建作业对象失败",
                    "CreateJobObjectW failed to create Job Object",
                )
                .into());
            }

            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

            let set_ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set_ok == 0 {
                CloseHandle(job);
                return Err(crate::i18n::tr(
                    "SetInformationJobObject 配置 KILL_ON_JOB_CLOSE 失败",
                    "SetInformationJobObject failed to set KILL_ON_JOB_CLOSE",
                )
                .into());
            }

            let assign_ok = AssignProcessToJobObject(job, raw_proc as HANDLE);
            if assign_ok == 0 {
                CloseHandle(job);
                return Err(crate::i18n::tr(
                    "AssignProcessToJobObject 绑定子进程树失败",
                    "AssignProcessToJobObject failed to bind process tree",
                )
                .into());
            }

            // From here on, dropping `tree` terminates the job.
            let tree = Self {
                job: Mutex::new(job as isize),
                pid,
            };
            if !resume_suspended_process(pid) {
                return Err(crate::i18n::tr(
                    "恢复子进程主线程失败",
                    "Failed to resume child primary thread",
                )
                .into());
            }
            Ok(tree)
        }
    }

    /// Sends Ctrl+C to the tree's console. Returns `false` if it could not be delivered.
    pub fn request_graceful_stop(&self) -> bool {
        self.pid != 0 && crate::console_ctrl::send_ctrl_c(self.pid)
    }

    pub fn is_tree_alive(&self) -> bool {
        let guard = self.job.lock().unwrap_or_else(|p| p.into_inner());
        let raw = *guard;
        if raw == 0 {
            return false;
        }
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
            let ok = QueryInformationJobObject(
                raw as HANDLE,
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                ptr::null_mut(),
            );
            ok != 0 && info.ActiveProcesses > 0
        }
    }

    pub fn list_pids(&self) -> Vec<u32> {
        let guard = self.job.lock().unwrap_or_else(|p| p.into_inner());
        let raw = *guard;
        if raw == 0 {
            return Vec::new();
        }
        unsafe {
            let h = raw as HANDLE;
            // Room for up to 128 child processes in one Job Object tree
            const MAX_SLOTS: usize = 128;
            let header_bytes = offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
            let total_bytes = header_bytes + MAX_SLOTS * size_of::<usize>();
            let words = total_bytes.div_ceil(size_of::<usize>());
            let mut buf = vec![0usize; words];
            let mut ret_len: u32 = 0;

            let ok = QueryInformationJobObject(
                h,
                JobObjectBasicProcessIdList,
                buf.as_mut_ptr() as *mut c_void,
                (words * size_of::<usize>()) as u32,
                &mut ret_len,
            );
            if ok != 0 {
                let info = buf.as_ptr() as *const JOBOBJECT_BASIC_PROCESS_ID_LIST;
                let count = ((*info).NumberOfProcessIdsInList as usize).min(MAX_SLOTS);
                let list_ptr = (buf.as_ptr() as *const u8).add(header_bytes) as *const usize;
                let slice = std::slice::from_raw_parts(list_ptr, count);
                return slice
                    .iter()
                    .filter_map(|&p| u32::try_from(p).ok().filter(|&v| v > 0))
                    .collect();
            }
        }
        if self.pid > 0 {
            vec![self.pid]
        } else {
            Vec::new()
        }
    }

    pub fn sample_metrics(&self) -> (Option<f64>, u32, u64, Vec<ServiceProcessDetail>) {
        let pids = self.list_pids();
        if pids.is_empty() {
            return (None, 0, 0, Vec::new());
        }
        let mut total_bytes: u64 = 0;
        let mut total_cpu_100ns: u64 = 0;
        let mut sampled: u32 = 0;
        let mut details: Vec<ServiceProcessDetail> = Vec::with_capacity(pids.len());
        unsafe {
            for pid in &pids {
                let mut h =
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, *pid);
                if h.is_null() {
                    h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid);
                }
                if h.is_null() {
                    continue;
                }
                let mut pmc: PROCESS_MEMORY_COUNTERS = zeroed();
                pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                let mem_ok = K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb);

                let mut create_t: FILETIME = zeroed();
                let mut exit_t: FILETIME = zeroed();
                let mut kernel_t: FILETIME = zeroed();
                let mut user_t: FILETIME = zeroed();
                if GetProcessTimes(h, &mut create_t, &mut exit_t, &mut kernel_t, &mut user_t) != 0 {
                    total_cpu_100ns = total_cpu_100ns
                        .saturating_add(filetime_to_u64(kernel_t))
                        .saturating_add(filetime_to_u64(user_t));
                }

                let name = query_process_basename(h, *pid);
                CloseHandle(h);

                let proc_mb = if mem_ok != 0 {
                    total_bytes = total_bytes.saturating_add(pmc.WorkingSetSize as u64);
                    sampled += 1;
                    (pmc.WorkingSetSize as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0
                } else {
                    0.0
                };

                details.push(ServiceProcessDetail {
                    pid: *pid,
                    name,
                    memory_mb: proc_mb,
                    is_root: *pid == self.pid,
                });
            }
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

    pub fn terminate_tree(&self) {
        let mut guard = self.job.lock().unwrap_or_else(|p| p.into_inner());
        let raw = std::mem::replace(&mut *guard, 0);
        if raw != 0 {
            unsafe {
                let h = raw as HANDLE;
                let _ = TerminateJobObject(h, 1);
                let _ = CloseHandle(h);
            }
        }
    }
}

impl Drop for ProcessTreeHandle {
    fn drop(&mut self) {
        self.terminate_tree();
    }
}

/// The returned command starts suspended; `ProcessTreeHandle::create_and_assign` resumes it.
pub fn build_shell_command(command_line: &str) -> Command {
    crate::console_ctrl::allow_ctrl_c_in_children();
    let mut cmd = Command::new("cmd.exe");
    // /D disables AutoRun; /S + outer quotes makes cmd.exe strip only the outermost quote pair
    // and execute `command_line` verbatim even when it contains inner quotes or spaces.
    cmd.arg("/D")
        .arg("/S")
        .arg("/C")
        .raw_arg(format!("\"{command_line}\""));
    // Some terminals and IDEs set this, and StackDock inherits it when started from one. It stops
    // cmd.exe from looking in the working directory, so `gradlew.bat` and `mvnw.cmd` are not found.
    cmd.env_remove("NoDefaultCurrentDirectoryInExePath");
    // No CREATE_NEW_PROCESS_GROUP: it would make the tree ignore Ctrl+C. CREATE_NO_WINDOW
    // already gives the tree its own hidden console, so signals stay confined to it.
    cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    cmd
}
