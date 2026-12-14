#![allow(dead_code)]

use laravel::container::Registrar;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::queue::job;
use laravel::testing::prelude::*;
use wident_polaris_connector::ConnectorServiceProvider;

laravel::db::migrations!(fn queue_tables = "tests/migrations");

pub const URL: &str = "http://polaris.test";
pub const APP: &str = "shop";
pub const KEY: &str = "polaris-test-key-0123456789abcdef0123";

/// The connector's buffer is one per process, so the tests that fill it take turns.
static BUFFER_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn buffer_turn() -> tokio::sync::MutexGuard<'static, ()> {
    BUFFER_TURN.lock().await
}

/// Lets the application find the test's jobs.
struct TestJobs;

impl ServiceProvider for TestJobs {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

/// An application with the connector installed and pointed at a Polaris the tests fake, on the
/// `database` queue and an in-memory SQLite database.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_envs([
            ("QUEUE_CONNECTION", "database"),
            ("POLARIS_URL", URL),
            ("POLARIS_APP", APP),
            ("POLARIS_KEY", KEY),
        ])
        .with_providers(|providers| {
            providers.add(ConnectorServiceProvider);
            providers.add(TestJobs);
        })
        .with_migrations(queue_tables())
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

pub fn unconfigured() -> Application {
    configure().with_env("POLARIS_URL", "").create()
}

/// A job that succeeds, tagged with its order.
#[derive(laravel::queue::Queueable)]
pub struct SendReceipt {
    pub order: u64,
}

#[job]
impl SendReceipt {
    async fn handle(self, attempt: &laravel::queue::Attempt) -> laravel::Result<()> {
        wident_polaris_connector::tag(attempt, [format!("Order:{}", self.order), "receipts".to_owned()]);
        Ok(())
    }
}

/// A job that fails for good on its only try.
#[derive(laravel::queue::Queueable)]
pub struct ChargeCard {
    pub order: u64,
}

#[job(tries = 1)]
impl ChargeCard {
    async fn handle(self, attempt: &laravel::queue::Attempt) -> laravel::Result<()> {
        wident_polaris_connector::tag(attempt, [format!("Order:{}", self.order)]);
        Err(laravel::Error::msg(format!(
            "The card for order {} was declined.",
            self.order
        )))
    }
}

/// Runs the worker until the queue is empty.
pub async fn work(app: &Application) {
    app.command("queue:work --stop-when-empty").await.assert_successful();
}
