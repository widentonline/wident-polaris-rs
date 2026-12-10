//! The framework's failed jobs and batches, read from wherever the queue configuration keeps them.

use laravel::config::queue::FailedJobs;
use laravel::db::{self, Builder};
use laravel::time::{Dates, ToSpan};

use crate::models::{FailedJob, JobBatch};

/// The most failed jobs one sync carries, newest first.
const MAX_FAILED: u64 = 5000;

/// How far back a sync reaches for batches.
const BATCH_DAYS: i64 = 7;

fn on(connection: Option<&str>, table: &str) -> laravel::Result<Builder> {
    Ok(match connection {
        Some(connection) => db::connection(connection)?.table(table),
        None => db::table(table),
    })
}

/// The failed jobs table, or `None` when the application keeps no failed jobs.
fn failed_table() -> laravel::Result<Option<Builder>> {
    match &laravel::config().queue.failed {
        FailedJobs::Database(failed) => on(failed.connection.as_deref(), &failed.table).map(Some),
        _ => Ok(None),
    }
}

/// How many failed jobs wait to be retried.
pub async fn failed_count() -> laravel::Result<u64> {
    match failed_table()? {
        Some(table) => table.count().await,
        None => Ok(0),
    }
}

/// The failed jobs, newest first, up to a limit.
pub async fn failed_jobs() -> laravel::Result<Vec<FailedJob>> {
    let Some(table) = failed_table()? else {
        return Ok(Vec::new());
    };

    table
        .select((
            FailedJob::id,
            FailedJob::job_id,
            FailedJob::connection,
            FailedJob::queue,
            FailedJob::payload,
            FailedJob::error,
            FailedJob::failed_at,
        ))
        .order_by(FailedJob::id.desc())
        .limit(MAX_FAILED)
        .get()
        .await
}

/// The batches created in the last days, newest first. An application without the batches table
/// has none.
pub async fn batches() -> laravel::Result<Vec<JobBatch>> {
    let config = &laravel::config().queue.batches;
    let since = laravel::now().minus(BATCH_DAYS.days());
    let table = on(config.connection.as_deref(), &config.table)?;

    let rows = table
        .select((
            JobBatch::id,
            JobBatch::name,
            JobBatch::total_jobs,
            JobBatch::pending_jobs,
            JobBatch::failed_jobs,
            JobBatch::created_at,
            JobBatch::cancelled_at,
            JobBatch::finished_at,
        ))
        .filter(JobBatch::created_at.ge(since))
        .order_by(JobBatch::created_at.desc())
        .get()
        .await;

    rows.or_else(|error| {
        tracing::debug!(target: "wident_horizon", %error, "Could not read the job batches");
        Ok(Vec::new())
    })
}
