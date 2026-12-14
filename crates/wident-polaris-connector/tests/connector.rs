//! What the connector sends to Polaris, and what its commands print for Polaris to read.

mod common;

use common::{APP, ChargeCard, KEY, SendReceipt, URL, work};
use laravel::http::client;
use laravel::testing::prelude::*;
use wident_polaris_api::Outcome;
use wident_polaris_api::Runtime;
use wident_polaris_api::connector::{
    APP_HEADER, DEPLOYED_PATH, EVENTS_PATH, EventBatch, LEAVE_PATH, Probe, Registration, RunEvent, SyncReport,
};
use wident_polaris_connector::pending_events;

fn sent_events(http: &client::HttpFake) -> Vec<RunEvent> {
    http.sent()
        .iter()
        .filter(|request| request.url().ends_with(EVENTS_PATH))
        .flat_map(|request| request.json::<EventBatch>().unwrap().events)
        .collect()
}

/// The JSON line a command printed.
fn printed<T: serde::de::DeserializeOwned>(output: &str) -> T {
    let line = output
        .lines()
        .find(|line| line.trim_start().starts_with('{'))
        .expect("a JSON line");
    serde_json::from_str(line).unwrap()
}

#[laravel::test(app = common::create)]
async fn sends_every_attempt_to_polaris(app: Application) -> laravel::Result<()> {
    let _turn = common::buffer_turn().await;
    let http = client::fake();

    SendReceipt { order: 1 }.dispatch().await?;
    ChargeCard { order: 2 }.dispatch().await?;
    work(&app).await;
    // A worker sends on its tick and once more as it stops; the test harness runs neither.
    wident_polaris_connector::flush().await?;

    http.assert_sent(|request| {
        request.url() == format!("{URL}{EVENTS_PATH}")
            && request.has_header("Authorization", &format!("Bearer {KEY}"))
            && request.has_header(APP_HEADER, APP)
    });

    let events = sent_events(&http);
    assert_eq!(events.len(), 2, "the failure folds into its attempt: {events:#?}");

    let receipt = events.iter().find(|event| event.name.ends_with("SendReceipt")).unwrap();
    assert_eq!(receipt.outcome, Outcome::Succeeded);
    assert_eq!(
        (receipt.connection.as_str(), receipt.queue.as_str(), receipt.attempt),
        ("database", "default", 1)
    );
    assert!(receipt.duration_ms.is_some());
    assert_eq!(
        receipt.tags,
        ["Order:1", "receipts"],
        "the tags the job gave its attempt"
    );

    let charge = events.iter().find(|event| event.name.ends_with("ChargeCard")).unwrap();
    assert_eq!(charge.outcome, Outcome::Failed);
    assert!(charge.duration_ms.is_some());
    assert_eq!(charge.tags, ["Order:2"], "once, though the attempt sent two events");
    assert!(
        charge
            .error
            .as_deref()
            .unwrap()
            .contains("The card for order 2 was declined.")
    );
    assert_eq!(pending_events(), 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn keeps_the_events_while_polaris_does_not_answer(app: Application) -> laravel::Result<()> {
    let _turn = common::buffer_turn().await;
    let down = client::fake().with(EVENTS_PATH, client::response().status(503));

    SendReceipt { order: 1 }.dispatch().await?;
    work(&app).await;

    assert!(wident_polaris_connector::flush().await.is_err());
    assert_eq!(sent_events(&down).len(), 1);
    assert_eq!(pending_events(), 1);
    drop(down);

    let up = client::fake();
    wident_polaris_connector::flush().await?;

    assert_eq!(sent_events(&up).len(), 1);
    assert_eq!(pending_events(), 0);

    Ok(())
}

#[laravel::test(app = common::unconfigured)]
async fn sends_nothing_until_polaris_is_configured(app: Application) -> laravel::Result<()> {
    let _turn = common::buffer_turn().await;
    let http = client::fake();

    SendReceipt { order: 1 }.dispatch().await?;
    work(&app).await;
    wident_polaris_connector::flush().await?;

    http.assert_nothing_sent();
    assert_eq!(pending_events(), 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn probes_the_queues_with_their_sizes_and_paused_state(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    SendReceipt { order: 2 }.dispatch().on_queue("mail").await?;
    app.command("queue:pause database:mail").await.assert_successful();

    let output = app.command("polaris:probe database:mail database:mail").await;
    output.assert_successful();
    let probe: Probe = printed(output.output());

    let queues: Vec<(&str, &str, bool)> = probe
        .queues
        .iter()
        .map(|queue| (queue.connection.as_str(), queue.queue.as_str(), queue.paused))
        .collect();
    assert_eq!(queues, [("database", "default", false), ("database", "mail", true)]);

    assert_eq!(probe.queues[0].sizes.unwrap().pending, 1);
    assert_eq!(probe.queues[1].sizes.unwrap().pending, 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn syncs_the_failed_jobs(app: Application) -> laravel::Result<()> {
    let _turn = common::buffer_turn().await;
    let _http = client::fake();

    ChargeCard { order: 7 }.dispatch().await?;
    work(&app).await;

    let output = app.command("polaris:sync").await;
    output.assert_successful();
    let report: SyncReport = printed(output.output());

    assert_eq!(report.failed_jobs.len(), 1);
    assert!(
        report.failed_jobs[0]
            .error
            .contains("The card for order 7 was declined.")
    );
    assert!(report.failed_jobs[0].payload.contains("ChargeCard"));

    let probe: Probe = printed(app.command("polaris:probe").await.output());
    assert_eq!(probe.failed_jobs, 1);

    wident_polaris_connector::flush().await?;

    Ok(())
}

#[laravel::test(app = common::create)]
async fn registers_the_application_on_deploy(app: Application) {
    let http = client::fake();

    app.command("polaris:deployed").await.assert_successful();

    http.assert_sent(|request| {
        let Ok(registration) = request.json::<Registration>() else {
            return false;
        };
        request.url() == format!("{URL}{DEPLOYED_PATH}")
            && request.has_header("Authorization", &format!("Bearer {KEY}"))
            && registration.app == APP
            && registration.runtime == Runtime::Rust
            && registration.dir == std::env::current_dir().unwrap().display().to_string()
            && registration.command == [std::env::current_exe().unwrap().display().to_string()]
    });
}

#[laravel::test(app = common::create)]
async fn a_deploy_polaris_refuses_fails_the_deploy_script(app: Application) {
    let _http = client::fake().with(
        DEPLOYED_PATH,
        client::response()
            .status(422)
            .json(serde_json::json!({ "message": "polaris.toml: workers[0]: `concurrency` must be at least 1" })),
    );

    let output = app.command("polaris:deployed").await;
    output.assert_exit_code(1);
    assert!(
        output.error_output().contains("concurrency"),
        "the deploy shows why: {}",
        output.error_output()
    );
}

#[laravel::test(app = common::create)]
async fn leaves_polaris_when_asked(app: Application) {
    let http = client::fake();

    app.command("polaris:leave").await.assert_successful();

    http.assert_sent(|request| request.url() == format!("{URL}{LEAVE_PATH}") && request.has_header(APP_HEADER, APP));
}
