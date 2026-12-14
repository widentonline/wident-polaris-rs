//! One running `queue:work` process, with the last lines it wrote.

use std::collections::VecDeque;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Child;

use crate::fleet::{AppConfig, Pool};
use crate::identity::RunAs;
use crate::runner;

/// How many lines of a worker's output Polaris keeps.
const KEPT_LINES: usize = 60;

/// The last lines a process wrote, newest last.
pub type Output = Arc<Mutex<VecDeque<String>>>;

pub struct Process {
    child: Child,
    /// Who it runs as: when not Polaris's own user, `pid` is the `sudo` that started it.
    run_as: RunAs,
    pub pid: Option<u32>,
    pub started_at: i64,
    pub output: Output,
    /// When Polaris asked it to finish its jobs and exit.
    pub stop_requested: Option<Instant>,
    /// The memory it held when Polaris last looked, in megabytes.
    pub memory_mb: Option<u64>,
}

impl Process {
    /// Starts one of the pool's workers.
    ///
    /// # Errors
    ///
    /// Fails when the binary cannot be started.
    pub fn spawn(app: &AppConfig, pool: &Pool, output: Output) -> std::io::Result<Self> {
        let (mut command, run_as) = runner::command(app, &pool.worker_arguments(app.runtime))?;
        if let Some(nice) = pool.nice.filter(|nice| *nice > 0) {
            let nice = i32::from(nice);
            // SAFETY: runs in the child between fork and exec, and calls only `setpriority`, which
            // is async-signal-safe.
            unsafe {
                command.pre_exec(move || {
                    if nix::libc::setpriority(nix::libc::PRIO_PROCESS, 0, nice) == 0 {
                        Ok(())
                    } else {
                        Err(std::io::Error::last_os_error())
                    }
                });
            }
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(collect(stdout, Arc::clone(&output)));
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(collect(stderr, Arc::clone(&output)));
        }

        Ok(Self {
            pid: child.id(),
            child,
            run_as,
            started_at: laravel::now().timestamp().as_second(),
            output,
            stop_requested: None,
            memory_mb: None,
        })
    }

    /// How it ended, once it has.
    pub fn exited(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Asks it to stop taking jobs, finish those it holds, and exit: `SIGTERM`, which
    /// `queue:work` traps. Asking again does nothing.
    pub fn stop(&mut self) {
        if self.stop_requested.is_some() {
            return;
        }
        self.stop_requested = Some(Instant::now());

        if let Some(worker) = self.worker() {
            self.run_as.signal(worker, "TERM");
        }
    }

    /// Reads the memory it holds now, and keeps the reading.
    pub fn measure(&mut self) -> Option<u64> {
        self.memory_mb = self.worker().and_then(resident_mb);
        self.memory_mb
    }

    /// Ends it now, jobs and all: for a process that did not stop within its time.
    pub fn kill(&mut self) {
        if let Some(worker) = self.worker() {
            self.run_as.signal(worker, "KILL");
        }
        let _ = self.child.start_kill();
    }

    /// The application's own process: this one, or the one `sudo` started as the application's
    /// user.
    fn worker(&self) -> Option<u32> {
        self.pid.and_then(|pid| self.run_as.worker(pid))
    }
}

async fn collect(stream: impl AsyncRead + Unpin, output: Output) {
    let mut lines = BufReader::new(stream).lines();

    while let Ok(Some(line)) = lines.next_line().await {
        let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
        if output.len() == KEPT_LINES {
            output.pop_front();
        }
        output.push_back(line.trim_end_matches('\r').to_owned());
    }
}

/// A process's output, copied.
pub fn lines(output: &Output) -> Vec<String> {
    output
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .cloned()
        .collect()
}

/// The resident memory of a process, in megabytes.
#[cfg(target_os = "linux")]
fn resident_mb(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kilobytes: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;

    Some(kilobytes / 1024)
}

/// The resident memory of a process, in megabytes.
#[cfg(target_os = "macos")]
fn resident_mb(pid: u32) -> Option<u64> {
    use nix::libc::{PROC_PIDTASKINFO, c_int, c_void, proc_pidinfo, proc_taskinfo};

    let mut info = std::mem::MaybeUninit::<proc_taskinfo>::zeroed();
    let size = c_int::try_from(std::mem::size_of::<proc_taskinfo>()).ok()?;
    // SAFETY: `info` is a buffer of `size` bytes, which `proc_pidinfo` fills for PROC_PIDTASKINFO.
    let written = unsafe {
        proc_pidinfo(
            c_int::try_from(pid).ok()?,
            PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: `proc_pidinfo` wrote the whole struct.
    let info = unsafe { info.assume_init() };

    Some(info.pti_resident_size / (1024 * 1024))
}

/// The resident memory of a process: unknown on this system.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn resident_mb(_pid: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn reads_the_memory_a_process_holds() {
        let used = super::resident_mb(std::process::id()).expect("readable on this system");

        assert!(used > 0 && used < 64 * 1024, "{used} MB");
    }
}
