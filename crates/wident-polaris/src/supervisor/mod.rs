//! Runs each application's workers: starts them, starts them again when they exit, restarts them
//! on new code, and sizes each pool to its queues.
//!
//! [`Supervisor::tick`] does one round of all of it. Polaris's server calls it every second, and
//! [`Supervisor::shutdown`] once as it stops. A stopped worker finishes the jobs it holds first:
//! Polaris sends it `SIGTERM`, which `queue:work` traps, and kills it only past the pool's
//! `stop_timeout`.

mod process;
pub mod scaling;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use wident_polaris_api::{Worker, WorkerState};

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
    pools: Vec<PoolState>,
    stamp: Option<Stamp>,
    restart_requested: bool,
    deployed_at: Option<i64>,
}

impl AppState {
    fn new(app: &AppConfig) -> Self {
        Self {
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
            stamp: stamp(&app.binary),
            restart_requested: false,
            deployed_at: None,
        }
    }
}

/// What the supervisor knows of an application's queues, for sizing its pools.
pub trait Loads {
    /// The load on the application's queues that the pool works, or `None` when unknown.
    fn load(&self, app: &str, pool: &Pool) -> Option<Load>;
}

/// Every application's workers.
pub struct Supervisor {
    fleet: Arc<Fleet>,
    apps: Mutex<BTreeMap<String, AppState>>,
}

impl Supervisor {
    pub fn new(fleet: Arc<Fleet>) -> Self {
        Self {
            fleet,
            apps: Mutex::default(),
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
        let mut apps = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
        apps.entry(app.to_owned())
            .or_insert_with(|| AppState::new(config))
            .restart_requested = true;

        true
    }

    /// One round: notice new binaries, reap exited workers, size the pools and start what is
    /// missing.
    pub fn tick(&self, loads: &dyn Loads) {
        let now = Instant::now();
        let mut apps = self.apps.lock().unwrap_or_else(PoisonError::into_inner);

        for config in self.fleet.apps() {
            let state = apps.entry(config.name.clone()).or_insert_with(|| AppState::new(config));

            let current = stamp(&config.binary);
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

            for pool in &mut state.pools {
                tend(config, pool, loads.load(&config.name, &pool.pool), now);
            }
        }
    }

    /// Asks every worker to finish its jobs and exit, and waits for them up to `grace`. Workers
    /// still running past it carry on alone until their jobs end.
    pub async fn shutdown(&self, grace: Duration) {
        let mut stopping: Vec<Process> = {
            let mut apps = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
            apps.values_mut()
                .flat_map(|app| app.pools.iter_mut())
                .flat_map(|pool| {
                    let running = pool.slots.iter_mut().filter_map(|slot| slot.process.take());
                    running.chain(pool.draining.drain(..)).collect::<Vec<_>>()
                })
                .collect()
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
        let apps = self.apps.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = apps.get(app) else {
            return Vec::new();
        };
        let mut workers = Vec::new();

        for pool in &state.pools {
            let base = |id: String, state: WorkerState| Worker {
                id,
                connection: pool.pool.connection.clone(),
                queues: pool.pool.queues.clone(),
                concurrency: pool.pool.concurrency,
                state,
                pid: None,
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
                    started_at: Some(process.started_at),
                    output: process::lines(&process.output),
                    ..base(
                        format!("{app}:{}:stopping-{}", pool.pool.name, index + 1),
                        WorkerState::Stopping,
                    )
                });
            }
        }

        workers
    }

    /// When the application's workers last restarted on new code.
    pub fn deployed_at(&self, app: &str) -> Option<i64> {
        self.apps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(app)
            .and_then(|state| state.deployed_at)
    }
}

/// One round for one pool.
fn tend(app: &AppConfig, state: &mut PoolState, load: Option<Load>, now: Instant) {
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
        if status.success() {
            // `--max-jobs` or `--max-time` ran out: a fresh process starts at once.
            slot.retry_at = None;
        } else {
            slot.crashes += 1;
            let backoff = Duration::from_secs(1 << slot.crashes.min(6)).min(MAX_BACKOFF);
            slot.retry_at = Some(now + backoff);
            tracing::warn!(target: "wident_polaris", app = %app.name, pool = %pool.name, %status, "A worker exited: starting it again in {}s", backoff.as_secs());
        }
    }

    let current = u16::try_from(state.slots.len()).unwrap_or(u16::MAX);
    let wanted = scaling::desired(pool, current, load, &mut state.pace, now);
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
                tracing::error!(target: "wident_polaris", app = %app.name, binary = %app.binary.display(), %error, "Could not start a worker");
            }
        }
    }
}
