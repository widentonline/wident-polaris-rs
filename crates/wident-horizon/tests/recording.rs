//! What the package writes while the worker runs jobs.

mod common;

use common::{ChargeCard, SendReceipt, work, work_mail};
use laravel::testing::prelude::*;
use laravel::time::{Dates, ToSpan};
use wident_horizon::{FailedJob, JobRun, QueueSnapshot, api::Outcome};

#[laravel::test(app = common::create)]
async fn records_every_attempt_with_its_outcome_and_how_long_it_took(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    ChargeCard { order: 2 }.dispatch().await?;

    work(&app).await;

    let runs = JobRun::query().order_by(JobRun::id).get().await?;
    assert_eq!(runs.len(), 2);

    let receipt = runs.iter().find(|run| run.name.ends_with("SendReceipt")).unwrap();
    assert_eq!(receipt.outcome, Outcome::Succeeded.as_str());
    assert_eq!(receipt.attempt, 1);
    assert_eq!(receipt.connection, "database");
    assert_eq!(receipt.queue, "default");
    assert_eq!(receipt.error, None);

    let charge = runs.iter().find(|run| run.name.ends_with("ChargeCard")).unwrap();
    assert_eq!(charge.outcome, Outcome::Failed.as_str());
    assert!(
        charge
            .error
            .as_deref()
            .unwrap()
            .contains("The card for order 2 was declined.")
    );

    // The framework keeps the failed job, under the same ID the run carries.
    let failed = FailedJob::query().first().await?.unwrap();
    assert_eq!(failed.job_id, charge.job_id);

    Ok(())
}

fn switched_off() -> Application {
    common::configure().with_env("HORIZON_ENABLED", "false").create()
}

#[laravel::test(app = switched_off)]
async fn writes_nothing_while_switched_off(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;

    work(&app).await;

    assert_eq!(JobRun::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn snapshots_each_watched_queue_and_prunes_what_is_past_its_keep(app: Application) -> laravel::Result<()> {
    SendReceipt { order: 1 }.dispatch().await?;
    SendReceipt { order: 2 }.dispatch().on_queue("mail").await?;

    app.command("horizon:snapshot").await.assert_successful();

    let snapshots = QueueSnapshot::query().order_by(QueueSnapshot::queue).get().await?;
    let sizes: Vec<(&str, u64)> = snapshots.iter().map(|row| (row.queue.as_str(), row.pending)).collect();
    assert_eq!(sizes, [("default", 1), ("mail", 1)]);

    work(&app).await;
    work_mail(&app).await;
    assert_eq!(JobRun::query().count().await?, 2);

    app.travel(8.days());
    app.command("horizon:snapshot").await.assert_successful();
    app.command("horizon:prune").await.assert_successful();

    // The runs and the first snapshots are a week old; the second snapshots stay.
    assert_eq!(JobRun::query().count().await?, 0);
    assert_eq!(QueueSnapshot::query().count().await?, 2);
    assert!(
        QueueSnapshot::query()
            .filter(QueueSnapshot::taken_at.lt(laravel::now().minus(1.days()).timestamp()))
            .count()
            .await?
            == 0
    );

    Ok(())
}
