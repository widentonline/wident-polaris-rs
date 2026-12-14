//! Runs each application's workers: starts them, starts them again when they exit, restarts them
//! on new code, and sizes each pool to its queues.
//!
//! [`Supervisor::tick`] does one round of all of it. Polaris's server calls it every second, and
//! [`Supervisor::shutdown`] once as it stops. A stopped worker finishes the jobs it holds first:
//! Polaris sends it `SIGTERM`, which `queue:work` traps, and kills it only past the pool's
//! `stop_timeout`.
//!
//! The fleet changes while Polaris runs. An application that joins gets its workers at the next
//! tick; one whose settings changed has its old workers retired and new ones started; one that
//! left has its workers retired. Retired workers finish their jobs like any stopping one.

mod process;
pub mod scaling;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use wident_polaris_api::{Runtime, Worker, WorkerState};

use crate::fleet::{AppConfig, Fleet, Pool};
use process::{Output, Process};
use scaling::{Load, Pace};

/// The longest a crashed worker waits before it starts again.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// What tells a new binary from the old one.
type Stamp = (SystemTime, u64);

fn stamp(binary: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(binary).ok()?;

    Some((metadata.modified().ok()?, metadata.len()))
}

/// One place a pool keeps a worker running.
struct Slot {
    process: Option<Process>,
    output: Output,
    retry_at: Option<Instant>,
    crashes: u32,
    last_exit: Option<String>,
}

impl Slot {
    fn new() -> Self {
        Self {
            process: None,
            output: Output::default(),
            retry_at: None,
            crashes: 0,
            last_exit: None,
        }
    }
}

struct PoolState {
    pool: Pool,
    slots: Vec<Slot>,
    /// Old processes finishing their jobs: replaced on deploy, or let go when the pool shrank.
    draining: Vec<Process>,
    pace: Pace,
}

struct AppState {
    /// The settings its pools were built from.
    config: Arc<AppConfig>,
    pools: Vec<PoolState>,
    stamp: Option<Stamp>,
    restart_requested: bool,
    deployed_at: Option<i64>,
}

/// A worker of settings that no longer apply, finishing its jobs.
struct Retired {
    app: String,
    pool: String,
    stop_timeout: u64,
    process: Process,
}

impl AppState {
    fn new(app: &Arc<AppConfig>) -> Self {
        Self {
            config: Arc::clone(app),
            pools: app
                .pools
                .iter()
                .map(|pool| PoolState {
                    slots: (0..pool.min_processes).map(|_| Slot::new()).collect(),
                    pool: pool.clone(),
                    draining: Vec::new(),
                    pace: Pace::default(),
                })
                .collect(),
            stamp: app.watched().and_then(stamp),
            restart_requested: false,
            deployed_at: None,
        }
    }

    /// Asks every worker to finish its jobs and exit, and hands them over to be watched until
    /// they do.
    fn retire(&mut self, name: &str, retired: &mut Vec<Retired>) {
        for pool in &mut self.pools {
            let running = pool.slots.iter_mut().filter_map(|slot| slot.process.take());
            for mut process in running.chain(pool.draining.drain(..)) {
                process.stop();
                retired.push(Retired {
                    app: name.to_owned(),
                    pool: pool.pool.name.clone(),
                    stop_timeout: pool.pool.stop_timeout,
                    process,
                });
            }
        }
    }
}

#[derive(Default)]
struct State {
    apps: BTreeMap<String, AppState>,
    retired: Vec<Retired>,
}

/// What the supervisor knows of an application's queues, for sizing its pools.
pub trait Loads {
    /// The load on the application's queues that the pool works, or `None` when unknown.
    fn load(&self, app: &str, pool: &Pool) -> Option<Load>;
}

/// Every application's workers.
pub struct Supervisor {
    fleet: Arc<Fleet>,
    state: Mutex<State>,
}

impl Supervisor {
    pub fn new(fleet: Arc<Fleet>) -> Self {
        Self {
            fleet,
            state: Mutex::default(),
        }
    }

    /// Restarts the application's workers on the code now in place, at the next tick. The old
    /// workers finish their jobs while the new ones start.
    ///
    /// Returns `false` for an application Polaris does not manage.
    pub fn restart(&self, app: &str) -> bool {
        let Some(config) = self.fleet.get(app) else {
            return false;
        };
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .apps
            .entry(app.to_owned())
            .or_insert_with(|| AppState::new(&config))
            .restart_requested = true;

        true
    }

    /// One round: follow the fleet, notice new binaries, reap exited workers, size the pools and
    /// start what is missing.
    pub fn tick(&self, loads: &dyn Loads) {
        let now = Instant::now();
        let configs = self.fleet.apps();
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let State { apps, retired } = &mut *guard;

        let names: HashSet<&str> = configs.iter().map(|config| config.name.as_str()).collect();
        apps.retain(|name, state| {
            if names.contains(name.as_str()) {
                return true;
            }
            tracing::info!(target: "wident_polaris", app = %name, "The application left: stopping its workers");
            state.retire(name, retired);
            false
        });

        for config in &configs {
            let state = apps.entry(config.name.clone()).or_insert_with(|| AppState::new(config));

            if *state.config != **config {
                tracing::info!(target: "wident_polaris", app = %config.name, "New settings: starting the workers again");
                state.retire(&config.name, retired);
                *state = AppState {
                    deployed_at: Some(laravel::now().timestamp().as_second()),
                    ..AppState::new(config)
                };
            }

            let current = config.watched().and_then(stamp);
            if current.is_some() && state.stamp.is_some() && current != state.stamp {
                tracing::info!(target: "wident_polaris", app = %config.name, "The binary changed: restarting the workers");
                state.restart_requested = true;
            }
            if current.is_some() {
                state.stamp = current;
            }

            if std::mem::take(&mut state.restart_requested) {
                state.deployed_at = Some(laravel::now().timestamp().as_second());
                for pool in &mut state.pools {
                    for slot in &mut pool.slots {
                        slot.crashes = 0;
                        slot.retry_at = None;
                        if let Some(mut process) = slot.process.take() {
                            process.stop();
                            pool.draining.push(process);
                        }
                    }
                }
            }

            for index in 0..state.pools.len() {
                let room = room(&state.pools, index);
                let pool = &mut state.pools[index];
                tend(config, pool, loads.load(&config.name, &pool.pool), room, now);
            }
        }

        retired.retain_mut(|worker| {
            if worker.process.exited().is_some() {
                return false;
            }
            if worker
                .process
                .stop_requested
                .is_some_and(|at| now.duration_since(at) >= Duration::from_secs(worker.stop_timeout))
            {
                tracing::warn!(target: "wident_polaris", app = %worker.app, pool = %worker.pool, pid = ?worker.process.pid, "A retired worker did not stop in time: killing it");
                worker.process.kill();
            }
            true
        });
    }

    /// Asks every worker to finish its jobs and exit, and waits for them up to `grace`. Workers
    /// still running past it carry on alone until their jobs end.
    pub async fn shutdown(&self, grace: Duration) {
        let mut stopping: Vec<Process> = {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let State { apps, retired } = &mut *guard;
            let mut stopping: Vec<Process> = apps
                .values_mut()
                .flat_map(|app| app.pools.iter_mut())
                .flat_map(|pool| {
                    let running = pool.slots.iter_mut().filter_map(|slot| slot.process.take());
                    running.chain(pool.draining.drain(..)).collect::<Vec<_>>()
                })
                .collect();
            stopping.extend(retired.drain(..).map(|worker| worker.process));
            stopping
        };
        stopping.iter_mut().for_each(Process::stop);

        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            stopping.retain_mut(|process| process.exited().is_none());
            if stopping.is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        tracing::warn!(target: "wident_polaris", workers = stopping.len(), "Workers still finishing their jobs as Polaris stops");
    }

    /// The application's workers as the dashboard shows them, running ones first.
    pub fn workers(&self, app: &str) -> Vec<Worker> {
        let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut workers = Vec::new();
        let Some(state) = guard.apps.get(app) else {
            return workers;
        };

        for pool in &state.pools {
            let base = |id: String, state: WorkerState| Worker {
                id,
                connection: pool.pool.connection.clone(),
                queues: pool.pool.queues.clone(),
                concurrency: pool.pool.concurrency,
                state,
                pid: None,
                memory_mb: None,
                started_at: None,
                crashes: 0,
                last_exit: None,
                output: Vec::new(),
            };

            for (index, slot) in pool.slots.iter().enumerate() {
                let id = format!("{app}:{}:{}", pool.pool.name, index + 1);
                let mut worker = match &slot.process {
                    Some(process) => Worker {
                        pid: process.pid,
                        memory_mb: process.memory_mb,
                        started_at: Some(process.started_at),
                        ..base(id, WorkerState::Running)
                    },
                    None if slot.retry_at.is_some() => base(id, WorkerState::Backoff),
                    None => base(id, WorkerState::Stopped),
                };
                worker.crashes = slot.crashes;
                worker.last_exit.clone_from(&slot.last_exit);
                worker.output = process::lines(&slot.output);
                workers.push(worker);
            }

            for (index, process) in pool.draining.iter().enumerate() {
                workers.push(Worker {
                    pid: process.pid,
                    memory_mb: process.memory_mb,
                    started_at: Some(process.started_at),
                    output: process::lines(&process.output),
                    ..base(
                        format!("{app}:{}:stopping-{}", pool.pool.name, index + 1),
                        WorkerState::Stopping,
                    )
                });
            }
        }

        let retired = guard.retired.iter().filter(|worker| worker.app == app);
        for (index, worker) in retired.enumerate() {
            workers.push(Worker {
                id: format!("{app}:{}:retired-{}", worker.pool, index + 1),
                connection: None,
                queues: Vec::new(),
                concurrency: 0,
                state: WorkerState::Stopping,
                pid: worker.process.pid,
                memory_mb: worker.process.memory_mb,
                started_at: Some(worker.process.started_at),
                crashes: 0,
                last_exit: None,
                output: process::lines(&worker.process.output),
            });
        }

        workers
    }

    /// When the application's workers last restarted on new code.
    pub fn deployed_at(&self, app: &str) -> Option<i64> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .apps
            .get(app)
            .and_then(|state| state.deployed_at)
    }
}

/// The processes the pool may add: what its balanced siblings leave of their shared budget, or no
/// limit for a pool of its own.
fn room(pools: &[PoolState], index: usize) -> u16 {
    let Some(group) = &pools[index].pool.group else {
        return u16::MAX;
    };
    let running: usize = pools
        .iter()
        .filter(|pool| pool.pool.group.as_ref() == Some(group))
        .map(|pool| pool.slots.len())
        .sum();

    group
        .max_processes
        .saturating_sub(u16::try_from(running).unwrap_or(u16::MAX))
}

/// One round for one pool.
fn tend(app: &AppConfig, state: &mut PoolState, load: Option<Load>, room: u16, now: Instant) {
    let pool = &state.pool;

    state.draining.retain_mut(|process| {
        if process.exited().is_some() {
            return false;
        }
        if process
            .stop_requested
            .is_some_and(|at| now.duration_since(at) >= Duration::from_secs(pool.stop_timeout))
        {
            tracing::warn!(target: "wident_polaris", app = %app.name, pool = %pool.name, pid = ?process.pid, "A worker did not stop in time: killing it");
            process.kill();
        }
        true
    });

    for slot in &mut state.slots {
        let Some(process) = &mut slot.process else {
            continue;
        };
        let Some(status) = process.exited() else {
            continue;
        };

        slot.process = None;
        slot.last_exit = Some(status.to_string());
        // PHP's worker exits with 12 past its `--memory`, once its job is done.
        let planned = status.success() || (app.runtime == Runtime::Php && status.code() == Some(12));
        if planned {
            // `--max-jobs`, `--max-time` or `--memory` ran out: a fresh process starts at once.
            slot.retry_at = None;
        } else {
            slot.crashes += 1;
            let backoff = Duration::from_secs(1 << slot.crashes.min(6)).min(MAX_BACKOFF);
            slot.retry_at = Some(now + backoff);
            tracing::warn!(target: "wident_polaris", app = %app.name, pool = %pool.name, %status, "A worker exited: starting it again in {}s", backoff.as_secs());
        }
    }

    for slot in &mut state.slots {
        let Some(process) = &mut slot.process else {
            continue;
        };
        let (Some(used), Some(limit)) = (process.measure(), pool.memory) else {
            continue;
        };
        if used <= limit {
            continue;
        }

        tracing::info!(target: "wident_polaris", app = %app.name, pool = %pool.name, used, limit, "A worker holds too much memory: replacing it once its jobs are done");
        slot.last_exit = Some(format!("held {used} MB, over its {limit} MB"));
        if let Some(mut process) = slot.process.take() {
            process.stop();
            state.draining.push(process);
        }
    }

    let current = u16::try_from(state.slots.len()).unwrap_or(u16::MAX);
    let wanted = scaling::desired(pool, current, load, room, &mut state.pace, now);
    if wanted != current {
        tracing::info!(target: "wident_polaris", app = %app.name, pool = %pool.name, from = current, to = wanted, "Resizing a pool");
    }
    while state.slots.len() < usize::from(wanted) {
        state.slots.push(Slot::new());
    }
    while state.slots.len() > usize::from(wanted) {
        if let Some(mut process) = state.slots.pop().and_then(|slot| slot.process) {
            process.stop();
            state.draining.push(process);
        }
    }

    for slot in &mut state.slots {
        if slot.process.is_some() || slot.retry_at.is_some_and(|at| now < at) {
            continue;
        }

        match Process::spawn(app, pool, std::sync::Arc::clone(&slot.output)) {
            Ok(process) => {
                slot.process = Some(process);
                slot.retry_at = None;
            }
            Err(error) => {
                slot.crashes += 1;
                slot.last_exit = Some(format!("could not start: {error}"));
                slot.retry_at = Some(now + Duration::from_secs(1 << slot.crashes.min(6)).min(MAX_BACKOFF));
                tracing::error!(target: "wident_polaris", app = %app.name, program = %app.program().display(), %error, "Could not start a worker");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::Group;

    fn pool(queue: &str, running: usize, group: Option<&Group>) -> PoolState {
        PoolState {
            pool: Pool {
                name: format!("site:{queue}"),
                queues: vec![queue.to_owned()],
                group: group.cloned(),
                ..Pool::default()
            },
            slots: (0..running).map(|_| Slot::new()).collect(),
            draining: Vec::new(),
            pace: Pace::default(),
        }
    }

    #[test]
    fn balanced_queues_share_one_budget_of_processes() {
        let site = Group {
            name: "site".to_owned(),
            max_processes: 8,
        };
        let pools = [
            pool("mail", 2, Some(&site)),
            pool("default", 5, Some(&site)),
            pool("reports", 4, None),
        ];

        assert_eq!(room(&pools, 0), 1, "eight in all, seven running");
        assert_eq!(room(&pools, 1), 1);
        assert_eq!(room(&pools, 2), u16::MAX, "a pool of its own has no shared budget");
    }
}
