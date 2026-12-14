use laravel::prelude::*;
use wident_polaris_api as api;

use super::apps::find;
use super::jobs::present;
use crate::fleet::Fleet;
use crate::models::Batch;
use crate::runner::AppRunner;
use crate::upkeep;

#[laravel::query]
pub struct BatchSearch {
    #[validate(max_length(64))]
    pub app: Option<String>,
    /// Part of the batch's name, or its ID.
    #[validate(max_length(200))]
    pub search: Option<String>,
    #[validate(between(1, 200))]
    pub per_page: Option<u64>,
}

/// The batches across the applications, newest first, a page at a time.
pub async fn index(Query(query): Query<BatchSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut batches = Batch::query();

    if let Some(app) = present(query.app.as_ref()) {
        batches = batches.filter(Batch::app.eq(app));
    }
    if let Some(search) = present(query.search.as_ref()) {
        batches = batches.filter(Batch::name.contains(search) | Batch::batch_id.eq(search));
    }

    let page = batches
        .order_by(Batch::created_at.desc())
        .paginate(query.per_page.unwrap_or(50))
        .await?;

    Ok(Json(page.map(|batch| batch.to_api())))
}

/// Pushes the failed jobs of one batch back onto their queues, through the application's
/// `queue:retry-batch`, then copies its batches and failed jobs again so the lists show it.
pub async fn retry(
    Params((app, batch_id)): Params<(String, String)>,
    fleet: Inject<Fleet>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    let app = find(&fleet, &app)?;
    let batch = Batch::query()
        .filter(Batch::app.eq(&app.name) & Batch::batch_id.eq(&batch_id))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    laravel::abort_unless(batch.failed_jobs > 0, 422)?;

    runner
        .run(&app, vec!["queue:retry-batch".to_owned(), batch.batch_id.clone()])
        .await?;
    if let Err(error) = upkeep::sync(&app, &*runner).await {
        tracing::warn!(target: "wident_polaris", app = %app.name, %error, "Could not sync after retrying a batch");
    }

    let name = batch.name.as_deref().unwrap_or(&batch.batch_id);
    Ok(Json(api::Done {
        message: format!(
            "The {} failed job(s) of batch {name} of {} are back on their queues.",
            batch.failed_jobs, app.name
        ),
    }))
}
