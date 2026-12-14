//! What Polaris tells the people who run the server, and when.

mod common;

use std::path::PathBuf;

use laravel::notification;
use laravel::notification::Slack;
use laravel::testing::prelude::*;
use wident_polaris::fleet::Fleet;
use wident_polaris::notifications::{Alert, Notifier, Recipient, notify};
use wident_polaris::probes::Probes;
use wident_polaris::supervisor::Supervisor;

const OPS: &str = "ops@example.com";
const HOOK: &str = "https://hooks.slack.com/services/T000/B000/test";

/// `shop`, whose `default` queue allows a wait of ten seconds; its probe reports twelve.
fn app_with_a_long_wait() -> Application {
    let mut shop = common::app("shop", PathBuf::from("/nonexistent/shop"), vec![common::pool(1)]);
    shop.waits.insert("database:default".to_owned(), 10);

    common::configure(Fleet::from_apps([shop]))
        .with_env("POLARIS_NOTIFY_MAIL", OPS)
        .with_env("POLARIS_NOTIFY_SLACK", HOOK)
        .create()
}

async fn check(app: &Application) {
    let fleet = app.resolve::<Fleet>().await;
    let probes = app.resolve::<Probes>().await;
    let supervisor = app.resolve::<Supervisor>().await;
    let notifier = app.resolve::<Notifier>().await;

    notify(&fleet, &probes, &supervisor, &notifier).await.unwrap();
}

#[laravel::test(app = app_with_a_long_wait)]
async fn tells_ops_by_mail_and_slack_of_a_job_waiting_past_its_limit(app: Application) {
    let notifications = notification::fake();
    common::probe_all(&app).await;

    check(&app).await;
    notifications.assert_nothing_sent();

    check(&app).await;
    let told = |alert: &Alert| {
        alert.app == "shop" && alert.problems == ["A job on database:default has waited 12 seconds (limit 10 seconds)"]
    };
    notifications.assert_sent_to_where::<Alert>(&Recipient::Mail(OPS.to_owned()), |sent| {
        told(sent.notification())
            && sent
                .mail()
                .is_some_and(|email| email.subject() == "[Polaris] shop needs a look")
    });
    notifications.assert_sent_to_where::<Alert>(&Recipient::Slack(HOOK.to_owned()), |sent| {
        told(sent.notification()) && sent.message::<Slack>().is_some()
    });
}
