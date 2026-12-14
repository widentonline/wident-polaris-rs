use laravel::db::Condition;
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use wident_polaris_api::{self as api, Outcome};

use super::apps::find;
use crate::fleet::Fleet;
use crate::models::{FailedJob, JobRun};
use crate::stats;

#[laravel::query]
pub struct JobSearch {
    /// One application, or all of them.
    #[validate(max_length(64))]
    pub app: Option<String>,
    /// Part of the job's name, its ID, one of its tags, or its error.
    #[validate(max_length(200))]
    pub search: Option<String>,
    /// One tag, whole: the runs of jobs about `App\Models\Order:42`.
    #[validate(max_length(255))]
    pub tag: Option<String>,
    /// `true` for only the silenced runs, which the list otherwise leaves out.
    pub silenced: Option<bool>,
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

pub fn present(value: Option<&String>) -> Option<&str> {
    value.map(|value| value.trim()).filter(|value| !value.is_empty())
}

/// The attempts that match every filter given, across the applications, newest first, a page at
/// a time.
pub async fn index(Query(query): Query<JobSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut filter: Option<Condition> = None;
    let mut and = |condition: Condition| {
        filter = Some(match filter.take() {
            Some(filter) => filter & condition,
            None => condition,
        });
    };

    if let Some(app) = present(query.app.as_ref()) {
        and(JobRun::app.eq(app));
    }
    if let Some(search) = present(query.search.as_ref()) {
        and(JobRun::name.contains(search)
            | JobRun::job_id.eq(search)
            | JobRun::tags.json_contains(search)
            | JobRun::error.contains(search));
    }
    if let Some(tag) = present(query.tag.as_ref()) {
        and(JobRun::tags.json_contains(tag));
    }
    and(JobRun::silenced.eq(query.silenced.unwrap_or(false)));
    if let Some(connection) = present(query.connection.as_ref()) {
        and(JobRun::connection.eq(connection));
    }
    if let Some(queue) = present(query.queue.as_ref()) {
        and(JobRun::queue.eq(queue));
    }
    match present(query.outcome.as_ref()) {
        Some("errors") => and(JobRun::outcome.is_in(stats::errors())),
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

/// Every attempt of one job of the application, and its failed job while it waits to be retried.
pub async fn show(
    Params((app, job_id)): Params<(String, String)>,
    fleet: Inject<Fleet>,
) -> laravel::Result<Json<api::JobDetail>> {
    let app = find(&fleet, &app)?;
    let attempts = JobRun::query()
        .filter(JobRun::app.eq(&app.name) & JobRun::job_id.eq(&job_id))
        .order_by(JobRun::attempt)
        .get()
        .await?;
    let failed = FailedJob::query()
        .filter(FailedJob::app.eq(&app.name) & FailedJob::job_id.eq(&job_id))
        .first()
        .await?;
    laravel::abort_if(attempts.is_empty() && failed.is_none(), 404)?;

    Ok(Json(api::JobDetail {
        app: app.name.clone(),
        job_id,
        attempts: attempts.iter().map(JobRun::to_api).collect(),
        failed: failed.as_ref().map(FailedJob::to_detail),
    }))
}

#[laravel::query]
pub struct MetricsWindow {
    #[validate(max_length(64))]
    pub app: Option<String>,
    #[validate(between(1, 168))]
    pub hours: Option<i64>,
    /// Part of the job's name.
    #[validate(max_length(200))]
    pub search: Option<String>,
}

/// How each kind of job behaved over the window, busiest first.
pub async fn metrics(Query(window): Query<MetricsWindow>) -> laravel::Result<Json<Vec<api::JobMetric>>> {
    Ok(Json(
        stats::job_metrics(
            present(window.app.as_ref()),
            window.hours.unwrap_or(24),
            present(window.search.as_ref()),
        )
        .await?,
    ))
}
