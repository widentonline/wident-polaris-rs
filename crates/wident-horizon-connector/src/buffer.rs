//! The events the worker finished, waiting to go to Horizon.
//!
//! The listeners add to the buffer inside the worker, after each attempt, and a tick sends what it
//! holds every few seconds and once more when the worker stops. Nothing here waits on Horizon
//! while a job runs.

use std::sync::{Mutex, PoisonError};

use laravel::http::client;
use laravel::time::ToSpan;
use wident_horizon_api::connector::{APP_HEADER, EVENTS_PATH, EventBatch, RunEvent};

use crate::config;

static BUFFER: Mutex<Vec<RunEvent>> = Mutex::new(Vec::new());

/// The most events one request carries.
const BATCH: usize = 500;

/// Adds an event, folding it into the one already waiting for the same attempt. Past `limit`, the
/// oldest events go, with a warning.
pub fn push(event: RunEvent, limit: usize) {
    let mut buffer = BUFFER.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some(waiting) = buffer.iter_mut().rev().find(|waiting| waiting.same_attempt(&event)) {
        waiting.absorb(event);
        return;
    }

    buffer.push(event);
    trim(&mut buffer, limit);
}

fn trim(buffer: &mut Vec<RunEvent>, limit: usize) {
    let over = buffer.len().saturating_sub(limit.max(1));

    if over > 0 {
        buffer.drain(..over);
        tracing::warn!(target: "wident_horizon", dropped = over, "Horizon did not answer, so the oldest job events were dropped");
    }
}

/// How many events wait to be sent.
pub fn pending_events() -> usize {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner).len()
}

/// Sends every waiting event to Horizon, in batches. Events that do not go stay for the next
/// flush, ahead of newer ones.
///
/// # Errors
///
/// Returns the error of the batch that could not be sent.
pub async fn flush() -> laravel::Result<()> {
    let config = config::current();
    let Some(target) = config.target() else {
        BUFFER.lock().unwrap_or_else(PoisonError::into_inner).clear();
        return Ok(());
    };

    loop {
        let events: Vec<RunEvent> = {
            let mut buffer = BUFFER.lock().unwrap_or_else(PoisonError::into_inner);
            let take = buffer.len().min(BATCH);
            buffer.drain(..take).collect()
        };

        if events.is_empty() {
            return Ok(());
        }

        let sent = client::post(format!("{}{EVENTS_PATH}", target.url))
            .token(&target.token)
            .header(APP_HEADER, &target.app)
            .timeout(10.seconds())
            .json(EventBatch { events: events.clone() })
            .send()
            .await;

        let failure = match sent {
            Ok(response) if response.successful() => continue,
            Ok(response) => format!("Horizon answered {}", response.status()),
            Err(error) => error.to_string(),
        };

        let mut buffer = BUFFER.lock().unwrap_or_else(PoisonError::into_inner);
        let newer = std::mem::take(&mut *buffer);
        *buffer = events;
        buffer.extend(newer);
        trim(&mut buffer, config.buffer_limit);

        return Err(laravel::Error::msg(format!(
            "Could not send job events to Horizon: {failure}"
        )));
    }
}
