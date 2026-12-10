//! Which queues the dashboard shows, and how full each one is now.

use laravel::config::queue::ConnectionConfig;
use laravel::db;
use laravel::model::Model;
use laravel::time::{Dates, ToSpan};
use wident_horizon_api as api;

use crate::config::HorizonConfig;
use crate::models::JobRun;

/// A queue on a connection.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Watched {
    pub connection: String,
    pub queue: String,
}

/// The default connection's default queue, the queues `HORIZON_QUEUES` names, and every queue a
/// job ran on in the last day, each once, sorted.
///
/// Only the default connection: the framework's configuration lists a connection for every driver,
/// used or not, and a dashboard of empty Redis and SQS queues would say nothing.
pub async fn watched() -> laravel::Result<Vec<Watched>> {
    let config = laravel::config();
    let mut queues: Vec<Watched> = Vec::new();

    if let Some(connection) = config.queue.connections.get(&config.queue.default)
        && !matches!(connection, ConnectionConfig::Sync | ConnectionConfig::Discard)
    {
        queues.push(Watched {
            connection: config.queue.default.clone(),
            queue: connection.queue().to_owned(),
        });
    }

    for (connection, queue) in config.section::<HorizonConfig>().named_queues() {
        queues.push(Watched { connection, queue });
    }

    #[derive(db::FromRow)]
    struct Seen {
        connection: String,
        queue: String,
    }

    let since = laravel::now().minus(1.days()).timestamp();
    let seen: Vec<Seen> = db::table(JobRun::META.table)
        .select((JobRun::connection, JobRun::queue))
        .filter(JobRun::finished_at.ge(since))
        .distinct()
        .get()
        .await?;
    queues.extend(seen.into_iter().map(|seen| Watched {
        connection: seen.connection,
        queue: seen.queue,
    }));

    queues.retain(|watched| !watched.queue.is_empty());
    queues.sort();
    queues.dedup();

    Ok(queues)
}

/// How many jobs the queue holds now, or `None` when its driver cannot count them or the
/// connection is not one the application has.
pub async fn sizes(watched: &Watched) -> Option<api::QueueSizes> {
    let sizes = laravel::queue::manager()
        .sizes(&watched.connection, &watched.queue)
        .await
        .inspect_err(|error| {
            tracing::debug!(target: "wident_horizon", connection = %watched.connection, queue = %watched.queue, %error, "Could not size a queue");
        })
        .ok()
        .flatten()?;
    let now = laravel::now().timestamp().as_second();

    Some(api::QueueSizes {
        pending: sizes.pending,
        delayed: sizes.delayed,
        reserved: sizes.reserved,
        wait_seconds: sizes
            .oldest_pending
            .map(|at| u64::try_from(now - at.as_second()).unwrap_or_default()),
        approximate: sizes.approximate,
    })
}
