//! The tags a job gives the attempt it runs, until the worker reports the attempt.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use laravel::queue::Attempt;

/// Attempts that tagged themselves and have not ended yet, at most. Past it, a worker that keeps
/// tagging attempts no event ever ends drops what it held rather than grow without bound.
const MOST_PENDING: usize = 10_000;

type Key = (String, u32);

static TAGS: LazyLock<Mutex<HashMap<Key, Vec<String>>>> = LazyLock::new(Mutex::default);

/// Tags the attempt the job is running, so Polaris finds it by what it is about:
///
/// ```no_run
/// use laravel::queue::{Attempt, job};
///
/// #[derive(laravel::queue::Queueable)]
/// pub struct ShipOrder {
///     pub order_id: u64,
/// }
///
/// #[job]
/// impl ShipOrder {
///     async fn handle(self, attempt: &Attempt) {
///         wident_polaris_connector::tag(attempt, [format!("Order:{}", self.order_id)]);
///         // ...
///     }
/// }
/// ```
///
/// The tags go with the attempt's event once it ends. Tagging twice adds to the first.
pub fn tag<T: Into<String>>(attempt: &Attempt, tags: impl IntoIterator<Item = T>) {
    let mut pending = TAGS.lock().unwrap_or_else(PoisonError::into_inner);
    if pending.len() >= MOST_PENDING {
        pending.clear();
    }

    let held = pending.entry((attempt.id().to_string(), attempt.number())).or_default();
    for tag in tags {
        let tag = tag.into();
        if !held.contains(&tag) {
            held.push(tag);
        }
    }
}

/// The tags of an attempt that just ended, once: the attempt's other event, if any, carries none,
/// and Polaris keeps what the first brought.
pub(crate) fn take(job_id: &str, attempt: u32) -> Vec<String> {
    TAGS.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&(job_id.to_owned(), attempt))
        .unwrap_or_default()
}
