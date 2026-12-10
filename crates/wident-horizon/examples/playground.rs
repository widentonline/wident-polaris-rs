//! A small application with the package installed, to try the dashboard without one of your own.
//!
//! It keeps everything in `target/playground.sqlite` and answers on http://127.0.0.1:8010 with
//! the token `playground`. In three terminals, from the repository's root:
//!
//! ```sh
//! cargo run -p wident-horizon --example playground -- migrate
//! cargo run -p wident-horizon --example playground -- serve --port=8010
//! cargo run -p wident-horizon --example playground -- queue:work --queue=default,mail,images
//! cargo run -p wident-horizon --example playground -- playground:dispatch 200
//! cargo run -p wident-horizon --example playground -- schedule:work
//! ```
//!
//! Then add `http://127.0.0.1:8010/horizon/api` with the token `playground` in the desktop app.

use std::process::ExitCode;
use std::time::Duration;

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::foundation::{Application, ServiceProvider};
use laravel::queue::job;
use wident_horizon::HorizonServiceProvider;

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
    let root = env!("CARGO_MANIFEST_DIR");
    let database = format!("sqlite://{root}/../../target/playground.sqlite?mode=rwc");

    Application::configure()
        .with_envs([
            ("APP_NAME", "Horizon playground"),
            ("APP_ENV", "local"),
            ("APP_KEY", "base64:cGxheWdyb3VuZC1rZXktbm90LWEtc2VjcmV0LTAwMDA="),
            ("DATABASE_URL", database.as_str()),
            ("QUEUE_CONNECTION", "database"),
            // Shared with the worker, so pausing a queue from the dashboard reaches it.
            ("CACHE_STORE", "database"),
            ("HORIZON_TOKEN", "playground"),
            ("HORIZON_QUEUES", "database:mail,database:images"),
        ])
        .with_providers(|providers| {
            providers.add(HorizonServiceProvider);
            providers.add(Playground);
        })
        .with_migrations(framework_tables())
        .run()
}
