use laravel::db::Condition;
use laravel::prelude::*;
use wident_polaris_api as api;

use super::apps::find;
use super::jobs::present;
use crate::fleet::{AppConfig, Fleet};
use crate::models::FailedJob;
use crate::runner::AppRunner;
use crate::upkeep;

#[laravel::query]
pub struct FailedSearch {
    #[validate(max_length(64))]
    pub app: Option<String>,
    /// Part of the error, the job's name or payload, or the job's ID.
    #[validate(max_length(200))]
    pub search: Option<String>,
    #[validate(max_length(64))]
    pub connection: Option<String>,
    #[validate(max_length(255))]
    pub queue: Option<String>,
    #[validate(between(1, 200))]
    pub per_page: Option<u64>,
}

/// The jobs that failed for good, across the applications, newest first, a page at a time.
pub async fn index(Query(query): Query<FailedSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut conditions: Vec<Condition> = Vec::new();

    if let Some(app) = present(query.app.as_ref()) {
        conditions.push(FailedJob::app.eq(app));
    }
    if let Some(search) = present(query.search.as_ref()) {
        conditions.push(
            FailedJob::error.contains(search)
                | FailedJob::name.contains(search)
                | FailedJob::payload.contains(search)
                | FailedJob::job_id.eq(search),
        );
    }
    if let Some(connection) = present(query.connection.as_ref()) {
        conditions.push(FailedJob::connection.eq(connection));
    }
    if let Some(queue) = present(query.queue.as_ref()) {
        conditions.push(FailedJob::queue.eq(queue));
    }

    let mut failed = FailedJob::query();
    for condition in conditions {
        failed = failed.filter(condition);
    }
    let page = failed
        .order_by(FailedJob::failed_at.desc())
        .order_by(FailedJob::id.desc())
        .paginate(query.per_page.unwrap_or(50))
        .await?;

    Ok(Json(page.map(|job| job.to_api())))
}

async fn find_failed(app: &AppConfig, id: u64) -> laravel::Result<FailedJob> {
    FailedJob::query()
        .filter(FailedJob::app.eq(&app.name) & FailedJob::failed_id.eq(id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// One failed job, with its whole error and payload.
pub async fn show(
    Params((app, id)): Params<(String, u64)>,
    fleet: Inject<Fleet>,
) -> laravel::Result<Json<api::FailedJobDetail>> {
    let app = find(&fleet, &app)?;

    Ok(Json(find_failed(&app, id).await?.to_detail()))
}

/// Runs one of the framework's failed-job commands in the application, then copies its failed
/// jobs again so the list shows the change.
/// The framework's commands report on stderr, which Polaris does not show, so the answer says
/// what was done in its own words.
async fn run(
    app: &AppConfig,
    runner: &dyn AppRunner,
    arguments: Vec<String>,
    done: String,
) -> laravel::Result<Json<api::Done>> {
    runner.run(app, arguments).await?;
    if let Err(error) = upkeep::sync(app, runner).await {
        tracing::warn!(target: "wident_polaris", app = %app.name, %error, "Could not sync after a change to the failed jobs");
    }

    Ok(Json(api::Done { message: done }))
}

/// Pushes the job back onto its queue, through the application's `queue:retry`.
pub async fn retry(
    Params((app, id)): Params<(String, u64)>,
    fleet: Inject<Fleet>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    let app = find(&fleet, &app)?;
    let job = find_failed(&app, id).await?;

    let done = format!("{} of {} is back on its queue.", job.name, app.name);

    run(&app, &*runner, vec!["queue:retry".to_owned(), job.job_id], done).await
}

/// Pushes every failed job of the application back onto its queue.
pub async fn retry_all(
    Params(app): Params<String>,
    fleet: Inject<Fleet>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    let app = find(&fleet, &app)?;

    let done = format!("Every failed job of {} is back on its queue.", app.name);

    run(&app, &*runner, vec!["queue:retry".to_owned(), "all".to_owned()], done).await
}

/// Deletes the failed job without running it again, through the application's `queue:forget`.
pub async fn forget(
    Params((app, id)): Params<(String, u64)>,
    fleet: Inject<Fleet>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    let app = find(&fleet, &app)?;
    let job = find_failed(&app, id).await?;

    let done = format!("{} of {} is forgotten.", job.name, app.name);

    run(&app, &*runner, vec!["queue:forget".to_owned(), job.job_id], done).await
}
