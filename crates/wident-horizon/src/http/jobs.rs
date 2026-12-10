use laravel::db::Condition;
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use wident_horizon_api::{self as api, Outcome};

use crate::models::{FailedJob, JobRun};
use crate::stats;

#[laravel::query]
pub struct JobSearch {
    /// Part of the job's name, its ID, or its error.
    #[validate(max_length(200))]
    pub search: Option<String>,
    #[validate(max_length(64))]
    pub connection: Option<String>,
    #[validate(max_length(255))]
    pub queue: Option<String>,
    /// One outcome, or `errors` for every attempt that ended in one.
    #[validate(max_length(16))]
    pub outcome: Option<String>,
    /// Hours back from now.
    #[validate(between(1, 8760))]
    pub hours: Option<i64>,
    #[validate(between(1, 200))]
    pub per_page: Option<u64>,
}

fn present(value: Option<&String>) -> Option<&str> {
    value.map(|value| value.trim()).filter(|value| !value.is_empty())
}

/// The attempts that match every filter given, newest first, a page at a time.
pub async fn index(Query(query): Query<JobSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut filter: Option<Condition> = None;
    let mut and = |condition: Condition| {
        filter = Some(match filter.take() {
            Some(filter) => filter & condition,
            None => condition,
        });
    };

    if let Some(search) = present(query.search.as_ref()) {
        and(JobRun::name.contains(search) | JobRun::job_id.eq(search) | JobRun::error.contains(search));
    }
    if let Some(connection) = present(query.connection.as_ref()) {
        and(JobRun::connection.eq(connection));
    }
    if let Some(queue) = present(query.queue.as_ref()) {
        and(JobRun::queue.eq(queue));
    }
    match present(query.outcome.as_ref()) {
        Some("errors") => and(JobRun::outcome.is_in([Outcome::Retrying.as_str(), Outcome::Failed.as_str()])),
        Some(outcome) => {
            let outcome = Outcome::parse(outcome).ok_or_else(|| laravel::abort(422))?;
            and(JobRun::outcome.eq(outcome.as_str()));
        }
        None => {}
    }
    if let Some(hours) = query.hours {
        and(JobRun::finished_at.ge(laravel::now().minus(hours.hours()).timestamp()));
    }

    let mut runs = JobRun::query();
    if let Some(filter) = filter {
        runs = runs.filter(filter);
    }
    let page = runs
        .order_by(JobRun::finished_at.desc())
        .order_by(JobRun::id.desc())
        .paginate(query.per_page.unwrap_or(50))
        .await?;

    Ok(Json(page.map(|run| run.to_api())))
}

/// Every attempt of one job, and its failed job's row while it waits to be retried.
pub async fn show(Params(job_id): Params<String>) -> laravel::Result<Json<api::JobDetail>> {
    let attempts = JobRun::query()
        .filter(JobRun::job_id.eq(&job_id))
        .order_by(JobRun::attempt)
        .get()
        .await?;
    let failed = FailedJob::query().filter(FailedJob::job_id.eq(&job_id)).first().await?;
    laravel::abort_if(attempts.is_empty() && failed.is_none(), 404)?;

    Ok(Json(api::JobDetail {
        job_id,
        attempts: attempts.iter().map(JobRun::to_api).collect(),
        failed: failed.as_ref().map(FailedJob::to_detail),
    }))
}

#[laravel::query]
pub struct MetricsWindow {
    #[validate(between(1, 168))]
    pub hours: Option<i64>,
    /// Part of the job's name.
    #[validate(max_length(200))]
    pub search: Option<String>,
}

/// How each kind of job behaved over the window, busiest first.
pub async fn metrics(Query(window): Query<MetricsWindow>) -> laravel::Result<Json<Vec<api::JobMetric>>> {
    let search = present(window.search.as_ref());

    Ok(Json(stats::job_metrics(window.hours.unwrap_or(24), search).await?))
}
