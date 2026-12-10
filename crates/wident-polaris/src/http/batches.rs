use laravel::prelude::*;

use super::jobs::present;
use crate::models::Batch;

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
