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

/// The cache key `queue:pause --all` writes. The framework keeps its keys to itself, so they are
/// repeated here, and the tests run the real commands to catch a change.
const ALL_PAUSED: &str = "laravel:queues-paused";

/// The cache key `queue:pause connection:queue` writes.
fn paused_key(watched: &Watched) -> String {
    format!("laravel:queue-paused:{}:{}", watched.connection, watched.queue)
}

/// Whether each queue is paused, in the order given, read in one call to the default cache store,
/// the one the framework's pause commands write to. A cache that cannot be read counts as not
/// paused: the dashboard still shows the queues.
pub async fn paused(queues: &[Watched]) -> Vec<bool> {
    let keys = std::iter::once(ALL_PAUSED.to_owned()).chain(queues.iter().map(paused_key));

    match laravel::cache::many::<serde_json::Value>(keys).await {
        Ok(values) => {
            let all = values.first().is_some_and(Option::is_some);
            values.iter().skip(1).map(|value| all || value.is_some()).collect()
        }
        Err(error) => {
            tracing::debug!(target: "wident_horizon", %error, "Could not read which queues are paused");
            vec![false; queues.len()]
        }
    }
}
