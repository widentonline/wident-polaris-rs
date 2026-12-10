#![allow(dead_code)]

use std::sync::{Arc, LazyLock, Mutex};

use async_trait::async_trait;
use laravel::container::Registrar;
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::queue::job;
use laravel::testing::prelude::*;
use wident_horizon::{HorizonServiceProvider, QueueControl};

laravel::db::migrations!(fn queue_tables = "tests/migrations");

pub const TOKEN: &str = "test-token-0123456789";

/// The commands the API asked the fake [`QueueControl`] to run, in order.
pub static RAN: LazyLock<Mutex<Vec<Vec<String>>>> = LazyLock::new(Mutex::default);

/// Records what it is asked to run instead of running the application's binary.
pub struct RecordingControl;

#[async_trait]
impl QueueControl for RecordingControl {
    async fn run(&self, arguments: Vec<String>) -> laravel::Result<String> {
        RAN.lock().unwrap().push(arguments.clone());

        Ok(format!("ran {}", arguments.join(" ")))
    }
}

/// Lets the application find the test's jobs.
struct TestJobs;

impl ServiceProvider for TestJobs {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

/// An application with the package installed, the `database` queue, and the fake control, on an
/// in-memory SQLite database, or on the one `HORIZON_TEST_DATABASE_URL` names.
pub fn configure() -> ApplicationBuilder {
    let database = std::env::var("HORIZON_TEST_DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());

    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", database)
        .with_envs([
            ("QUEUE_CONNECTION", "database"),
            ("HORIZON_TOKEN", TOKEN),
            ("HORIZON_QUEUES", "database:mail"),
        ])
        .with_providers(|providers| {
            providers.add(HorizonServiceProvider);
            providers.add(TestJobs);
        })
        .with_migrations(queue_tables())
        .with_services(|services| {
            services.singleton_as(async |_| Ok(Arc::new(RecordingControl) as Arc<dyn QueueControl>));
        })
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

pub fn without_token() -> Application {
    configure().with_env("HORIZON_TOKEN", "").create()
}

/// A job that succeeds.
#[derive(laravel::queue::Queueable)]
pub struct SendReceipt {
    pub order: u64,
}

#[job]
impl SendReceipt {
    async fn handle(self) -> laravel::Result<()> {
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
    async fn handle(self) -> laravel::Result<()> {
        Err(laravel::Error::msg(format!(
            "The card for order {} was declined.\nSecond line.",
            self.order
        )))
    }
}

/// Runs the worker until the queue is empty.
pub async fn work(app: &Application) {
    app.command("queue:work --stop-when-empty").await;
}

/// Runs the worker on the `mail` queue until it is empty.
pub async fn work_mail(app: &Application) {
    app.command("queue:work --queue=mail --stop-when-empty").await;
}
