//! Turns what the worker reports after each attempt into events for Polaris.

use laravel::event::{Event, listener};
use laravel::queue::events::{JobFailed, JobInfo, JobOutcome, JobProcessed};
use wident_polaris_api::Outcome;
use wident_polaris_api::connector::RunEvent;

use crate::{buffer, config, tags};

/// The longest error kept, in characters.
const MAX_ERROR: usize = 20_000;

/// The worker's outcome in the words the API uses.
fn outcome(outcome: JobOutcome) -> Outcome {
    match outcome {
        JobOutcome::Released => Outcome::Released,
        JobOutcome::Deleted => Outcome::Deleted,
        JobOutcome::Debounced => Outcome::Debounced,
        JobOutcome::MissingModels => Outcome::MissingModels,
        JobOutcome::Retrying => Outcome::Retrying,
        JobOutcome::Failed => Outcome::Failed,
        _ => Outcome::Succeeded,
    }
}

fn record(job: &JobInfo, outcome: Outcome, duration_ms: Option<u64>, error: Option<String>) {
    let job_id = job.id.to_string();
    // Taken whether or not Polaris is set up, so they never pile up.
    let tags = tags::take(&job_id, job.attempt);
    let config = config::current();

    if config.target().is_none() {
        return;
    }

    buffer::push(
        RunEvent {
            job_id,
            name: job.name.clone(),
            connection: job.connection.clone(),
            queue: job.queue.clone(),
            attempt: job.attempt,
            outcome,
            duration_ms,
            error,
            finished_at: laravel::now().timestamp().as_second(),
            tags,
        },
        config.buffer_limit,
    );
}

/// Records how an attempt ended and how long it took.
#[listener]
pub async fn record_attempt(event: Event<JobProcessed>) {
    let duration_ms = u64::try_from(event.duration.as_millis()).unwrap_or(u64::MAX);

    record(&event.job, outcome(event.outcome), Some(duration_ms), None);
}

/// Records the error of the attempt that failed the job for good.
#[listener]
pub async fn record_failure(event: Event<JobFailed>) {
    let error: String = event.error.to_string().chars().take(MAX_ERROR).collect();

    record(&event.job, Outcome::Failed, None, Some(error));
}
