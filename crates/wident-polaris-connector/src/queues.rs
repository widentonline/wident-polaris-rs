//! How full each queue is now, and whether it is paused.

use laravel::config::queue::ConnectionConfig;
use wident_polaris_api::QueueSizes;
use wident_polaris_api::connector::ProbedQueue;

/// A queue on a connection.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Queue {
    pub connection: String,
    pub queue: String,
}

impl Queue {
    /// Reads `connection:queue`, or a bare queue on the default connection.
    pub fn parse(value: &str) -> Option<Self> {
        let (connection, queue) = match value.trim().split_once(':') {
            Some((connection, queue)) => (connection.trim().to_owned(), queue.trim().to_owned()),
            None => (laravel::config().queue.default.clone(), value.trim().to_owned()),
        };

        (!connection.is_empty() && !queue.is_empty()).then_some(Self { connection, queue })
    }
}

/// The default connection's default queue, unless the connection runs jobs on the spot or drops
/// them.
pub fn default_queue() -> Option<Queue> {
    let config = laravel::config();
    let connection = config.queue.connections.get(&config.queue.default)?;

    if matches!(connection, ConnectionConfig::Sync | ConnectionConfig::Discard) {
        return None;
    }

    Some(Queue {
        connection: config.queue.default.clone(),
        queue: connection.queue().to_owned(),
    })
}

/// How many jobs the queue holds now, or `None` when its driver cannot count them or the
/// connection is not one the application has.
pub async fn sizes(queue: &Queue) -> Option<QueueSizes> {
    let sizes = laravel::queue::manager()
        .sizes(&queue.connection, &queue.queue)
        .await
        .inspect_err(|error| {
            tracing::debug!(target: "wident_polaris", connection = %queue.connection, queue = %queue.queue, %error, "Could not size a queue");
        })
        .ok()
        .flatten()?;
    let now = laravel::now().timestamp().as_second();

    Some(QueueSizes {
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
fn paused_key(queue: &Queue) -> String {
    format!("laravel:queue-paused:{}:{}", queue.connection, queue.queue)
}

/// Whether each queue is paused, in the order given, read in one call to the default cache store,
/// the one the framework's pause commands write to. A cache that cannot be read counts as not
/// paused.
pub async fn paused(queues: &[Queue]) -> Vec<bool> {
    let keys = std::iter::once(ALL_PAUSED.to_owned()).chain(queues.iter().map(paused_key));

    match laravel::cache::many::<serde_json::Value>(keys).await {
        Ok(values) => {
            let all = values.first().is_some_and(Option::is_some);
            values.iter().skip(1).map(|value| all || value.is_some()).collect()
        }
        Err(error) => {
            tracing::debug!(target: "wident_polaris", %error, "Could not read which queues are paused");
            vec![false; queues.len()]
        }
    }
}

/// Every queue asked for and the default one, each once, as they are now.
pub async fn probe(asked: &[String]) -> Vec<ProbedQueue> {
    let mut queues: Vec<Queue> = default_queue()
        .into_iter()
        .chain(asked.iter().filter_map(|value| Queue::parse(value)))
        .collect();
    queues.sort();
    queues.dedup();

    let paused = paused(&queues).await;
    let mut probed = Vec::with_capacity(queues.len());

    for (queue, paused) in queues.into_iter().zip(paused) {
        probed.push(ProbedQueue {
            sizes: sizes(&queue).await,
            connection: queue.connection,
            queue: queue.queue,
            paused,
        });
    }

    probed
}
