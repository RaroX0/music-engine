//! Keeps Soloist's lifetime tied to the app's.
//!
//! If the app is killed (Ctrl+C in a terminal, a crash, Task Manager) its
//! `Drop` never runs, and a leftover Soloist keeps the data folder busy so the
//! next start can't bring up its own. Two guards:
//! - On Windows, Soloist runs inside a job object that closes with the app,
//!   so Windows ends Soloist (and anything it started) when the app goes.
//! - Before starting, a Soloist left over from an older version of the app is
//!   stopped, found through the `soloist.pid` file in the data folder.

use std::path::Path;
use std::process::Child;

/// Owns the job object; dropping it (or the app exiting) ends Soloist.
pub(super) struct Lifetime {
    #[cfg(windows)]
    _job: windows::Job,
}

impl Lifetime {
    /// Ties `child` to this process. Failure is logged, not fatal: playback
    /// still works, only cleanup after a crash is lost.
    pub(super) fn bind(child: &Child) -> Option<Self> {
        #[cfg(windows)]
        {
            match windows::Job::kill_on_close(child) {
                Ok(job) => Some(Self { _job: job }),
                Err(e) => {
                    log::warn!("couldn't tie Soloist to the app: {e}");
                    None
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Some(Self {})
        }
    }
}

/// Stops a Soloist still running from an earlier start with this data folder.
pub(super) fn stop_leftover(data_dir: &Path) {
    let Some(pid) = std::fs::read_to_string(data_dir.join("soloist.pid"))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
    else {
        return;
    };
    #[cfg(windows)]
    windows::stop_if_soloist(pid);
    #[cfg(not(windows))]
    let _ = pid;
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::ProcessStatus::K32GetProcessImageFileNameW;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };

    /// A job object handle, closed on drop.
    pub(super) struct Job(HANDLE);

    // SAFETY: a job handle is a kernel object handle; using it from any
    // thread is fine.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub(super) fn kill_on_close(child: &Child) -> Result<Self, std::io::Error> {
            // SAFETY: plain Win32 calls with valid arguments; every handle is
            // checked and owned by `Job`, which closes it.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Self(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = u32::try_from(std::mem::size_of_val(&info)).unwrap_or(u32::MAX);
                if SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size,
                ) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                if AssignProcessToJobObject(job.0, child.as_raw_handle()) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: we own this handle and close it once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// Ends process `pid` if, and only if, it is a `soloist.exe`: the pid
    /// file can be stale and the number reused by an unrelated program.
    pub(super) fn stop_if_soloist(pid: u32) {
        // SAFETY: plain Win32 calls; the handle is checked and closed.
        unsafe {
            let process = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                0,
                pid,
            );
            if process.is_null() {
                return;
            }
            let mut buffer = [0u16; 1024];
            let len = K32GetProcessImageFileNameW(
                process,
                buffer.as_mut_ptr(),
                u32::try_from(buffer.len()).unwrap_or(0),
            );
            let image = String::from_utf16_lossy(&buffer[..usize::try_from(len).unwrap_or(0)]);
            if image.to_lowercase().ends_with("\\soloist.exe") {
                log::warn!("stopping a leftover Soloist (pid {pid})");
                TerminateProcess(process, 1);
            }
            CloseHandle(process);
        }
    }
}
