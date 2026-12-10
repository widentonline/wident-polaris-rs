//! A small application with the connector installed, to try Polaris without one of your own.
//!
//! It keeps everything in `playground.sqlite` in the folder it runs in, so two copies in two
//! folders are two applications. `polaris:deployed` registers it with Polaris, which then starts
//! its workers as the folder's `polaris.toml` says. Its own commands:
//!
//! ```sh
//! playground migrate
//! playground playground:dispatch 200
//! POLARIS_URL=http://127.0.0.1:8090 POLARIS_KEY=... POLARIS_APP=shop playground polaris:deployed
//! ```
//!
//! Polaris passes `POLARIS_URL`, `POLARIS_APP` and `POLARIS_KEY` to the workers it starts.

use std::process::ExitCode;
use std::time::Duration;

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::foundation::{Application, ServiceProvider};
use laravel::queue::job;
use wident_polaris_connector::ConnectorServiceProvider;

laravel::db::migrations!(fn framework_tables = "examples/migrations");

/// A number in `0..below`, different on every call: a demo needs no better randomness.
fn roll(below: u64) -> u64 {
    use std::hash::{BuildHasher, RandomState};

    RandomState::new().hash_one(std::time::Instant::now()) % below.max(1)
}

async fn work_for(from_ms: u64, to_ms: u64) {
    tokio::time::sleep(Duration::from_millis(from_ms + roll(to_ms - from_ms))).await;
}

/// Mails a receipt: quick, and it always works.
#[derive(laravel::queue::Queueable)]
struct SendReceipt {
    order: u64,
}

#[job(queue = "mail")]
impl SendReceipt {
    async fn handle(self) -> laravel::Result<()> {
        work_for(20, 250).await;

        Ok(())
    }
}

/// Makes thumbnails: slow, and a corrupt upload fails it for good now and then.
#[derive(laravel::queue::Queueable)]
struct ResizeImage {
    upload: u64,
}

#[job(queue = "images", tries = 1)]
impl ResizeImage {
    async fn handle(self) -> laravel::Result<()> {
        work_for(300, 1800).await;
        if roll(25) == 0 {
            return Err(laravel::Error::msg(format!(
                "Upload {} is not an image: the decoder stopped at byte 0x{:04x}.",
                self.upload,
                roll(65_536)
            )));
        }

        Ok(())
    }
}

/// Charges a card: the payment provider times out often enough to need retries.
#[derive(laravel::queue::Queueable)]
struct ChargeCard {
    order: u64,
}

#[job(tries = 3, backoff = Duration::from_secs(5))]
impl ChargeCard {
    async fn handle(self) -> laravel::Result<()> {
        work_for(80, 600).await;
        if roll(4) == 0 {
            return Err(laravel::Error::msg(format!(
                "The payment provider timed out charging order {} after 30 s.",
                self.order
            )));
        }

        Ok(())
    }
}

/// Queues `count` jobs, of every kind, on every queue.
#[command("playground:dispatch")]
async fn dispatch(
    /// How many jobs to queue.
    count: Option<u64>,
    console: &mut Console,
) -> laravel::Result<()> {
    let count = count.unwrap_or(100);

    for order in 1..=count {
        match roll(3) {
            0 => SendReceipt { order }.dispatch().await?,
            1 => ResizeImage { upload: order }.dispatch().await?,
            _ => ChargeCard { order }.dispatch().await?,
        };
    }
    console.info(format!("{count} jobs queued."));

    Ok(())
}

struct Playground;

impl ServiceProvider for Playground {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

fn main() -> ExitCode {
    let here = std::env::current_dir().unwrap_or_default();
    let database = format!("sqlite://{}/playground.sqlite?mode=rwc", here.display());
    let defaults = [
        ("APP_NAME", "Polaris playground"),
        ("APP_ENV", "local"),
        ("APP_KEY", "base64:cGxheWdyb3VuZC1rZXktbm90LWEtc2VjcmV0LTAwMDA="),
        ("DATABASE_URL", database.as_str()),
        ("QUEUE_CONNECTION", "database"),
        // Shared with the workers, so pausing a queue from Polaris reaches them.
        ("CACHE_STORE", "database"),
    ];

    Application::configure()
        .with_envs(
            defaults
                .into_iter()
                .filter(|(name, _)| std::env::var_os(name).is_none()),
        )
        .with_providers(|providers| {
            providers.add(ConnectorServiceProvider);
            providers.add(Playground);
        })
        .with_migrations(framework_tables())
        .run()
}
