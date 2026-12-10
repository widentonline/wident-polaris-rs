//! What the job runs add up to over a window.

use std::collections::HashMap;

use laravel::db;
use laravel::model::Model;
use laravel::time::{Dates, Timestamp, ToSpan};
use wident_horizon_api::{self as api, Outcome};

use crate::models::{FailedJob, JobRun};
use crate::queues::{self, Watched};

/// The outcomes that are errors, as the `outcome` column stores them.
fn errors() -> [&'static str; 2] {
    [Outcome::Retrying.as_str(), Outcome::Failed.as_str()]
}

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

/// Runs, errors and the mean run time of each queue since `since`.
async fn by_queue(since: Timestamp) -> laravel::Result<HashMap<(String, String), (u64, u64, Option<f64>)>> {
    let totals: Vec<QueueTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::connection,
            JobRun::queue,
            JobRun::id.count().alias("runs"),
            JobRun::duration_ms.avg().alias("average"),
        ))
        .filter(JobRun::finished_at.ge(since))
        .group_by([JobRun::connection, JobRun::queue])
        .get()
        .await?;
    let failing: Vec<QueueErrors> = db::table(JobRun::META.table)
        .select((JobRun::connection, JobRun::queue, JobRun::id.count().alias("runs")))
        .filter(JobRun::finished_at.ge(since) & JobRun::outcome.is_in(errors()))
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

fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

/// Every watched queue with its sizes and its last hour.
pub async fn queue_summaries() -> laravel::Result<Vec<api::QueueSummary>> {
    let since = laravel::now().minus(1.hours()).timestamp();
    let totals = by_queue(since).await?;
    let watched = queues::watched().await?;
    let paused = queues::paused(&watched).await;
    let mut summaries = Vec::new();

    for (watched, paused) in watched.into_iter().zip(paused) {
        let (processed, errors, average) = totals
            .get(&(watched.connection.clone(), watched.queue.clone()))
            .copied()
            .unwrap_or_default();

        summaries.push(api::QueueSummary {
            sizes: queues::sizes(&watched).await,
            paused,
            connection: watched.connection,
            queue: watched.queue,
            processed_last_hour: processed,
            errors_last_hour: errors,
            average_runtime_ms: average,
        });
    }

    Ok(summaries)
}

/// The dashboard's first screen.
pub async fn overview() -> laravel::Result<api::Overview> {
    let now = laravel::now().timestamp();
    let since = laravel::now().minus(1.hours()).timestamp();
    let recent = JobRun::query().filter(JobRun::finished_at.ge(since));

    let processed = recent.clone().count().await?;
    let errors = recent.clone().filter(JobRun::outcome.is_in(errors())).count().await?;
    let average = recent.clone().avg(JobRun::duration_ms).await?;
    let finished: Vec<Timestamp> = recent.pluck(JobRun::finished_at).await?;
    let last_run_at = JobRun::query().max(JobRun::finished_at).await?;

    Ok(api::Overview {
        now: now.as_second(),
        processed_last_hour: processed,
        errors_last_hour: errors,
        failed_jobs: FailedJob::query().count().await?,
        average_runtime_ms: average,
        last_run_at: last_run_at.map(|at: Timestamp| at.as_second()),
        throughput: per_minute(&finished, now),
        queues: queue_summaries().await?,
    })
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
        let ago = elapsed / 60;
        if let Ok(ago) = usize::try_from(ago)
            && ago < 60
        {
            minutes[59 - ago] += 1;
        }
    }

    minutes
}

#[derive(db::FromRow)]
struct NameTotals {
    name: String,
    runs: i64,
    average: Option<f64>,
    longest: Option<i64>,
    last: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct NameErrors {
    name: String,
    runs: i64,
}

/// How each kind of job behaved over the last `hours`, busiest first. `search` narrows the names.
pub async fn job_metrics(hours: i64, search: Option<&str>) -> laravel::Result<Vec<api::JobMetric>> {
    let since = laravel::now().minus(hours.hours()).timestamp();
    let mut window = JobRun::finished_at.ge(since);
    if let Some(search) = search {
        window &= JobRun::name.contains(search);
    }

    let totals: Vec<NameTotals> = db::table(JobRun::META.table)
        .select((
            JobRun::name,
            JobRun::id.count().alias("runs"),
            JobRun::duration_ms.avg().alias("average"),
            JobRun::duration_ms.max().alias("longest"),
            JobRun::finished_at.max().alias("last"),
        ))
        .filter(window.clone())
        .group_by([JobRun::name])
        .get()
        .await?;
    let failing: Vec<NameErrors> = db::table(JobRun::META.table)
        .select((JobRun::name, JobRun::id.count().alias("runs")))
        .filter(window & JobRun::outcome.is_in(errors()))
        .group_by([JobRun::name])
        .get()
        .await?;
    let failing: HashMap<String, u64> = failing.into_iter().map(|row| (row.name, count(row.runs))).collect();

    let mut metrics: Vec<api::JobMetric> = totals
        .into_iter()
        .map(|row| api::JobMetric {
            errors: failing.get(&row.name).copied().unwrap_or_default(),
            runs: count(row.runs),
            average_runtime_ms: row.average,
            max_runtime_ms: row.longest.map(count),
            last_run_at: row.last.map(|at| at.as_second()),
            name: row.name,
        })
        .collect();
    metrics.sort_by(|a, b| b.runs.cmp(&a.runs).then_with(|| a.name.cmp(&b.name)));

    Ok(metrics)
}

/// The queue's snapshots over the last `hours`, oldest first.
pub async fn history(watched: &Watched, hours: i64) -> laravel::Result<Vec<api::QueuePoint>> {
    use crate::models::QueueSnapshot;

    let since = laravel::now().minus(hours.hours()).timestamp();
    let points = QueueSnapshot::query()
        .filter(
            QueueSnapshot::connection.eq(&watched.connection)
                & QueueSnapshot::queue.eq(&watched.queue)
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
