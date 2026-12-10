//! One running `queue:work` process, with the last lines it wrote.

use std::collections::VecDeque;
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Child;

use crate::fleet::{AppConfig, Pool};
use crate::runner;

/// How many lines of a worker's output Polaris keeps.
const KEPT_LINES: usize = 60;

/// The last lines a process wrote, newest last.
pub type Output = Arc<Mutex<VecDeque<String>>>;

pub struct Process {
    child: Child,
    pub pid: Option<u32>,
    pub started_at: i64,
    pub output: Output,
    /// When Polaris asked it to finish its jobs and exit.
    pub stop_requested: Option<Instant>,
}

impl Process {
    /// Starts one of the pool's workers.
    ///
    /// # Errors
    ///
    /// Fails when the binary cannot be started.
    pub fn spawn(app: &AppConfig, pool: &Pool, output: Output) -> std::io::Result<Self> {
        let mut child = runner::command(app, &pool.worker_arguments())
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
            started_at: laravel::now().timestamp().as_second(),
            output,
            stop_requested: None,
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

        if let Some(pid) = self.pid.and_then(|pid| i32::try_from(pid).ok()) {
            let _ = kill(Pid::from_raw(pid), Signal::SIGTERM);
        }
    }

    /// Ends it now, jobs and all: for a process that did not stop within its time.
    pub fn kill(&mut self) {
        let _ = self.child.start_kill();
    }
}

async fn collect(stream: impl AsyncRead + Unpin, output: Output) {
    let mut lines = BufReader::new(stream).lines();

    while let Ok(Some(line)) = lines.next_line().await {
        let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
        if output.len() == KEPT_LINES {
            output.pop_front();
        }
        output.push_back(line);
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
