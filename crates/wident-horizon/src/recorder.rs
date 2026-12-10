//! Writes a row for every attempt the worker reports.
//!
//! The listeners run inside the worker, after each attempt. A failure to write is logged and
//! dropped: the dashboard missing a row is better than the worker treating its job as failed.

use laravel::event::{Event, listener};
use laravel::model::{create, update};
use laravel::queue::events::{JobFailed, JobInfo, JobOutcome, JobProcessed};
use wident_horizon_api::Outcome;

use crate::config::HorizonConfig;
use crate::models::JobRun;

/// The worker's outcome in the words the API uses.
pub fn outcome(outcome: JobOutcome) -> Outcome {
    match outcome {
        JobOutcome::Succeeded => Outcome::Succeeded,
        JobOutcome::Released => Outcome::Released,
        JobOutcome::Deleted => Outcome::Deleted,
        JobOutcome::Debounced => Outcome::Debounced,
        JobOutcome::MissingModels => Outcome::MissingModels,
        JobOutcome::Retrying => Outcome::Retrying,
        JobOutcome::Failed => Outcome::Failed,
        _ => Outcome::Succeeded,
    }
}

fn enabled() -> bool {
    laravel::config().section::<HorizonConfig>().enabled
}

/// Records how an attempt ended and how long it took.
#[listener]
pub async fn record_attempt(event: Event<JobProcessed>) {
    if !enabled() {
        return;
    }

    if let Err(error) = store(
        &event.job,
        Some(outcome(event.outcome)),
        Some(event.duration.as_millis()),
        None,
    )
    .await
    {
        tracing::warn!(target: "wident_horizon", job = %event.job.name, %error, "Could not record a job run");
    }
}

/// Keeps the error of the attempt that failed the job for good on that attempt's row.
#[listener]
pub async fn record_failure(event: Event<JobFailed>) {
    if !enabled() {
        return;
    }

    let error: String = event.error.to_string().chars().take(JobRun::MAX_ERROR).collect();

    if let Err(error) = store(&event.job, Some(Outcome::Failed), None, Some(error)).await {
        tracing::warn!(target: "wident_horizon", job = %event.job.name, %error, "Could not record a job failure");
    }
}

/// Creates the attempt's row, or fills in what the other event already wrote. The two events for
/// the last attempt of a failed job arrive one after the other, in either order.
async fn store(
    job: &JobInfo,
    outcome: Option<Outcome>,
    duration_ms: Option<u128>,
    error: Option<String>,
) -> laravel::Result<()> {
    let job_id = job.id.to_string();
    let duration_ms = duration_ms.map(|ms| u64::try_from(ms).unwrap_or(u64::MAX));
    let finished_at = laravel::now().timestamp();

    let existing = JobRun::query()
        .filter(JobRun::job_id.eq(&job_id) & JobRun::attempt.eq(job.attempt))
        .first()
        .await?;

    let Some(mut row) = existing else {
        create!(JobRun {
            job_id: &job_id,
            name: &job.name,
            connection: &job.connection,
            queue: &job.queue,
            attempt: job.attempt,
            outcome: outcome.unwrap_or(Outcome::Succeeded).as_str(),
            duration_ms: duration_ms.unwrap_or_default(),
            error,
            finished_at,
        })
        .await?;

        return Ok(());
    };

    // A failure wins over whatever the other event said, and so does a measured duration.
    let outcome = if row.outcome == Outcome::Failed.as_str() {
        Some(Outcome::Failed)
    } else {
        outcome
    };

    update!(row {
        outcome: outcome.map_or_else(|| row.outcome.clone(), |outcome| outcome.as_str().to_owned()),
        duration_ms: duration_ms.unwrap_or(row.duration_ms),
        error: error.or_else(|| row.error.clone()),
    })
    .await?;

    Ok(())
}
