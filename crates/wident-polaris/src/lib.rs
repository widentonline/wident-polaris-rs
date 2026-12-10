//! One Polaris for every Laravel Rust application on a server.
//!
//! Polaris runs each application's queue workers, restarts them when the application is deployed,
//! sizes them to their queues, keeps what the applications' connectors report, and serves a
//! dashboard with search across every application. The applications install only the
//! `wident-polaris-connector` crate.

mod config;
mod console;
pub mod fleet;
mod http;
pub mod models;
pub mod probes;
mod provider;
mod recorder;
pub mod runner;
pub mod stats;
mod stopping;
pub mod supervisor;
pub mod upkeep;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::PreventRequestForgery;

pub use config::PolarisConfig;
pub use provider::PolarisServiceProvider;
pub use wident_polaris_api as api;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Polaris's application, before it is created: `main` runs it, and tests add to it.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(PolarisServiceProvider);
        })
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<laravel::model::Users<models::User>>();
        })
        .with_routing(|routing, _| {
            routing.web(http::web).routes(http::connectors).health("/up");
        })
        .with_middleware(|middleware, _| {
            // The API checks for itself that a signed-in browser's writes come from the dashboard:
            // the desktop app's requests carry a token and no CSRF token.
            middleware.replace(PreventRequestForgery::new().except(["api/*"]));
        })
}
