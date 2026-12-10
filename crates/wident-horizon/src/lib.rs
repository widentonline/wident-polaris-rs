//! A queue dashboard's server side for a Laravel Rust application.
//!
//! The package records every attempt the queue worker reports, takes a snapshot of each watched
//! queue's sizes every minute, and serves both, with the failed jobs and the batches the framework
//! keeps, as JSON behind a bearer token. The `wident-horizon` desktop app reads that API.
//!
//! Install it by registering the provider in the application's `src/app.rs`:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(wident_horizon::HorizonServiceProvider);
//! })
//! ```

mod config;
mod console;
mod control;
mod http;
mod models;
mod provider;
mod queues;
mod recorder;
mod stats;

pub use config::HorizonConfig;
pub use console::{prune_records, take_snapshots};
pub use control::{ProcessQueueControl, QueueControl};
pub use models::{FailedJob, JobBatch, JobRun, QueueSnapshot};
pub use provider::HorizonServiceProvider;
pub use queues::{Watched, sizes, watched};
pub use recorder::outcome;
pub use stats::{job_metrics, overview, per_minute, queue_summaries};
pub use wident_horizon_api as api;
