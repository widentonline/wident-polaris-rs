use laravel::prelude::*;
use wident_horizon_api as api;

use crate::stats;

/// The last hour in numbers, and every watched queue as it is now.
pub async fn show() -> laravel::Result<Json<api::Overview>> {
    Ok(Json(stats::overview().await?))
}
