//! What the connectors send, and what the dashboard's API answers.

mod common;

use common::KEY;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wident_polaris::api::connector::{APP_HEADER, DEPLOYED_PATH, EVENTS_PATH, LEAVE_PATH};
use wident_polaris::api::{self, Health, Outcome, Page};
use wident_polaris::fleet::Fleet;
use wident_polaris::models::{App, FailedJob, JobRun};
use wident_polaris::probes::Probes;
use wident_polaris::supervisor::Supervisor;

fn read<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn event(job_id: &str, name: &str, outcome: &str, duration: Option<u64>, error: Option<&str>) -> Value {
    json!({
        "job_id": job_id, "name": name, "connection": "database", "queue": "default", "attempt": 1,
        "outcome": outcome, "duration_ms": duration, "error": error, "finished_at": laravel::now().timestamp().as_second(),
    })
}

async fn send(app: &Application, name: &str, token: &str, events: Vec<Value>) -> TestResponse {
    app.post(EVENTS_PATH)
        .token(token)
        .header(APP_HEADER, name)
        .json(json!({ "events": events }))
        .await
}

#[laravel::test(app = common::create)]
async fn keeps_the_attempts_a_connector_sends_and_folds_a_late_failure_in(app: Application) -> laravel::Result<()> {
    send(
        &app,
        "shop",
        KEY,
        vec![
            event("a", "SendReceipt", "succeeded", Some(12), None),
            event("b", "ChargeCard", "failed", None, Some("declined")),
        ],
    )
    .await
    .assert_ok();
    send(
        &app,
        "shop",
        KEY,
        vec![event("b", "ChargeCard", "succeeded", Some(40), None)],
    )
    .await
    .assert_ok();

    let runs = JobRun::query().order_by(JobRun::job_id).get().await?;
    assert_eq!(runs.len(), 2);
    assert_eq!(
        (runs[0].app.as_str(), runs[0].outcome.as_str(), runs[0].duration_ms),
        ("shop", "succeeded", 12)
    );
    assert_eq!(runs[1].outcome, Outcome::Failed.as_str(), "a failure wins");
    assert_eq!(runs[1].duration_ms, 40, "a measured duration wins");
    assert_eq!(runs[1].error.as_deref(), Some("declined"));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_job_retried_moments_after_it_failed_keeps_runs_of_its_own(app: Application) -> laravel::Result<()> {
    // The last attempt fails: its run, then the failure for good.
    send(
        &app,
        "shop",
        KEY,
        vec![
            event("c", "ChargeCard", "failed", Some(30), Some("declined")),
            event("c", "ChargeCard", "failed", None, Some("declined")),
        ],
    )
    .await
    .assert_ok();
    // Retried from the dashboard a minute later: the first attempt again, under the same ID.
    send(
        &app,
        "shop",
        KEY,
        vec![event("c", "ChargeCard", "succeeded", Some(25), None)],
    )
    .await
    .assert_ok();

    let runs = JobRun::query().order_by(JobRun::id).get().await?;
    let seen: Vec<_> = runs
        .iter()
        .map(|run| (run.outcome.as_str(), run.duration_ms, run.error.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [("failed", 30, Some("declined")), ("succeeded", 25, None)],
        "the failure folds into its run once; the retry is a run of its own"
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn takes_events_only_signed_with_polaris_key_from_a_known_application(app: Application) {
    send(&app, "shop", "wrong-token-0123456789", vec![])
        .await
        .assert_status(401);
    send(&app, "nobody", KEY, vec![]).await.assert_status(404);
    send(&app, "shop", "", vec![]).await.assert_status(401);
}

#[laravel::test(app = common::create)]
async fn the_api_wants_a_token_or_a_signed_in_user(app: Application) {
    app.get("/api/fleet").await.assert_status(401);
    app.get("/api/fleet").token("pls_not-a-token").await.assert_status(401);

    let token = common::token(&app).await;
    app.get("/api/fleet").token(&token).await.assert_ok();
}

#[laravel::test(app = common::create)]
async fn shows_every_application_with_its_health(app: Application) {
    let token = common::token(&app).await;
    common::probe_all(&app).await;
    send(
        &app,
        "shop",
        KEY,
        vec![event("a", "SendReceipt", "succeeded", Some(5), None)],
    )
    .await
    .assert_ok();

    let fleet: api::Fleet = read(app.get("/api/fleet").token(&token).await.assert_ok().json());

    let shop = fleet.apps.iter().find(|app| app.name == "shop").unwrap();
    assert_eq!(shop.health, Health::Healthy, "{:?}", shop.problems);
    assert_eq!(
        (shop.pending, shop.longest_wait_seconds, shop.processed_last_hour),
        (3, Some(12), 1)
    );
    assert_eq!(shop.paused_queues, ["database:mail"]);

    let blog = fleet.apps.iter().find(|app| app.name == "blog").unwrap();
    assert_eq!(blog.health, Health::Down);
    assert!(blog.problems[0].contains("connection refused"), "{:?}", blog.problems);

    assert_eq!(fleet.throughput.iter().sum::<u64>(), 1);
}

#[laravel::test(app = common::create)]
async fn shows_one_applications_queues_and_workers(app: Application) {
    let token = common::token(&app).await;
    common::probe_all(&app).await;

    let overview: api::Overview = read(
        app.get("/api/apps/shop/overview")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    let queues: Vec<(&str, bool)> = overview
        .queues
        .iter()
        .map(|queue| (queue.queue.as_str(), queue.paused))
        .collect();
    assert_eq!(queues, [("default", false), ("mail", true)]);

    app.get("/api/apps/nobody/overview")
        .token(&token)
        .await
        .assert_status(404);
}

#[laravel::test(app = common::create)]
async fn searches_jobs_across_the_applications(app: Application) {
    let token = common::token(&app).await;
    send(
        &app,
        "shop",
        KEY,
        vec![
            event("a", "App\\Jobs\\SendReceipt", "succeeded", Some(5), None),
            event("b", "App\\Jobs\\ChargeCard", "failed", Some(9), Some("card declined")),
        ],
    )
    .await
    .assert_ok();
    send(
        &app,
        "blog",
        KEY,
        vec![event("c", "App\\Jobs\\ChargeCard", "succeeded", Some(7), None)],
    )
    .await
    .assert_ok();

    let names = |page: Page<api::JobRun>| -> Vec<(String, String)> {
        page.data.into_iter().map(|run| (run.app, run.job_id)).collect()
    };

    let page = read(
        app.get("/api/jobs?search=ChargeCard")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    let mut found = names(page);
    found.sort();
    assert_eq!(
        found,
        [("blog".to_owned(), "c".to_owned()), ("shop".to_owned(), "b".to_owned())]
    );

    let page = read(
        app.get("/api/jobs?search=declined&app=shop")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(names(page), [("shop".to_owned(), "b".to_owned())]);

    let page = read(
        app.get("/api/jobs?outcome=errors")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(names(page), [("shop".to_owned(), "b".to_owned())]);

    let metrics: Vec<api::JobMetric> = read(
        app.get("/api/jobs/metrics?search=Charge")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(metrics.len(), 2, "one row per application and job");
}

#[laravel::test(app = common::create)]
async fn copies_the_failed_jobs_and_retries_one_through_the_application(app: Application) {
    let token = common::token(&app).await;
    common::sync_all(&app).await;

    let page: Page<api::FailedJob> = read(
        app.get("/api/failed?search=declined")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(page.data.len(), 1);
    let failed = &page.data[0];
    assert_eq!(
        (failed.app.as_str(), failed.id, failed.name.as_str()),
        ("shop", 7, "App\\Jobs\\ChargeCard")
    );
    assert_eq!(failed.message, "The card was declined.");

    let detail: api::FailedJobDetail = read(
        app.get("/api/apps/shop/failed/7")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert!(detail.error.contains("at line 3"));

    app.post("/api/apps/shop/failed/7/retry")
        .token(&token)
        .await
        .assert_ok();
    assert!(common::ran("shop", &["queue:retry", "job-7"]));

    app.delete("/api/apps/shop/failed/7").token(&token).await.assert_ok();
    assert!(common::ran("shop", &["queue:forget", "job-7"]));

    app.post("/api/apps/blog/failed/7/retry")
        .token(&token)
        .await
        .assert_status(404);

    // A copy of a job the application no longer has: forgetting it brings the copy up to date.
    laravel::model::create!(FailedJob {
        app: "shop",
        failed_id: 8_u64,
        name: "App\\Jobs\\ChargeCard",
        job_id: "job-gone",
        connection: "database",
        queue: "default",
        payload: "{}",
        error: "The card was declined.",
        failed_at: laravel::now().timestamp(),
    })
    .await
    .expect("a stale copy");
    let done: api::Done = read(
        app.delete("/api/apps/shop/failed/8")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert!(
        done.message.contains("no longer among the failed jobs"),
        "{}",
        done.message
    );
    app.get("/api/apps/shop/failed/8")
        .token(&token)
        .await
        .assert_status(404);

    let batches: Page<api::Batch> = read(
        app.get("/api/batches?search=Import")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(batches.data.len(), 1);

    app.post("/api/apps/shop/batches/batch-1/retry")
        .token(&token)
        .await
        .assert_ok();
    assert!(common::ran("shop", &["queue:retry-batch", "batch-1"]));
    app.post("/api/apps/shop/batches/batch-nope/retry")
        .token(&token)
        .await
        .assert_status(404);
}

#[laravel::test(app = common::create)]
async fn pauses_only_a_queue_the_application_has(app: Application) {
    let token = common::token(&app).await;
    common::probe_all(&app).await;

    app.post("/api/apps/shop/queues/database/default/pause")
        .token(&token)
        .await
        .assert_ok();
    assert!(common::ran("shop", &["queue:pause", "database:default"]));

    app.post("/api/apps/shop/queues/database/nothing/pause")
        .token(&token)
        .await
        .assert_status(404);
}

#[laravel::test(app = common::create)]
async fn clears_only_a_queue_the_application_has(app: Application) {
    let token = common::token(&app).await;
    common::probe_all(&app).await;

    app.post("/api/apps/shop/queues/database/default/clear")
        .token(&token)
        .await
        .assert_ok();
    // `shop` runs Laravel Rust, whose queue:clear asks nothing; PHP's gets --force.
    assert!(common::ran("shop", &["queue:clear", "database", "--queue=default"]));

    app.post("/api/apps/shop/queues/database/nothing/clear")
        .token(&token)
        .await
        .assert_status(404);
}

#[laravel::test(app = common::create)]
async fn signs_in_with_a_password_from_user_create(app: Application) {
    let output = app.command("user:create ada@example.com --name=Ada").await;
    output.assert_successful();
    let password = output
        .output()
        .lines()
        .find_map(|line| line.strip_prefix("Password: "))
        .unwrap()
        .trim()
        .to_owned();

    app.post("/auth/login")
        .json(json!({ "email": "ada@example.com", "password": "wrong" }))
        .await
        .assert_status(422);

    let signed_in = app
        .post("/auth/login")
        .json(json!({ "email": "ada@example.com", "password": password }))
        .await;
    signed_in.assert_ok();
    let me: api::Me = read(signed_in.json());
    assert_eq!(me.name, "Ada");

    app.get("/api/fleet").with_cookies_from(&signed_in).await.assert_ok();
    app.get("/auth/me").with_cookies_from(&signed_in).await.assert_ok();

    // A signed-in browser's write must come from the dashboard's own pages.
    app.post("/api/apps/shop/restart")
        .with_cookies_from(&signed_in)
        .header("Sec-Fetch-Site", "cross-site")
        .await
        .assert_status(403);
    app.post("/api/apps/shop/restart")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok();

    let signed_out = app.post("/auth/logout").with_cookies_from(&signed_in).await;
    signed_out.assert_ok();
    app.get("/auth/me")
        .with_cookies_from(&signed_out)
        .await
        .assert_status(401);
}

/// A folder in the allowed place with a program in it, as a deploy would leave it.
fn deployed_app(name: &str) -> (String, String) {
    let dir = common::allowed_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("app");
    std::fs::write(&program, "").unwrap();

    (dir.display().to_string(), program.display().to_string())
}

fn registration(name: &str, dir: &str, program: &str, config: &str) -> Value {
    json!({ "app": name, "runtime": "rust", "dir": dir, "command": [program], "config": config })
}

#[laravel::test(app = common::create)]
async fn a_deploy_registers_the_application_and_restarts_its_workers(app: Application) -> laravel::Result<()> {
    let token = common::token(&app).await;
    let (dir, program) = deployed_app("shop2");
    let config = "[[workers]]\nqueues = ['mail']\nprocesses = 2\nmemory = 256\n";

    app.post(DEPLOYED_PATH)
        .token("wrong-key")
        .json(registration("shop2", &dir, &program, config))
        .await
        .assert_status(401);
    let refused = app
        .post(DEPLOYED_PATH)
        .token(KEY)
        .json(registration("shop2", "/etc", "/bin/sh", ""))
        .await;
    refused.assert_status(422);
    assert!(
        refused.json()["message"]
            .as_str()
            .unwrap()
            .contains("POLARIS_ALLOWED_DIRS")
    );
    let broken = app
        .post(DEPLOYED_PATH)
        .token(KEY)
        .json(registration("shop2", &dir, &program, "[[workers]]\nconcurrency = 0"))
        .await;
    broken.assert_status(422);
    assert!(broken.json()["message"].as_str().unwrap().contains("concurrency"));

    app.post(DEPLOYED_PATH)
        .token(KEY)
        .json(registration("shop2", &dir, &program, config))
        .await
        .assert_ok();

    let fleet = app.resolve::<Fleet>().await;
    let joined = fleet.get("shop2").expect("the deploy added the application");
    assert_eq!(joined.pools[0].queues, ["mail"]);
    assert_eq!(joined.pools[0].memory, Some(256));
    let row = App::query()
        .filter(App::name.eq("shop2"))
        .first()
        .await?
        .expect("kept for the next start");
    assert_eq!(row.config, config);

    let supervisor = app.resolve::<Supervisor>().await;
    let probes = app.resolve::<Probes>().await;
    supervisor.tick(&*probes);
    assert!(supervisor.deployed_at("shop2").is_some());
    assert!(supervisor.deployed_at("blog").is_none());

    let workers: Vec<api::Worker> = read(
        app.get("/api/apps/shop2/workers")
            .token(&token)
            .await
            .assert_ok()
            .json(),
    );
    assert_eq!(workers.len(), 2);
    assert!(
        workers[0].last_exit.as_deref().unwrap().contains("could not start"),
        "the program is empty"
    );

    // Polaris knows it again after a restart.
    let reloaded = wident_polaris::registry::load().await;
    assert!(reloaded.get("shop2").is_some());

    // It leaves through its connector, and another through the dashboard.
    app.post(LEAVE_PATH)
        .token(KEY)
        .header(APP_HEADER, "shop2")
        .await
        .assert_ok();
    assert!(fleet.get("shop2").is_none());
    assert!(App::query().filter(App::name.eq("shop2")).first().await?.is_none());

    app.delete("/api/apps/blog").token(&token).await.assert_ok();
    assert!(fleet.get("blog").is_none());
    app.get("/api/apps/blog/workers").token(&token).await.assert_status(404);

    Ok(())
}

fn app_with_its_own_limits() -> Application {
    let mut shop = common::app(
        "shop",
        std::path::PathBuf::from("/nonexistent/shop"),
        vec![common::pool(1)],
    );
    shop.waits.insert("database:default".to_owned(), 10);
    shop.keep = wident_polaris::fleet::Keep {
        completed: Some(3600),
        failed: None,
    };
    let blog = common::app(
        "blog",
        std::path::PathBuf::from("/nonexistent/blog"),
        vec![common::pool(1)],
    );

    common::configure(Fleet::from_apps([shop, blog])).create()
}

#[laravel::test(app = app_with_its_own_limits)]
async fn a_queue_past_the_wait_its_polaris_toml_allows_needs_a_look(app: Application) {
    let token = common::token(&app).await;
    common::probe_all(&app).await;

    let fleet: api::Fleet = read(app.get("/api/fleet").token(&token).await.assert_ok().json());

    // The probe says the oldest job of `database:default` has waited 12 seconds: past 10.
    let shop = fleet.apps.iter().find(|app| app.name == "shop").unwrap();
    assert_eq!(shop.health, Health::Degraded);
    assert_eq!(
        shop.problems,
        ["A job on database:default has waited 12 seconds (limit 10 seconds)"]
    );
}

#[laravel::test(app = app_with_its_own_limits)]
async fn keeps_each_applications_runs_as_long_as_its_polaris_toml_says(app: Application) -> laravel::Result<()> {
    use laravel::model::create;
    use laravel::time::{Dates, ToSpan};
    use wident_polaris::models::JobRun;

    let run = async |app: &str, job: &str, outcome: &str, hours_ago: i64| {
        create!(JobRun {
            app: app,
            job_id: job,
            name: "SendReceipt",
            connection: "database",
            queue: "default",
            attempt: 1_u32,
            outcome: outcome,
            duration_ms: 5_u64,
            error: None::<String>,
            finished_at: laravel::now().minus(hours_ago.hours()).timestamp(),
            tags: laravel::db::Json(Vec::<String>::new()),
            silenced: false,
        })
        .await
    };
    run("shop", "shop-old-success", "succeeded", 2).await?;
    run("shop", "shop-new-success", "succeeded", 0).await?;
    run("shop", "shop-old-failure", "failed", 2).await?;
    run("blog", "blog-old-success", "succeeded", 2).await?;
    run("blog", "blog-ancient", "succeeded", 200).await?;

    wident_polaris::upkeep::prune(&*app.resolve::<Fleet>().await).await?;

    let mut kept = JobRun::query().pluck(JobRun::job_id).await?;
    kept.sort();
    // `shop` keeps a success an hour and a failure the default week; `blog` has no `keep`.
    assert_eq!(kept, ["blog-old-success", "shop-new-success", "shop-old-failure"]);

    Ok(())
}

fn app_that_silences() -> Application {
    let mut shop = common::app(
        "shop",
        std::path::PathBuf::from("/nonexistent/shop"),
        vec![common::pool(1)],
    );
    shop.silenced = vec!["Heartbeat".to_owned()];
    shop.silenced_tags = vec!["noisy".to_owned()];

    common::configure(Fleet::from_apps([shop])).create()
}

fn tagged(job_id: &str, name: &str, outcome: &str, tags: &[&str]) -> Value {
    let mut event = event(job_id, name, outcome, Some(5), None);
    event["tags"] = json!(tags);
    event
}

#[laravel::test(app = app_that_silences)]
async fn finds_jobs_by_tag_and_leaves_silenced_successes_out(app: Application) {
    let token = common::token(&app).await;
    send(
        &app,
        "shop",
        KEY,
        vec![
            tagged("a", "ShipOrder", "succeeded", &["App\\Models\\Order:42", "shipping"]),
            tagged("b", "ShipOrder", "succeeded", &["App\\Models\\Order:7"]),
            tagged("c", "Heartbeat", "succeeded", &[]),
            tagged("d", "Heartbeat", "failed", &[]),
            tagged("e", "Prune", "succeeded", &["noisy"]),
        ],
    )
    .await
    .assert_ok();

    let ids = |page: Value| -> Vec<String> {
        let mut ids: Vec<String> = page["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["job_id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let jobs = async |query: &str| {
        ids(app
            .get(format!("/api/jobs?{query}"))
            .token(&token)
            .await
            .assert_ok()
            .json())
    };

    assert_eq!(
        jobs("").await,
        ["a", "b", "d"],
        "a silenced job shows only when it fails"
    );
    assert_eq!(jobs("silenced=true").await, ["c", "e"]);
    assert_eq!(
        jobs("tag=App%5CModels%5COrder%3A42").await,
        ["a"],
        "a tag matches whole"
    );
    assert_eq!(jobs("tag=App%5CModels%5COrder").await, Vec::<String>::new());
    assert_eq!(jobs("search=shipping").await, ["a"], "the search reads the tags too");

    let run: api::JobRun =
        read(app.get("/api/jobs?tag=shipping").token(&token).await.assert_ok().json()["data"][0].clone());
    assert_eq!(run.tags, ["App\\Models\\Order:42", "shipping"]);
    assert!(!run.silenced);
}
