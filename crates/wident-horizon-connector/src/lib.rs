//! Connects a Laravel Rust application to the wident-horizon server that runs its workers.
//!
//! Add [`ConnectorServiceProvider`] to the application and set `HORIZON_URL`, `HORIZON_APP` and
//! `HORIZON_APP_TOKEN`. The connector then:
//!
//! - sends every attempt the worker finishes to Horizon, a few seconds later, in batches;
//! - adds `horizon:probe` and `horizon:sync`, which Horizon runs with the application's binary to
//!   read its queues, its failed jobs and its batches;
//! - adds `horizon:deployed`, which a deploy script runs last, so Horizon restarts the
//!   application's workers on the new code.
//!
//! The connector keeps no tables and serves no routes. When Horizon is down, the application and
//! its jobs carry on: the events wait in memory, up to a limit, and go when Horizon is back.

mod buffer;
mod config;
mod console;
mod listeners;
mod models;
mod provider;
mod queues;
mod tables;

pub use buffer::{flush, pending_events};
pub use config::ConnectorConfig;
pub use provider::ConnectorServiceProvider;
