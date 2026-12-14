//! What Polaris does on its own while it serves: probe each application's queues, copy its
//! failed jobs and batches, chart its queues, run its workers, and forget old rows.

use std::collections::HashSet;

use futures::future::join_all;
use laravel::container::Inject;
use laravel::model::create;
use laravel::time::{Dates, Timestamp, ToSpan};
use wident_polaris_api::connector::{PROBE_COMMAND, Probe, SYNC_COMMAND, SyncReport};

use crate::config::PolarisConfig;
use crate::fleet::{AppConfig, Fleet};
use crate::models::{Batch, FailedJob, JobRun, QueueSnapshot};
use crate::probes::Probes;
use crate::runner::{AppRunner, json_line};
use crate::stats::errors;
use crate::stopping;
use crate::supervisor::Supervisor;

/// Asks one application how its queues look, and keeps the answer.
pub async fn probe(app: &AppConfig, runner: &dyn AppRunner, probes: &Probes) {
    let mut arguments = vec![PROBE_COMMAND.to_owned()];
    arguments.extend(app.probed_queues());

    match runner
        .run(app, arguments)
        .await
        .and_then(|printed| json_line::<Probe>(&printed))
    {
        Ok(probe) => probes.succeeded(&app.name, probe),
        Err(error) => {
            tracing::debug!(target: "wident_polaris", app = %app.name, %error, "Could not probe an application");
            probes.failed(&app.name, error.to_string());
        }
    }
}

/// Probes every application at once.
pub async fn probe_all(fleet: Inject<Fleet>, runner: Inject<dyn AppRunner>, probes: Inject<Probes>) {
    let apps = fleet.apps();
    join_all(apps.iter().map(|app| probe(app, &*runner, &probes))).await;
}

/// Copies one application's failed jobs and recent batches.
///
/// # Errors
///
/// Fails when the application cannot be asked, or the database cannot be written.
pub async fn sync(app: &AppConfig, runner: &dyn AppRunner) -> laravel::Result<()> {
    let report: SyncReport = json_line(&runner.run(app, vec![SYNC_COMMAND.to_owned()]).await?)?;
    let name = app.name.as_str();

    let kept: HashSet<u64> = report.failed_jobs.iter().map(|job| job.id).collect();
    let known: Vec<u64> = FailedJob::query()
        .filter(FailedJob::app.eq(name))
        .pluck(FailedJob::failed_id)
        .await?;
    let gone: Vec<u64> = known.iter().copied().filter(|id| !kept.contains(id)).collect();
    if !gone.is_empty() {
        FailedJob::query()
            .filter(FailedJob::app.eq(name) & FailedJob::failed_id.is_in(gone))
            .delete()
            .await?;
    }

    let known: HashSet<u64> = known.into_iter().collect();
    for job in report.failed_jobs.into_iter().filter(|job| !known.contains(&job.id)) {
        create!(FailedJob {
            app: name,
            failed_id: job.id,
            name: FailedJob::name_of(&job),
            job_id: job.job_id,
            connection: job.connection,
            queue: job.queue,
            payload: job.payload,
            error: job.error,
            failed_at: Timestamp::from_second(job.failed_at).unwrap_or_else(|_| laravel::now().timestamp()),
        })
        .await?;
    }

    Batch::query().filter(Batch::app.eq(name)).delete().await?;
    let at = |second: i64| Timestamp::from_second(second).unwrap_or_else(|_| laravel::now().timestamp());
    for batch in report.batches {
        create!(Batch {
            app: name,
            batch_id: batch.id,
            name: batch.name,
            total_jobs: batch.total_jobs,
            pending_jobs: batch.pending_jobs,
            failed_jobs: batch.failed_jobs,
            created_at: at(batch.created_at),
            cancelled_at: batch.cancelled_at.map(at),
            finished_at: batch.finished_at.map(at),
        })
        .await?;
    }

    Ok(())
}

/// Copies every application's failed jobs and batches. An application that fails is logged, and
/// the others go on.
pub async fn sync_all(fleet: Inject<Fleet>, runner: Inject<dyn AppRunner>) {
    let apps = fleet.apps();
    let results = join_all(apps.iter().map(|app| {
        let runner = &*runner;
        async move { (app, sync(app, runner).await) }
    }))
    .await;

    for (app, result) in results {
        if let Err(error) = result {
            tracing::warn!(target: "wident_polaris", app = %app.name, %error, "Could not sync an application's failed jobs");
        }
    }
}

/// Writes each application's queue sizes from its last probe, if that probe is fresh.
///
/// # Errors
///
/// Fails when the database does.
pub async fn snapshot_all(fleet: Inject<Fleet>, probes: Inject<Probes>) -> laravel::Result<()> {
    let now = laravel::now().timestamp();

    for app in fleet.apps() {
        let state = probes.get(&app.name);
        let (Some(probe), Some(at)) = (state.probe, state.at) else {
            continue;
        };
        if now.as_second() - at > 120 {
            continue;
        }

        for queue in probe.queues {
            let Some(sizes) = queue.sizes else {
                continue;
            };
            create!(QueueSnapshot {
                app: &app.name,
                connection: queue.connection,
                queue: queue.queue,
                pending: sizes.pending,
                delayed: sizes.delayed,
                reserved: sizes.reserved,
                wait_seconds: sizes.wait_seconds,
                taken_at: now,
            })
            .await?;
        }
    }

    Ok(())
}

/// Deletes job runs and snapshots past their time, and returns how many went.
///
/// An application whose `polaris.toml` sets `keep` has its runs kept that long: the ones that
/// succeeded apart from the ones that failed or were retried, as Horizon trims them. Everything else
/// goes after `POLARIS_KEEP_HOURS`.
///
/// # Errors
///
/// Fails when the database does.
pub async fn prune(fleet: &Fleet) -> laravel::Result<u64> {
    let now = laravel::now();
    let hours = laravel::config().section::<PolarisConfig>().keep_hours.max(1);
    let default_before = now.minus(hours.hours()).timestamp();
    let before = |seconds: Option<u64>| {
        seconds.map_or(default_before, |seconds| {
            now.minus(i64::try_from(seconds).unwrap_or(i64::MAX).seconds())
                .timestamp()
        })
    };

    let mut deleted = 0;
    let mut own_keep = Vec::new();

    for app in fleet.apps().into_iter().filter(|app| !app.keep.is_default()) {
        own_keep.push(app.name.clone());

        deleted += JobRun::query()
            .filter(
                JobRun::app.eq(&app.name)
                    & JobRun::outcome.is_not_in(errors())
                    & JobRun::finished_at.lt(before(app.keep.completed)),
            )
            .delete()
            .await?;
        deleted += JobRun::query()
            .filter(
                JobRun::app.eq(&app.name)
                    & JobRun::outcome.is_in(errors())
                    & JobRun::finished_at.lt(before(app.keep.failed)),
            )
            .delete()
            .await?;
    }

    let mut rest = JobRun::query().filter(JobRun::finished_at.lt(default_before));
    if !own_keep.is_empty() {
        rest = rest.filter(JobRun::app.is_not_in(own_keep));
    }
    deleted += rest.delete().await?;

    deleted += QueueSnapshot::query()
        .filter(QueueSnapshot::taken_at.lt(default_before))
        .delete()
        .await?;

    Ok(deleted)
}

/// One round of the supervisor.
pub async fn supervise(supervisor: Inject<Supervisor>, probes: Inject<Probes>) {
    stopping::listen();
    // Once Polaris is asked to stop, it starts no worker the stop would have to catch.
    if !stopping::requested() {
        supervisor.tick(&*probes);
    }
}

/// Stops every worker as Polaris stops. They get the server's shutdown time less a margin to
/// finish, so Polaris still kills the late ones before the process cuts this tick off.
pub async fn stop_workers(supervisor: Inject<Supervisor>) {
    let deadline = *laravel::config().server.shutdown_timeout;
    supervisor
        .shutdown(deadline.saturating_sub(std::time::Duration::from_secs(2)))
        .await;
}
