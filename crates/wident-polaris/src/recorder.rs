//! Keeps the attempts an application's connector reports.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use wident_polaris_api::Outcome;
use wident_polaris_api::connector::RunEvent;

use crate::fleet::AppConfig;
use crate::models::JobRun;

/// How far apart two events of one attempt may arrive.
const SAME_ATTEMPT_SECONDS: i64 = 300;

/// Writes each event as its attempt's row, or folds it into the row another event already wrote:
/// the two events of a job's failed last attempt may arrive in separate batches, moments apart.
///
/// Those two are the only events one attempt sends, and only one of them is measured: the run, and
/// the failure for good, which carries no duration. An event folds into the attempt's latest row
/// only when it is the half that row lacks. Anything else is another run: a job retried from the
/// dashboard starts again at its first attempt under the same ID, a minute later or a week later,
/// and keeps its own rows.
///
/// # Errors
///
/// Fails when the database does.
pub async fn store(config: &AppConfig, events: Vec<RunEvent>) -> laravel::Result<usize> {
    let app = config.name.as_str();
    let mut stored = 0;

    for mut event in events {
        if let Some(error) = &mut event.error {
            *error = error.chars().take(JobRun::MAX_ERROR).collect();
        }
        let finished_at = Timestamp::from_second(event.finished_at).unwrap_or_else(|_| laravel::now().timestamp());

        let since = Timestamp::from_second(event.finished_at - SAME_ATTEMPT_SECONDS).unwrap_or(finished_at);
        let existing = JobRun::query()
            .filter(
                JobRun::app.eq(app)
                    & JobRun::job_id.eq(&event.job_id)
                    & JobRun::attempt.eq(event.attempt)
                    & JobRun::finished_at.ge(since),
            )
            .order_by(JobRun::id.desc())
            .first()
            .await?
            .filter(|row| (row.duration_ms > 0) != event.duration_ms.is_some());

        match existing {
            None => {
                let silenced = event.outcome == Outcome::Succeeded && config.silences(&event.name, &event.tags);
                create!(JobRun {
                    app,
                    job_id: &event.job_id,
                    name: &event.name,
                    connection: &event.connection,
                    queue: &event.queue,
                    attempt: event.attempt,
                    outcome: event.outcome.as_str(),
                    duration_ms: event.duration_ms.unwrap_or_default(),
                    error: event.error,
                    finished_at,
                    tags: Json(event.tags),
                    silenced,
                })
                .await?;
            }
            Some(mut row) => {
                let mut merged = RunEvent {
                    job_id: row.job_id.clone(),
                    name: row.name.clone(),
                    connection: row.connection.clone(),
                    queue: row.queue.clone(),
                    attempt: row.attempt,
                    outcome: Outcome::parse(&row.outcome).unwrap_or(Outcome::Succeeded),
                    duration_ms: (row.duration_ms > 0).then_some(row.duration_ms),
                    error: row.error.clone(),
                    finished_at: row.finished_at.as_second(),
                    tags: row.tags.0.clone(),
                };
                merged.absorb(event);
                let silenced = merged.outcome == Outcome::Succeeded && config.silences(&merged.name, &merged.tags);

                update!(row {
                    outcome: merged.outcome.as_str(),
                    duration_ms: merged.duration_ms.unwrap_or_default(),
                    error: merged.error,
                    tags: Json(merged.tags),
                    silenced,
                })
                .await?;
            }
        }

        stored += 1;
    }

    Ok(stored)
}
