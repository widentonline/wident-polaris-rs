//! The JSON that the `wident-horizon` package serves under its API path, as Rust types.
//!
//! The package serializes these, and the desktop app deserializes them, so the two cannot drift
//! apart. With the `ts` feature, `cargo test -p wident-horizon-api --features ts` also writes the
//! TypeScript twin of each type into the desktop app's `src/api/types`.
//!
//! Times are Unix seconds and durations are milliseconds, so neither side has to agree on a date
//! format.

use serde::{Deserialize, Serialize};

#[cfg(feature = "ts")]
use ts_rs::TS;

/// One page of a list, as a Laravel paginator serializes it. The paginator's links are left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct Page<T> {
    pub data: Vec<T>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub current_page: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_page: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub per_page: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total: u64,
}

/// How an attempt of a job ended, in the words the queue worker uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Released,
    Deleted,
    Debounced,
    MissingModels,
    Retrying,
    Failed,
}

impl Outcome {
    pub const ALL: [Self; 7] = [
        Self::Succeeded,
        Self::Released,
        Self::Deleted,
        Self::Debounced,
        Self::MissingModels,
        Self::Retrying,
        Self::Failed,
    ];

    /// The value stored in the `outcome` column and sent in a filter.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Released => "released",
            Self::Deleted => "deleted",
            Self::Debounced => "debounced",
            Self::MissingModels => "missing_models",
            Self::Retrying => "retrying",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.as_str() == value)
    }

    /// Whether the attempt ended in an error.
    pub const fn is_error(self) -> bool {
        matches!(self, Self::Retrying | Self::Failed)
    }
}

/// The dashboard's first screen: the last hour in numbers, and every queue as it is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct Overview {
    /// When the server answered.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub now: i64,
    /// Attempts that ended in the last hour, however they ended.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub processed_last_hour: u64,
    /// Attempts that ended in an error in the last hour: retried or failed for good.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub errors_last_hour: u64,
    /// Jobs that failed for good and still wait in the failed jobs table.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub failed_jobs: u64,
    /// The mean run time of the last hour's attempts.
    pub average_runtime_ms: Option<f64>,
    /// When the last attempt ended: a worker that stopped shows here as an old time.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_run_at: Option<i64>,
    /// Attempts per minute over the last hour, oldest minute first, sixty of them.
    #[cfg_attr(feature = "ts", ts(type = "Array<number>"))]
    pub throughput: Vec<u64>,
    pub queues: Vec<QueueSummary>,
}

/// A queue as it is now, with its last hour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct QueueSummary {
    pub connection: String,
    pub queue: String,
    /// `None` when the connection's driver cannot count its jobs.
    pub sizes: Option<QueueSizes>,
    /// Whether `queue:pause` stopped the workers taking its jobs, for this queue or for all of
    /// them. Only a cache store the workers share keeps this.
    #[serde(default)]
    pub paused: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub processed_last_hour: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub errors_last_hour: u64,
    pub average_runtime_ms: Option<f64>,
}

/// How many jobs a queue holds in each state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct QueueSizes {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub pending: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub delayed: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub reserved: u64,
    /// How long the oldest pending job has waited, in seconds, when the backend knows.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub wait_seconds: Option<u64>,
    /// Whether the backend only estimates the counts, as SQS does.
    pub approximate: bool,
}

/// A queue's sizes at one moment, from the snapshots the package takes on a schedule.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct QueuePoint {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub taken_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub pending: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub delayed: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub reserved: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub wait_seconds: Option<u64>,
}

/// One attempt of a job, as the worker reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct JobRun {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    /// The ID the job's dispatch returned, shared by all of its attempts.
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    pub attempt: u32,
    pub outcome: Outcome,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub duration_ms: u64,
    /// The error of the attempt that failed the job for good. A retried attempt carries none:
    /// the worker does not report it.
    pub error: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub finished_at: i64,
}

/// Every attempt of one job, and the failed job's row while it waits to be retried.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct JobDetail {
    pub job_id: String,
    pub attempts: Vec<JobRun>,
    pub failed: Option<FailedJobDetail>,
}

/// How one kind of job behaved over a window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct JobMetric {
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub runs: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub errors: u64,
    pub average_runtime_ms: Option<f64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub max_runtime_ms: Option<u64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub last_run_at: Option<i64>,
}

/// A job that failed for good, as the list shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct FailedJob {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    /// The first line of the error.
    pub message: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub failed_at: i64,
}

/// A job that failed for good, with everything the worker kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct FailedJobDetail {
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub id: u64,
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    pub error: String,
    /// The job's payload as the queue stored it.
    #[cfg_attr(feature = "ts", ts(type = "unknown"))]
    pub payload: serde_json::Value,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub failed_at: i64,
}

/// A batch of jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct Batch {
    pub id: String,
    pub name: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub total_jobs: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub pending_jobs: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub failed_jobs: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub cancelled_at: Option<i64>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub finished_at: Option<i64>,
}

/// What a write to the API did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(TS),
    ts(export, export_to = "../../../apps/desktop/src/api/types/")
)]
pub struct Done {
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_reads_back_what_it_writes() {
        for outcome in Outcome::ALL {
            assert_eq!(Outcome::parse(outcome.as_str()), Some(outcome));
            assert_eq!(serde_json::to_value(outcome).unwrap(), outcome.as_str());
        }
        assert_eq!(Outcome::parse("missing models"), None);
    }

    #[test]
    fn a_page_reads_what_a_laravel_paginator_writes() {
        let page: Page<u64> = serde_json::from_value(serde_json::json!({
            "data": [1, 2],
            "current_page": 1,
            "last_page": 3,
            "per_page": 2,
            "total": 6,
            "path": "/api/horizon/jobs",
            "links": [],
        }))
        .unwrap();

        assert_eq!(page.data, [1, 2]);
        assert_eq!(page.last_page, 3);
    }
}
