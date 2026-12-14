use laravel::prelude::*;
use wident_polaris_api::{self as api, Runtime};

use super::apps::find;
use crate::fleet::{AppConfig, Fleet};
use crate::probes::Probes;
use crate::runner::AppRunner;
use crate::stats;
use crate::upkeep;

#[laravel::query]
pub struct QueueSearch {
    /// Part of a connection's or a queue's name.
    #[validate(max_length(100))]
    pub search: Option<String>,
}

/// The application's queues with their sizes and their last hour, narrowed by `search`.
pub async fn index(
    Params(app): Params<String>,
    Query(query): Query<QueueSearch>,
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
) -> laravel::Result<Json<Vec<api::QueueSummary>>> {
    let app = find(&fleet, &app)?;
    let mut queues = stats::queue_summaries(&app.name, &probes.get(&app.name)).await?;

    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|search| !search.is_empty())
    {
        let search = search.to_lowercase();
        queues.retain(|queue| {
            queue.queue.to_lowercase().contains(&search) || queue.connection.to_lowercase().contains(&search)
        });
    }

    Ok(Json(queues))
}

#[laravel::query]
pub struct HistoryWindow {
    /// Hours back from now, at most a week.
    #[validate(between(1, 168))]
    pub hours: Option<i64>,
}

/// The queue's snapshots over the window, oldest first.
pub async fn history(
    Params((app, connection, queue)): Params<(String, String, String)>,
    Query(window): Query<HistoryWindow>,
    fleet: Inject<Fleet>,
) -> laravel::Result<Json<Vec<api::QueuePoint>>> {
    let app = find(&fleet, &app)?;

    Ok(Json(
        stats::history(&app.name, &connection, &queue, window.hours.unwrap_or(24)).await?,
    ))
}

/// Whether the application's last probe saw the queue: Polaris acts only on queues it knows.
fn probed(probes: &Probes, app: &AppConfig, connection: &str, queue: &str) -> bool {
    probes.get(&app.name).probe.is_some_and(|probe| {
        probe
            .queues
            .iter()
            .any(|probed| probed.connection == connection && probed.queue == queue)
    })
}

/// Runs `queue:pause`, or the command that undoes it, for a queue the application's last probe
/// saw, then probes again so the answer shows the change. Laravel Rust undoes a pause with
/// `queue:continue`, and Laravel on PHP with `queue:resume`.
async fn toggle(
    pause: bool,
    (app, connection, queue): (String, String, String),
    fleet: &Fleet,
    probes: &Probes,
    runner: &dyn AppRunner,
) -> laravel::Result<Json<api::Done>> {
    let app = find(fleet, &app)?;
    laravel::abort_unless(probed(probes, &app, &connection, &queue), 404)?;

    let command = match (pause, app.runtime) {
        (true, _) => "queue:pause",
        (false, Runtime::Rust) => "queue:continue",
        (false, Runtime::Php) => "queue:resume",
    };
    runner
        .run(&app, vec![command.to_owned(), format!("{connection}:{queue}")])
        .await?;
    upkeep::probe(&app, runner, probes).await;

    let done = if pause {
        "paused: its workers take no job from it"
    } else {
        "continued: its workers take jobs from it again"
    };

    Ok(Json(api::Done {
        message: format!("{queue} on {connection} of {} is {done}.", app.name),
    }))
}

/// Stops the application's workers taking jobs from the queue until it is continued.
pub async fn pause(
    Params(path): Params<(String, String, String)>,
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    toggle(true, path, &fleet, &probes, &*runner).await
}

/// Lets the workers take jobs from a paused queue again.
pub async fn resume(
    Params(path): Params<(String, String, String)>,
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    toggle(false, path, &fleet, &probes, &*runner).await
}

/// Deletes every job waiting on the queue, through the application's `queue:clear`, then probes
/// again so the answer shows it empty. Laravel on PHP asks before clearing in production, so
/// Polaris passes `--force`: the dashboard has asked already.
pub async fn clear(
    Params((app, connection, queue)): Params<(String, String, String)>,
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    runner: Inject<dyn AppRunner>,
) -> laravel::Result<Json<api::Done>> {
    let app = find(&fleet, &app)?;
    laravel::abort_unless(probed(&probes, &app, &connection, &queue), 404)?;

    let mut arguments = vec!["queue:clear".to_owned(), connection.clone(), format!("--queue={queue}")];
    if app.runtime == Runtime::Php {
        arguments.push("--force".to_owned());
    }
    runner.run(&app, arguments).await?;
    upkeep::probe(&app, &*runner, &probes).await;

    Ok(Json(api::Done {
        message: format!(
            "{queue} on {connection} of {} is cleared: its waiting jobs are deleted.",
            app.name
        ),
    }))
}
