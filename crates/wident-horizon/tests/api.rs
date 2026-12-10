//! The JSON the desktop app reads.

mod common;

use common::{ChargeCard, RAN, SendReceipt, TOKEN, work, work_mail};
use laravel::testing::prelude::*;
use serde_json::Value;
use wident_horizon::FailedJob;
use wident_horizon::api::{FailedJobDetail, JobDetail, JobMetric, Overview, Page, QueueSummary};

const API: &str = "/horizon/api";

/// The response body as one of the API's types.
fn read<T: serde::de::DeserializeOwned>(body: Value) -> T {
    serde_json::from_value(body).expect("the body has the API's shape")
}

#[laravel::test(app = common::without_token)]
async fn is_not_there_without_a_token(app: Application) {
    app.get(format!("{API}/overview"))
        .token("anything")
        .await
        .assert_status(404);
}

#[laravel::test(app = common::create)]
async fn refuses_a_missing_or_wrong_token(app: Application) {
    app.get(format!("{API}/overview")).await.assert_status(401);
    app.get(format!("{API}/overview"))
        .token("wrong")
        .await
        .assert_status(401);
    app.get(format!("{API}/overview")).token(TOKEN).await.assert_ok();
}

#[laravel::test(app = common::create)]
async fn sums_up_the_last_hour_and_shows_every_watched_queue(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    SendReceipt { order: 2 }.dispatch().await?;
    ChargeCard { order: 3 }.dispatch().await?;
    work(&app).await;
    SendReceipt { order: 4 }.dispatch().on_queue("mail").await?;

    let overview: Overview = read(app.get(format!("{API}/overview")).token(TOKEN).await.assert_ok().json());

    assert_eq!(overview.processed_last_hour, 3);
    assert_eq!(overview.errors_last_hour, 1);
    assert_eq!(overview.failed_jobs, 1);
    assert_eq!(overview.throughput.len(), 60);
    assert_eq!(overview.throughput[59], 3);
    assert!(overview.last_run_at.is_some());

    let queues: Vec<(&str, &str, Option<u64>, u64)> = overview
        .queues
        .iter()
        .map(|queue| {
            (
                queue.connection.as_str(),
                queue.queue.as_str(),
                queue.sizes.map(|sizes| sizes.pending),
                queue.processed_last_hour,
            )
        })
        .collect();
    assert_eq!(
        queues,
        [("database", "default", Some(0), 3), ("database", "mail", Some(1), 0)]
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn finds_queues_by_part_of_their_name(app: Application) {
    let queues: Vec<QueueSummary> = read(
        app.get(format!("{API}/queues?search=MAI"))
            .token(TOKEN)
            .await
            .assert_ok()
            .json(),
    );

    assert_eq!(
        queues.iter().map(|queue| queue.queue.as_str()).collect::<Vec<_>>(),
        ["mail"]
    );
}

#[laravel::test(app = common::create)]
async fn searches_the_runs_by_name_outcome_and_queue(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    ChargeCard { order: 2 }.dispatch().await?;
    work(&app).await;
    SendReceipt { order: 3 }.dispatch().on_queue("mail").await?;
    work_mail(&app).await;

    let names = |page: &Page<Value>| -> Vec<String> {
        page.data
            .iter()
            .map(|run| run["name"].as_str().unwrap().rsplit("::").next().unwrap().to_owned())
            .collect()
    };

    let all: Page<Value> = read(app.get(format!("{API}/jobs")).token(TOKEN).await.assert_ok().json());
    assert_eq!(all.total, 3);

    let receipts: Page<Value> = read(app.get(format!("{API}/jobs?search=receipt")).token(TOKEN).await.json());
    assert_eq!(names(&receipts), ["SendReceipt", "SendReceipt"]);

    let errors: Page<Value> = read(app.get(format!("{API}/jobs?outcome=errors")).token(TOKEN).await.json());
    assert_eq!(names(&errors), ["ChargeCard"]);

    let declined: Page<Value> = read(app.get(format!("{API}/jobs?search=declined")).token(TOKEN).await.json());
    assert_eq!(names(&declined), ["ChargeCard"]);

    let mail: Page<Value> = read(app.get(format!("{API}/jobs?queue=mail")).token(TOKEN).await.json());
    assert_eq!(mail.total, 1);

    let paged: Page<Value> = read(
        app.get(format!("{API}/jobs?per_page=2&page=2"))
            .token(TOKEN)
            .await
            .json(),
    );
    assert_eq!((paged.data.len(), paged.last_page), (1, 2));

    app.get(format!("{API}/jobs?outcome=exploded"))
        .token(TOKEN)
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn shows_a_job_with_its_attempts_and_its_failed_row(app: Application) -> laravel::Result<()> {
    ChargeCard { order: 7 }.dispatch().await?;
    work(&app).await;
    let failed = FailedJob::query().first().await?.unwrap();

    let job: JobDetail = read(
        app.get(format!("{API}/jobs/{}", failed.job_id))
            .token(TOKEN)
            .await
            .assert_ok()
            .json(),
    );

    assert_eq!(job.attempts.len(), 1);
    assert_eq!(job.failed.unwrap().id, failed.id);

    app.get(format!("{API}/jobs/nope"))
        .token(TOKEN)
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn adds_up_each_kind_of_job(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    SendReceipt { order: 2 }.dispatch().await?;
    ChargeCard { order: 3 }.dispatch().await?;
    work(&app).await;

    let metrics: Vec<JobMetric> = read(
        app.get(format!("{API}/jobs/metrics"))
            .token(TOKEN)
            .await
            .assert_ok()
            .json(),
    );
    let rows: Vec<(String, u64, u64)> = metrics
        .iter()
        .map(|metric| {
            (
                metric.name.rsplit("::").next().unwrap().to_owned(),
                metric.runs,
                metric.errors,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [("SendReceipt".to_owned(), 2, 0), ("ChargeCard".to_owned(), 1, 1)]
    );
    assert!(metrics.iter().all(|metric| metric.average_runtime_ms.is_some()));

    let charges: Vec<JobMetric> = read(
        app.get(format!("{API}/jobs/metrics?search=Charge"))
            .token(TOKEN)
            .await
            .json(),
    );
    assert_eq!(charges.len(), 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn lists_searches_and_opens_the_failed_jobs(app: Application) -> laravel::Result<()> {
    ChargeCard { order: 41 }.dispatch().await?;
    ChargeCard { order: 42 }.dispatch().await?;
    work(&app).await;

    let failed: Page<Value> = read(app.get(format!("{API}/failed")).token(TOKEN).await.assert_ok().json());
    assert_eq!(failed.total, 2);
    assert_eq!(failed.data[0]["message"], "The card for order 42 was declined.");
    assert!(failed.data[0]["name"].as_str().unwrap().ends_with("ChargeCard"));

    let found: Page<Value> = read(
        app.get(format!("{API}/failed?search=order%2041"))
            .token(TOKEN)
            .await
            .json(),
    );
    assert_eq!(found.total, 1);

    let id = found.data[0]["id"].as_u64().unwrap();
    let detail: FailedJobDetail = read(
        app.get(format!("{API}/failed/{id}"))
            .token(TOKEN)
            .await
            .assert_ok()
            .json(),
    );
    assert!(detail.error.contains("Second line."));
    assert!(detail.payload.is_object());

    app.get(format!("{API}/failed/999999"))
        .token(TOKEN)
        .await
        .assert_status(404);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn retries_forgets_and_pauses_through_the_frameworks_commands(app: Application) -> laravel::Result<()> {
    RAN.lock().unwrap().clear();
    ChargeCard { order: 1 }.dispatch().await?;
    work(&app).await;
    let failed = FailedJob::query().first().await?.unwrap();

    app.post(format!("{API}/failed/{}/retry", failed.id))
        .token(TOKEN)
        .await
        .assert_ok();
    app.post(format!("{API}/failed/retry")).token(TOKEN).await.assert_ok();
    app.delete(format!("{API}/failed/{}", failed.id))
        .token(TOKEN)
        .await
        .assert_ok();
    app.post(format!("{API}/queues/database/mail/pause"))
        .token(TOKEN)
        .await
        .assert_ok();
    app.post(format!("{API}/queues/database/mail/continue"))
        .token(TOKEN)
        .await
        .assert_ok();
    app.post(format!("{API}/queues/database/unknown/pause"))
        .token(TOKEN)
        .await
        .assert_status(404);

    assert_eq!(
        *RAN.lock().unwrap(),
        [
            vec!["queue:retry".to_owned(), failed.job_id.clone()],
            vec!["queue:retry".to_owned(), "all".to_owned()],
            vec!["queue:forget".to_owned(), failed.job_id.clone()],
            vec!["queue:pause".to_owned(), "database:mail".to_owned()],
            vec!["queue:continue".to_owned(), "database:mail".to_owned()],
        ]
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn charts_a_queue_from_its_snapshots(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    app.command("horizon:snapshot").await.assert_successful();
    work(&app).await;
    app.travel(1.minutes());
    app.command("horizon:snapshot").await.assert_successful();

    let points: Vec<Value> = read(
        app.get(format!("{API}/queues/database/default/history?hours=1"))
            .token(TOKEN)
            .await
            .assert_ok()
            .json(),
    );

    let pending: Vec<u64> = points.iter().map(|point| point["pending"].as_u64().unwrap()).collect();
    assert_eq!(pending, [1, 0]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn lists_no_batches_when_there_are_none(app: Application) {
    let batches: Page<Value> = read(app.get(format!("{API}/batches")).token(TOKEN).await.assert_ok().json());

    assert_eq!(batches.total, 0);
}

#[laravel::test(app = common::create)]
async fn shows_which_queues_the_frameworks_pause_commands_paused(app: Application) {
    let paused = async || -> Vec<(String, bool)> {
        let queues: Vec<QueueSummary> = read(app.get(format!("{API}/queues")).token(TOKEN).await.assert_ok().json());

        queues.into_iter().map(|queue| (queue.queue, queue.paused)).collect()
    };
    let expect = |default: bool, mail: bool| vec![("default".to_owned(), default), ("mail".to_owned(), mail)];

    assert_eq!(paused().await, expect(false, false));

    app.command("queue:pause database:mail").await.assert_successful();
    assert_eq!(paused().await, expect(false, true));

    app.command("queue:continue database:mail").await.assert_successful();
    assert_eq!(paused().await, expect(false, false));

    app.command("queue:pause --all").await.assert_successful();
    assert_eq!(paused().await, expect(true, true));
}
