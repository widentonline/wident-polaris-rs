use laravel::prelude::*;

use crate::models::JobBatch;

#[laravel::query]
pub struct BatchSearch {
    /// Part of the batch's name, or its ID.
    #[validate(max_length(200))]
    pub search: Option<String>,
    #[validate(between(1, 200))]
    pub per_page: Option<u64>,
}

/// The batches, newest first, a page at a time.
pub async fn index(Query(query): Query<BatchSearch>) -> laravel::Result<Json<impl serde::Serialize>> {
    let mut batches = JobBatch::query();

    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|search| !search.is_empty())
    {
        batches = batches.filter(JobBatch::name.contains(search) | JobBatch::id.eq(search));
    }

    let page = batches
        .order_by(JobBatch::created_at.desc())
        .paginate(query.per_page.unwrap_or(50))
        .await?;

    Ok(Json(page.map(|batch| batch.to_api())))
}
