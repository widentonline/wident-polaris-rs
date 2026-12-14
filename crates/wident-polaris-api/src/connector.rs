//! What crosses between an application's connector and Polaris.
//!
//! The connector sends [`EventBatch`]es over HTTP, and a [`Registration`] on each deploy, which
//! adds the application to Polaris or updates it and restarts its workers. Polaris runs the
//! application's command with [`PROBE_COMMAND`] and [`SYNC_COMMAND`], which print a [`Probe`] and
//! a [`SyncReport`] as JSON.
//!
//! The PHP connector for Laravel speaks the same JSON.

use serde::{Deserialize, Serialize};

use crate::dashboard::{Outcome, QueueSizes};
use crate::fleet::Runtime;

/// Where the connector sends its events, under Polaris's address.
pub const EVENTS_PATH: &str = "/connector/events";

/// Where the connector registers the application on each deploy, under Polaris's address: the
/// body is a [`Registration`].
pub const DEPLOYED_PATH: &str = "/connector/deployed";

/// Where the connector takes the application off Polaris, which stops its workers.
pub const LEAVE_PATH: &str = "/connector/leave";

/// The file in the application's folder that describes its workers, kept in its repository the way
/// a PHP application keeps `config/horizon.php`.
pub const CONFIG_FILE: &str = "polaris.toml";

/// The header that names the application sending, next to Polaris's key as its bearer token.
pub const APP_HEADER: &str = "X-Polaris-App";

/// Prints a [`Probe`]. Takes the queues to look at as `connection:queue` arguments.
pub const PROBE_COMMAND: &str = "polaris:probe";

/// Prints a [`SyncReport`].
pub const SYNC_COMMAND: &str = "polaris:sync";

/// One attempt of a job, as the worker reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunEvent {
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    pub attempt: u32,
    pub outcome: Outcome,
    /// `None` when the event that ended the attempt did not measure it: the failure of a job's
    /// last attempt arrives on its own, next to the attempt's measured run.
    pub duration_ms: Option<u64>,
    pub error: Option<String>,
    pub finished_at: i64,
    /// What the job is about, such as `App\Models\Order:42`: the job's own `tags()`, or the
    /// models it holds. Searchable in Polaris.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl RunEvent {
    /// Folds a later event for the same attempt into this one. A failure wins over whatever the
    /// other event said, and so do a measured duration and an error.
    pub fn absorb(&mut self, later: Self) {
        if later.outcome == Outcome::Failed || self.outcome != Outcome::Failed {
            self.outcome = later.outcome;
        }
        self.duration_ms = later.duration_ms.or(self.duration_ms);
        self.error = later.error.or_else(|| self.error.take());
        self.finished_at = self.finished_at.max(later.finished_at);
        for tag in later.tags {
            if !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
        }
    }

    /// Whether `other` is the rest of this event's attempt: the same job and attempt, and the half
    /// this one lacks. An attempt sends two events only when it fails the job for good, its run,
    /// which is measured, and the failure, which is not. Anything else is another run: a job
    /// retried soon after it failed runs its first attempt again under the same ID.
    pub fn completes(&self, other: &Self) -> bool {
        self.job_id == other.job_id
            && self.attempt == other.attempt
            && self.duration_ms.is_some() != other.duration_ms.is_some()
    }
}

/// The attempts a worker finished since its last batch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventBatch {
    pub events: Vec<RunEvent>,
}

/// A queue as the application sees it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbedQueue {
    pub connection: String,
    pub queue: String,
    /// `None` when the connection's driver cannot count its jobs.
    pub sizes: Option<QueueSizes>,
    pub paused: bool,
}

/// The application's queues and failed jobs, as they are now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    /// The application's default queue connection, which bare queue names mean.
    #[serde(default)]
    pub default_connection: String,
    /// The queues asked for, and the default connection's default queue.
    pub queues: Vec<ProbedQueue>,
    pub failed_jobs: u64,
}

/// A row of the application's failed jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncedFailedJob {
    pub id: u64,
    pub job_id: String,
    pub connection: String,
    pub queue: String,
    /// The payload as the queue stored it: JSON in a string.
    pub payload: String,
    pub error: String,
    pub failed_at: i64,
}

/// A row of the application's job batches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncedBatch {
    pub id: String,
    pub name: Option<String>,
    pub total_jobs: u64,
    pub pending_jobs: u64,
    pub failed_jobs: u64,
    pub created_at: i64,
    pub cancelled_at: Option<i64>,
    pub finished_at: Option<i64>,
}

/// The application's failed jobs and its recent batches, for Polaris to keep a copy of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncReport {
    pub failed_jobs: Vec<SyncedFailedJob>,
    pub batches: Vec<SyncedBatch>,
}

/// What a deploy tells Polaris about the application: where it runs, how to start its commands,
/// and its `polaris.toml`. Polaris adds the application the first time, and restarts its workers
/// on the new code and settings every time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registration {
    /// The application's name in Polaris: lowercase letters, digits, `-` and `_`.
    pub app: String,
    pub runtime: Runtime,
    /// The folder its commands run in, where its `.env` is.
    pub dir: String,
    /// The program and its first arguments, which Polaris follows with a command and its
    /// arguments: the application's binary for Rust, `php` and `artisan` for PHP.
    pub command: Vec<String>,
    /// The text of its `polaris.toml`, empty when it has none.
    #[serde(default)]
    pub config: String,
    /// The environment it runs in, its `APP_ENV`: picks the `[environments.<name>]` overrides of
    /// its `polaris.toml`. `None` from a connector that predates them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
}
