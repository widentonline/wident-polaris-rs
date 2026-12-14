//! What the job runs add up to, for one application or all of them.

use std::collections::HashMap;

use laravel::db::{self, Condition};
use laravel::model::Model;
use laravel::time::{Dates, Timestamp, ToSpan};
use wident_polaris_api::{self as api, Health, Outcome, WorkerState};

use crate::fleet::{AppConfig, Fleet};
use crate::models::{FailedJob, JobRun, QueueSnapshot};
use crate::probes::{ProbeState, Probes};
use crate::supervisor::Supervisor;

/// The outcomes that are errors, as the `outcome` column stores them.
pub fn errors() -> [&'static str; 2] {
    [Outcome::Retrying.as_str(), Outcome::Failed.as_str()]
}

fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

fn hour_ago() -> Timestamp {
    laravel::now().minus(1.hours()).timestamp()
}

/// How long a pending job may wait before the application counts as degraded, in seconds, unless its
/// `polaris.toml` sets `waits` for the queue.
const LONG_WAIT: u64 = 300;

/// How old the last good probe may be before the application counts as down, in seconds.
const STALE_PROBE: i64 = 60;

#[derive(db::FromRow)]
struct QueueTotals {
    connection: String,
    queue: String,
    runs: i64,
    average: Option<f64>,
}

#[derive(db::FromRow)]
struct QueueErrors {
    connection: String,
    queue: String,
    runs: i64,
}

/// Runs, errors and the mean run time of each of the application's queues since `since`.
async fn by_queue(app: &str, since: Timestamp) -> laravel::Result<HashMap<(String, String), (u64, u64, Option<f64>)>> {
    let window = JobRun::app.eq(app) & JobRun::finished_at.ge(since);
    let totals: Vec<QueueTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::connection,
            JobRun::queue,
            JobRun::id.count().alias("runs"),
            JobRun::duration_ms.avg().alias("average"),
        ))
        .filter(window.clone())
        .group_by([JobRun::connection, JobRun::queue])
        .get()
        .await?;
    let failing: Vec<QueueErrors> = db::table(JobRun::META.table)
        .select((JobRun::connection, JobRun::queue, JobRun::id.count().alias("runs")))
        .filter(window & JobRun::outcome.is_in(errors()))
        .group_by([JobRun::connection, JobRun::queue])
        .get()
        .await?;

    let mut queues = HashMap::new();
    for row in totals {
        queues.insert((row.connection, row.queue), (count(row.runs), 0, row.average));
    }
    for row in failing {
        if let Some(entry) = queues.get_mut(&(row.connection, row.queue)) {
            entry.1 = count(row.runs);
        }
    }

    Ok(queues)
}

/// The application's queues: those its last probe saw, and any a job ran on in the last hour,
/// with their sizes and their last hour.
pub async fn queue_summaries(app: &str, probe: &ProbeState) -> laravel::Result<Vec<api::QueueSummary>> {
    let totals = by_queue(app, hour_ago()).await?;
    let mut summaries: Vec<api::QueueSummary> = Vec::new();
    let summary = |connection: String, queue: String, sizes, paused| {
        let (processed, errors, average) = totals
            .get(&(connection.clone(), queue.clone()))
            .copied()
            .unwrap_or_default();

        api::QueueSummary {
            connection,
            queue,
            sizes,
            paused,
            processed_last_hour: processed,
            errors_last_hour: errors,
            average_runtime_ms: average,
        }
    };

    for queue in probe.probe.iter().flat_map(|probe| probe.queues.iter()) {
        summaries.push(summary(
            queue.connection.clone(),
            queue.queue.clone(),
            queue.sizes,
            queue.paused,
        ));
    }
    for (connection, queue) in totals.keys() {
        if !summaries
            .iter()
            .any(|summary| &summary.connection == connection && &summary.queue == queue)
        {
            summaries.push(summary(connection.clone(), queue.clone(), None, false));
        }
    }
    summaries.sort_by(|a, b| (&a.connection, &a.queue).cmp(&(&b.connection, &b.queue)));

    Ok(summaries)
}

/// One application's dashboard.
pub async fn overview(app: &AppConfig, probes: &Probes, supervisor: &Supervisor) -> laravel::Result<api::Overview> {
    let now = laravel::now().timestamp();
    let name = app.name.as_str();
    let recent = JobRun::query().filter(JobRun::app.eq(name) & JobRun::finished_at.ge(hour_ago()));
    let probe = probes.get(name);

    let processed = recent.clone().count().await?;
    let errors = recent.clone().filter(JobRun::outcome.is_in(errors())).count().await?;
    let average = recent.clone().avg(JobRun::duration_ms).await?;
    let finished: Vec<Timestamp> = recent.pluck(JobRun::finished_at).await?;
    let last_run_at = JobRun::query()
        .filter(JobRun::app.eq(name))
        .max(JobRun::finished_at)
        .await?;

    Ok(api::Overview {
        app: name.to_owned(),
        now: now.as_second(),
        processed_last_hour: processed,
        errors_last_hour: errors,
        failed_jobs: FailedJob::query().filter(FailedJob::app.eq(name)).count().await?,
        average_runtime_ms: average,
        last_run_at: last_run_at.map(|at: Timestamp| at.as_second()),
        throughput: per_minute(&finished, now),
        queues: queue_summaries(name, &probe).await?,
        workers: supervisor.workers(name),
    })
}

#[derive(db::FromRow)]
struct AppTotals {
    app: String,
    runs: i64,
    last: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct AppCount {
    app: String,
    runs: i64,
}

/// Every application at a glance, and the throughput of them all.
pub async fn fleet(fleet: &Fleet, probes: &Probes, supervisor: &Supervisor) -> laravel::Result<api::Fleet> {
    Ok(fleet_with_problems(fleet, probes, supervisor).await?.0)
}

/// Something wrong with an application, as its summary shows it and as Polaris notifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The same for as long as the problem lasts, while its words change: `wait:database:mail`.
    pub key: String,
    pub text: String,
    /// Whether Polaris notifies it: errors in the last hour show, and stay quiet, as in Horizon.
    pub notifies: bool,
}

/// The fleet, and each application's problems with the key that tells one from another.
pub async fn fleet_with_problems(
    fleet: &Fleet,
    probes: &Probes,
    supervisor: &Supervisor,
) -> laravel::Result<(api::Fleet, Vec<(String, Vec<Problem>)>)> {
    let now = laravel::now().timestamp();
    let since = hour_ago();

    let totals: Vec<AppTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::app,
            JobRun::id.count().alias("runs"),
            JobRun::finished_at.max().alias("last"),
        ))
        .filter(JobRun::finished_at.ge(since))
        .group_by([JobRun::app])
        .get()
        .await?;
    let failing: Vec<AppCount> = db::table(JobRun::META.table)
        .select((JobRun::app, JobRun::id.count().alias("runs")))
        .filter(JobRun::finished_at.ge(since) & JobRun::outcome.is_in(errors()))
        .group_by([JobRun::app])
        .get()
        .await?;
    let failed: Vec<AppCount> = db::table(FailedJob::META.table)
        .select((FailedJob::app, FailedJob::id.count().alias("runs")))
        .group_by([FailedJob::app])
        .get()
        .await?;
    let lasts: Vec<AppTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::app,
            JobRun::id.count().alias("runs"),
            JobRun::finished_at.max().alias("last"),
        ))
        .group_by([JobRun::app])
        .get()
        .await?;
    let finished: Vec<Timestamp> = JobRun::query()
        .filter(JobRun::finished_at.ge(since))
        .pluck(JobRun::finished_at)
        .await?;

    let find = |rows: &[AppCount], app: &str| rows.iter().find(|row| row.app == app).map_or(0, |row| count(row.runs));
    let mut apps = Vec::new();
    let mut problems = Vec::new();

    for config in fleet.apps() {
        let name = config.name.as_str();
        let probe = probes.get(name);
        let workers = supervisor.workers(name);
        let queues = probe
            .probe
            .as_ref()
            .map(|probe| probe.queues.as_slice())
            .unwrap_or_default();

        let mut summary = api::AppSummary {
            name: name.to_owned(),
            runtime: config.runtime,
            dir: config.dir.display().to_string(),
            health: Health::Healthy,
            problems: Vec::new(),
            processed_last_hour: totals
                .iter()
                .find(|row| row.app == name)
                .map_or(0, |row| count(row.runs)),
            errors_last_hour: find(&failing, name),
            failed_jobs: find(&failed, name),
            pending: queues
                .iter()
                .filter_map(|queue| queue.sizes)
                .map(|sizes| sizes.pending)
                .sum(),
            longest_wait_seconds: queues.iter().filter_map(|queue| queue.sizes?.wait_seconds).max(),
            paused_queues: queues
                .iter()
                .filter(|queue| queue.paused)
                .map(|queue| format!("{}:{}", queue.connection, queue.queue))
                .collect(),
            last_run_at: lasts
                .iter()
                .find(|row| row.app == name)
                .and_then(|row| row.last)
                .map(|at| at.as_second()),
            deployed_at: supervisor.deployed_at(name),
            workers,
        };
        let found = judge(&mut summary, &config, queues, &probe, now.as_second());
        problems.push((summary.name.clone(), found));
        apps.push(summary);
    }

    let fleet = api::Fleet {
        now: now.as_second(),
        apps,
        throughput: per_minute(&finished, now),
    };

    Ok((fleet, problems))
}

/// Sets the application's health from what is known of it, with the reasons in words.
fn judge(
    summary: &mut api::AppSummary,
    config: &AppConfig,
    queues: &[api::connector::ProbedQueue],
    probe: &ProbeState,
    now: i64,
) -> Vec<Problem> {
    let problem = |key: &str, text: String| Problem {
        key: key.to_owned(),
        text,
        notifies: true,
    };
    let mut down = Vec::new();
    let mut degraded = Vec::new();

    let fresh = probe.at.is_some_and(|at| now - at <= STALE_PROBE);
    if !fresh {
        down.push(match &probe.error {
            Some(error) => problem("unanswered", format!("The application does not answer: {error}")),
            // Polaris has just started, or the application just joined: nothing to tell anyone.
            None => Problem {
                notifies: false,
                ..problem("unanswered", "The application has not answered yet".to_owned())
            },
        });
    }

    let running = summary
        .workers
        .iter()
        .filter(|worker| worker.state == WorkerState::Running)
        .count();
    let restarting = summary
        .workers
        .iter()
        .filter(|worker| worker.state == WorkerState::Backoff)
        .count();
    if !summary.workers.is_empty() && running == 0 {
        down.push(problem("workers", "No worker runs".to_owned()));
    } else if restarting > 0 {
        degraded.push(problem("crashing", format!("{restarting} worker(s) keep exiting")));
    }

    for queue in queues {
        let Some(wait) = queue.sizes.and_then(|sizes| sizes.wait_seconds) else {
            continue;
        };
        let limit = config.wait_limit(&queue.connection, &queue.queue).unwrap_or(LONG_WAIT);
        if wait >= limit {
            degraded.push(problem(
                &format!("wait:{}:{}", queue.connection, queue.queue),
                format!(
                    "A job on {}:{} has waited {} (limit {})",
                    queue.connection,
                    queue.queue,
                    span(wait),
                    span(limit)
                ),
            ));
        }
    }
    if summary.errors_last_hour > 0 {
        degraded.push(Problem {
            notifies: false,
            ..problem(
                "errors",
                format!("{} error(s) in the last hour", summary.errors_last_hour),
            )
        });
    }

    summary.health = if !down.is_empty() {
        Health::Down
    } else if !degraded.is_empty() {
        Health::Degraded
    } else {
        Health::Healthy
    };
    let problems: Vec<Problem> = down.into_iter().chain(degraded).collect();
    summary.problems = problems.iter().map(|problem| problem.text.clone()).collect();

    problems
}

/// `45 seconds`, `5 minutes`, `2 hours`: a wait in words, rounded down.
fn span(seconds: u64) -> String {
    let (value, unit) = match seconds {
        0..60 => (seconds, "second"),
        60..3600 => (seconds / 60, "minute"),
        _ => (seconds / 3600, "hour"),
    };

    format!("{value} {unit}{}", if value == 1 { "" } else { "s" })
}

/// How many of `finished` fall in each of the sixty minutes before `now`, oldest first.
pub fn per_minute(finished: &[Timestamp], now: Timestamp) -> Vec<u64> {
    let mut minutes = vec![0; 60];
    let now = now.as_second();

    for at in finished {
        let elapsed = now - at.as_second();
        if elapsed < 0 {
            continue;
        }
        if let Ok(ago) = usize::try_from(elapsed / 60)
            && ago < 60
        {
            minutes[59 - ago] += 1;
        }
    }

    minutes
}

#[derive(db::FromRow)]
struct NameTotals {
    app: String,
    name: String,
    runs: i64,
    average: Option<f64>,
    longest: Option<i64>,
    last: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct NameErrors {
    app: String,
    name: String,
    runs: i64,
}

/// How each kind of job behaved over the last `hours`, busiest first, for one application or all.
/// `search` narrows the names.
pub async fn job_metrics(app: Option<&str>, hours: i64, search: Option<&str>) -> laravel::Result<Vec<api::JobMetric>> {
    let since = laravel::now().minus(hours.hours()).timestamp();
    let mut window: Condition = JobRun::finished_at.ge(since);
    if let Some(app) = app {
        window &= JobRun::app.eq(app);
    }
    if let Some(search) = search {
        window &= JobRun::name.contains(search);
    }

    let totals: Vec<NameTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::app,
            JobRun::name,
            JobRun::id.count().alias("runs"),
            JobRun::duration_ms.avg().alias("average"),
            JobRun::duration_ms.max().alias("longest"),
            JobRun::finished_at.max().alias("last"),
        ))
        .filter(window.clone())
        .group_by([JobRun::app, JobRun::name])
        .get()
        .await?;
    let failing: Vec<NameErrors> = db::table(JobRun::META.table)
        .select((JobRun::app, JobRun::name, JobRun::id.count().alias("runs")))
        .filter(window & JobRun::outcome.is_in(errors()))
        .group_by([JobRun::app, JobRun::name])
        .get()
        .await?;
    let failing: HashMap<(String, String), u64> = failing
        .into_iter()
        .map(|row| ((row.app, row.name), count(row.runs)))
        .collect();

    let mut metrics: Vec<api::JobMetric> = totals
        .into_iter()
        .map(|row| api::JobMetric {
            errors: failing
                .get(&(row.app.clone(), row.name.clone()))
                .copied()
                .unwrap_or_default(),
            runs: count(row.runs),
            average_runtime_ms: row.average,
            max_runtime_ms: row.longest.map(count),
            last_run_at: row.last.map(|at| at.as_second()),
            app: row.app,
            name: row.name,
        })
        .collect();
    metrics.sort_by(|a, b| {
        b.runs
            .cmp(&a.runs)
            .then_with(|| (&a.app, &a.name).cmp(&(&b.app, &b.name)))
    });

    Ok(metrics)
}

/// A queue's snapshots over the last `hours`, oldest first.
pub async fn history(app: &str, connection: &str, queue: &str, hours: i64) -> laravel::Result<Vec<api::QueuePoint>> {
    let since = laravel::now().minus(hours.hours()).timestamp();
    let points = QueueSnapshot::query()
        .filter(
            QueueSnapshot::app.eq(app)
                & QueueSnapshot::connection.eq(connection)
                & QueueSnapshot::queue.eq(queue)
                & QueueSnapshot::taken_at.ge(since),
        )
        .order_by(QueueSnapshot::taken_at)
        .get()
        .await?;

    Ok(points.iter().map(QueueSnapshot::to_api).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_minute_of_the_last_hour_oldest_first() {
        let now: Timestamp = "2026-12-10T12:00:00Z".parse().unwrap();
        let at = |ago: i64| now.checked_sub(ago.seconds()).unwrap();

        let minutes = per_minute(&[at(5), at(30), at(61), at(3599), at(3600), at(-10)], now);

        assert_eq!(minutes.len(), 60);
        assert_eq!(minutes[59], 2);
        assert_eq!(minutes[58], 1);
        assert_eq!(minutes[0], 1);
        assert_eq!(minutes.iter().sum::<u64>(), 4);
    }
}
