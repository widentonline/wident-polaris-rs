//! Connects a Laravel Rust application to the wident-polaris server that runs its workers.
//!
//! Add [`ConnectorServiceProvider`] to the application and set `POLARIS_URL`, `POLARIS_APP` and
//! `POLARIS_KEY`. The connector then:
//!
//! - sends every attempt the worker finishes to Polaris, a few seconds later, in batches, with the
//!   tags the job gave it through [`tag`];
//! - adds `polaris:probe` and `polaris:sync`, which Polaris runs with the application's binary to
//!   read its queues, its failed jobs and its batches;
//! - adds `polaris:deployed`, which a deploy script runs last, so Polaris restarts the
//!   application's workers on the new code.
//!
//! The connector keeps no tables and serves no routes. When Polaris is down, the application and
//! its jobs carry on: the events wait in memory, up to a limit, and go when Polaris is back.

mod buffer;
mod config;
mod console;
mod listeners;
mod models;
mod provider;
mod queues;
mod tables;
mod tags;

pub use buffer::{flush, pending_events};
pub use config::ConnectorConfig;
pub use provider::ConnectorServiceProvider;
pub use tags::tag;
