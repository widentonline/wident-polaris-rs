//! Every application Polaris manages, and the workers it runs for them.

use serde::{Deserialize, Serialize};

dashboard_types! {
    /// What an application is written in, which decides how Polaris starts its workers.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Runtime {
        /// Laravel Rust: its own binary, with `queue:work --concurrency`.
        Rust,
        /// Laravel on PHP: `php artisan queue:work`, one job per process.
        Php,
    }

    /// What Polaris is doing with one worker process.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum WorkerState {
        /// Started, and has not exited yet.
        Running,
        /// Told to finish its jobs and exit, for a deploy, a scale-down or Polaris stopping.
        Stopping,
        /// Exited on its own, and waits a while before Polaris starts it again.
        Backoff,
        /// Not running, and not meant to.
        Stopped,
    }

    /// One `queue:work` process of an application.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Worker {
        /// Stable within Polaris's run, such as `wident-online:default:1`.
        pub id: String,
        /// The connection it works, or `None` for the application's default.
        pub connection: Option<String>,
        /// The queues it works, in priority order.
        pub queues: Vec<String>,
        /// How many jobs it runs at once.
        pub concurrency: u16,
        pub state: WorkerState,
        pub pid: Option<u32>,
        /// The memory the process holds, in megabytes, when Polaris could read it.
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        pub memory_mb: Option<u64>,
        /// When the current process started.
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        pub started_at: Option<i64>,
        /// How many times it exited on its own since Polaris started.
        pub crashes: u32,
        /// How its last process ended, such as `exit status: 1`.
        pub last_exit: Option<String>,
        /// The last lines it wrote, newest last.
        pub output: Vec<String>,
    }

    /// How an application looks at a glance.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Health {
        /// Workers run and the application answers.
        Healthy,
        /// Something needs a look: a worker restarting, jobs waiting long, recent failures.
        Degraded,
        /// No worker runs, or the application does not answer.
        Down,
    }

    /// An application, as the first screen lists it.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct AppSummary {
        pub name: String,
        pub runtime: Runtime,
        /// The folder its workers run in, as its last deploy registered it.
        pub dir: String,
        pub health: Health,
        /// Why the health is not `healthy`, in words.
        pub problems: Vec<String>,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub processed_last_hour: u64,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub errors_last_hour: u64,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub failed_jobs: u64,
        /// Jobs waiting across its queues, from its last answer.
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub pending: u64,
        /// The longest a pending job has waited, in seconds.
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        pub longest_wait_seconds: Option<u64>,
        pub paused_queues: Vec<String>,
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        pub last_run_at: Option<i64>,
        /// When Polaris last started its workers on new code.
        #[cfg_attr(feature = "ts", ts(type = "number | null"))]
        pub deployed_at: Option<i64>,
        pub workers: Vec<Worker>,
    }

    /// Every application at once, for the first screen.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Fleet {
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub now: i64,
        pub apps: Vec<AppSummary>,
        /// Attempts per minute across every application over the last hour, oldest first.
        #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
        pub throughput: Vec<u64>,
    }
}
