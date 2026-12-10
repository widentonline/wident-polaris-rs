use laravel::db::Condition;
use laravel::prelude::*;
use wident_horizon_api as api;

use crate::control::QueueControl;
use crate::models::FailedJob;

#[laravel::query]
pub struct FailedSearch {
    /// Part of the error, the payload (which names the job), or the job's ID.
    #[validate(max_length(200))]
    pub search: Option<String>,
    #[validate(max_length(64))]
    pub connection: Option<String>,
    #[validate(max_length(255))]
    pub queue: Option<String>,
    #[validate(between(1, 200))]
    pub per_page: Option<u64>,
}

/// The jobs that failed for good, newest first, a page at a time.
pub async fn index(Query(query): Query<FailedSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut conditions: Vec<Condition> = Vec::new();
    let trimmed = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };

    if let Some(search) = trimmed(&query.search) {
        conditions.push(
            FailedJob::error.contains(&search) | FailedJob::payload.contains(&search) | FailedJob::job_id.eq(&search),
        );
    }
    if let Some(connection) = trimmed(&query.connection) {
        conditions.push(FailedJob::connection.eq(connection));
    }
    if let Some(queue) = trimmed(&query.queue) {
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

async fn find(id: u64) -> laravel::Result<FailedJob> {
    FailedJob::query()
        .filter(FailedJob::id.eq(id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// One failed job, with its whole error and payload.
pub async fn show(Params(id): Params<u64>) -> laravel::Result<Json<api::FailedJobDetail>> {
    Ok(Json(find(id).await?.to_detail()))
}

/// Pushes the job back onto its queue, through the framework's `queue:retry`.
pub async fn retry(Params(id): Params<u64>, control: Inject<dyn QueueControl>) -> laravel::Result<Json<api::Done>> {
    let job = find(id).await?;
    let printed = control.run(vec!["queue:retry".to_owned(), job.job_id]).await?;

    Ok(Json(api::Done { message: printed }))
}

/// Pushes every failed job back onto its queue.
pub async fn retry_all(control: Inject<dyn QueueControl>) -> laravel::Result<Json<api::Done>> {
    let printed = control.run(vec!["queue:retry".to_owned(), "all".to_owned()]).await?;

    Ok(Json(api::Done { message: printed }))
}

/// Deletes the failed job without running it again, through the framework's `queue:forget`.
pub async fn forget(Params(id): Params<u64>, control: Inject<dyn QueueControl>) -> laravel::Result<Json<api::Done>> {
    let job = find(id).await?;
    let printed = control.run(vec!["queue:forget".to_owned(), job.job_id]).await?;

    Ok(Json(api::Done { message: printed }))
}
