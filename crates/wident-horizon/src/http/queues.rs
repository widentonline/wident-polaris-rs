use laravel::prelude::*;
use wident_horizon_api as api;

use crate::control::QueueControl;
use crate::queues::{self, Watched};
use crate::stats;

#[laravel::query]
pub struct QueueSearch {
    /// Part of a connection's or a queue's name.
    #[validate(max_length(100))]
    pub search: Option<String>,
}

/// Every watched queue with its sizes and its last hour, narrowed by `search`.
pub async fn index(Query(query): Query<QueueSearch>) -> laravel::Result<Json<Vec<api::QueueSummary>>> {
    let mut queues = stats::queue_summaries().await?;

    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|search| !search.is_empty())
    {
        let search = search.to_lowercase();
        queues.retain(|queue| {
            queue.queue.to_lowercase().contains(&search) || queue.connection.to_lowercase().contains(&search)
        });
    }

    Ok(Json(queues))
}

#[laravel::query]
pub struct HistoryWindow {
    /// Hours back from now, at most a week.
    #[validate(between(1, 168))]
    pub hours: Option<i64>,
}

/// The queue's snapshots over the window, oldest first.
pub async fn history(
    Params((connection, queue)): Params<(String, String)>,
    Query(window): Query<HistoryWindow>,
) -> laravel::Result<Json<Vec<api::QueuePoint>>> {
    let watched = Watched { connection, queue };

    Ok(Json(stats::history(&watched, window.hours.unwrap_or(24)).await?))
}

/// A watched queue, or a 404 for one the dashboard does not show.
async fn watched(connection: String, queue: String) -> laravel::Result<Watched> {
    let watched = Watched { connection, queue };
    laravel::abort_unless(queues::watched().await?.contains(&watched), 404)?;

    Ok(watched)
}

/// Stops the workers taking jobs from the queue until it is continued.
pub async fn pause(
    Params((connection, queue)): Params<(String, String)>,
    control: Inject<dyn QueueControl>,
) -> laravel::Result<Json<api::Done>> {
    let watched = watched(connection, queue).await?;
    let printed = control
        .run(vec![
            "queue:pause".to_owned(),
            format!("{}:{}", watched.connection, watched.queue),
        ])
        .await?;

    Ok(Json(api::Done { message: printed }))
}

/// Lets the workers take jobs from a paused queue again.
pub async fn resume(
    Params((connection, queue)): Params<(String, String)>,
    control: Inject<dyn QueueControl>,
) -> laravel::Result<Json<api::Done>> {
    let watched = watched(connection, queue).await?;
    let printed = control
        .run(vec![
            "queue:continue".to_owned(),
            format!("{}:{}", watched.connection, watched.queue),
        ])
        .await?;

    Ok(Json(api::Done { message: printed }))
}
