#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use async_trait::async_trait;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use serde_json::json;
use wident_horizon::fleet::{AppConfig, Fleet, Pool};
use wident_horizon::runner::AppRunner;

pub const SHOP_TOKEN: &str = "shop-token-0123456789";
pub const BLOG_TOKEN: &str = "blog-token-0123456789";

/// A command the fake runner was asked to run: the application, and the arguments.
type Ran = (String, Vec<String>);

/// The commands the fake runner was asked to run.
pub static RAN: LazyLock<Mutex<Vec<Ran>>> = LazyLock::new(Mutex::default);

pub fn ran(app: &str, arguments: &[&str]) -> bool {
    RAN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|(ran, args)| ran == app && args.iter().map(String::as_str).eq(arguments.iter().copied()))
}

/// Answers for the applications as their connector would: `shop` answers, `blog` is down.
pub struct FakeRunner;

#[async_trait]
impl AppRunner for FakeRunner {
    async fn run(&self, app: &AppConfig, arguments: Vec<String>) -> laravel::Result<String> {
        RAN.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((app.name.clone(), arguments.clone()));

        if app.name == "blog" {
            return Err(laravel::Error::msg("connection refused"));
        }

        let answer = match arguments.first().map(String::as_str) {
            Some("horizon:probe") => json!({
                "default_connection": "database",
                "queues": [
                    { "connection": "database", "queue": "default", "paused": false,
                      "sizes": { "pending": 3, "delayed": 0, "reserved": 1, "wait_seconds": 12, "approximate": false } },
                    { "connection": "database", "queue": "mail", "paused": true,
                      "sizes": { "pending": 0, "delayed": 0, "reserved": 0, "wait_seconds": null, "approximate": false } },
                ],
                "failed_jobs": 1,
            }),
            Some("horizon:sync") => json!({
                "failed_jobs": [{
                    "id": 7, "job_id": "job-7", "connection": "database", "queue": "default",
                    "payload": "{\"display_name\":\"App\\\\Jobs\\\\ChargeCard\"}",
                    "error": "The card was declined.\nat line 3", "failed_at": 1_765_000_000,
                }],
                "batches": [{
                    "id": "batch-1", "name": "Import", "total_jobs": 10, "pending_jobs": 2, "failed_jobs": 1,
                    "created_at": 1_765_000_000, "cancelled_at": null, "finished_at": null,
                }],
            }),
            _ => return Ok(format!("ran {}", arguments.join(" "))),
        };

        Ok(format!("some log line\n{answer}"))
    }
}

pub fn app(name: &str, token: &str, binary: PathBuf, pools: Vec<Pool>) -> AppConfig {
    AppConfig {
        name: name.to_owned(),
        dir: std::env::temp_dir(),
        binary,
        token: token.to_owned(),
        queues: Vec::new(),
        env: Default::default(),
        pools,
    }
}

pub fn pool(processes: u16) -> Pool {
    Pool {
        name: "default".to_owned(),
        connection: None,
        queues: Vec::new(),
        concurrency: 1,
        min_processes: processes,
        max_processes: processes,
        max_jobs: None,
        max_time: None,
        scale_after_wait: 30,
        stop_timeout: 5,
    }
}

pub fn fleet() -> Fleet {
    Fleet::from_apps([
        app("shop", SHOP_TOKEN, PathBuf::from("/nonexistent/shop"), vec![pool(1)]),
        app("blog", BLOG_TOKEN, PathBuf::from("/nonexistent/blog"), vec![pool(1)]),
    ])
}

/// Horizon with the two applications and the fake runner, on an in-memory SQLite database.
pub fn configure(fleet: Fleet) -> ApplicationBuilder {
    wident_horizon::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_services(move |services| {
            services.instance(fleet.clone());
            services.singleton_as(async |_| Ok(Arc::new(FakeRunner) as Arc<dyn AppRunner>));
        })
        .refresh_database()
}

pub fn create() -> Application {
    configure(fleet()).create()
}

/// Runs the probe of every application, as the tick does.
pub async fn probe_all(app: &Application) {
    wident_horizon::upkeep::probe_all(app.resolve().await, app.resolve().await, app.resolve().await).await;
}

/// Copies every application's failed jobs and batches, as the tick does.
pub async fn sync_all(app: &Application) {
    wident_horizon::upkeep::sync_all(app.resolve().await, app.resolve().await).await;
}

/// A token the API accepts.
pub async fn token(app: &Application) -> String {
    let output = app.command("token:create tests").await;
    output.assert_successful();

    output
        .output()
        .lines()
        .find_map(|line| line.strip_prefix("Token: "))
        .expect("the token is printed")
        .trim()
        .to_owned()
}
