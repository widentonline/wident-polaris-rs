#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use async_trait::async_trait;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use serde_json::json;
use wident_polaris::api::Runtime;
use wident_polaris::fleet::{AppConfig, Fleet, Pool};
use wident_polaris::runner::AppRunner;

/// The key the connectors sign with.
pub const KEY: &str = "polaris-test-key-0123456789abcdef0123";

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
        // A failed job the application has already let go of, and Polaris's copy has not.
        if arguments.get(1).is_some_and(|id| id == "job-gone") {
            return Err(laravel::Error::msg("No failed job matches the ID [job-gone]."));
        }

        let answer = match arguments.first().map(String::as_str) {
            Some("polaris:probe") => json!({
                "default_connection": "database",
                "queues": [
                    { "connection": "database", "queue": "default", "paused": false,
                      "sizes": { "pending": 3, "delayed": 0, "reserved": 1, "wait_seconds": 12, "approximate": false } },
                    { "connection": "database", "queue": "mail", "paused": true,
                      "sizes": { "pending": 0, "delayed": 0, "reserved": 0, "wait_seconds": null, "approximate": false } },
                ],
                "failed_jobs": 1,
            }),
            Some("polaris:sync") => json!({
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

pub fn app(name: &str, binary: PathBuf, pools: Vec<Pool>) -> AppConfig {
    AppConfig {
        name: name.to_owned(),
        runtime: Runtime::Rust,
        dir: std::env::temp_dir(),
        command: vec![binary.display().to_string()],
        queues: Vec::new(),
        env: Default::default(),
        waits: Default::default(),
        keep: Default::default(),
        silenced: Vec::new(),
        silenced_tags: Vec::new(),
        pools,
    }
}

pub fn pool(processes: u16) -> Pool {
    Pool {
        name: "default".to_owned(),
        concurrency: 1,
        min_processes: processes,
        max_processes: processes,
        scale_after_wait: 30,
        scale_after_jobs: 4,
        stop_timeout: 5,
        ..Pool::default()
    }
}

pub fn fleet() -> Fleet {
    Fleet::from_apps([
        app("shop", PathBuf::from("/nonexistent/shop"), vec![pool(1)]),
        app("blog", PathBuf::from("/nonexistent/blog"), vec![pool(1)]),
    ])
}

/// Polaris with the two applications and the fake runner, on an in-memory SQLite database.
pub fn configure(fleet: Fleet) -> ApplicationBuilder {
    wident_polaris::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("POLARIS_KEY", KEY)
        .with_env("POLARIS_ALLOWED_DIRS", allowed_dir().display().to_string())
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
    wident_polaris::upkeep::probe_all(app.resolve().await, app.resolve().await, app.resolve().await).await;
}

/// Copies every application's failed jobs and batches, as the tick does.
pub async fn sync_all(app: &Application) {
    wident_polaris::upkeep::sync_all(app.resolve().await, app.resolve().await).await;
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

/// The folder registered applications may run from in the tests.
pub fn allowed_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("polaris-apps");
    std::fs::create_dir_all(&dir).unwrap();

    dir
}
