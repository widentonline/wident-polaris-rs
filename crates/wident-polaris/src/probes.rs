//! The last thing each application said about its queues.

use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use wident_polaris_api::connector::Probe;

use crate::fleet::Pool;
use crate::supervisor::Loads;
use crate::supervisor::scaling::Load;

/// An application's last probe, and the error of the last one that failed.
#[derive(Debug, Clone, Default)]
pub struct ProbeState {
    pub probe: Option<Probe>,
    /// When `probe` was taken.
    pub at: Option<i64>,
    /// Why the last probe failed, until one succeeds again.
    pub error: Option<String>,
}

/// Every application's last probe.
#[derive(Default)]
pub struct Probes {
    states: RwLock<BTreeMap<String, ProbeState>>,
}

impl Probes {
    pub fn get(&self, app: &str) -> ProbeState {
        self.states
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(app)
            .cloned()
            .unwrap_or_default()
    }

    pub fn succeeded(&self, app: &str, probe: Probe) {
        let mut states = self.states.write().unwrap_or_else(PoisonError::into_inner);
        let state = states.entry(app.to_owned()).or_default();
        state.probe = Some(probe);
        state.at = Some(laravel::now().timestamp().as_second());
        state.error = None;
    }

    pub fn failed(&self, app: &str, error: String) {
        self.states
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(app.to_owned())
            .or_default()
            .error = Some(error);
    }
}

impl Loads for Probes {
    fn load(&self, app: &str, pool: &Pool) -> Option<Load> {
        let states = self.states.read().unwrap_or_else(PoisonError::into_inner);
        let probe = states.get(app)?.probe.as_ref()?;
        let default = (!probe.default_connection.is_empty()).then_some(probe.default_connection.as_str());
        let mut load = Load::default();
        let mut counted = false;

        for queue in probe
            .queues
            .iter()
            .filter(|queue| pool.works(&queue.connection, &queue.queue, default))
        {
            let Some(sizes) = queue.sizes else {
                continue;
            };
            counted = true;
            load.pending += sizes.pending;
            load.wait_seconds = load.wait_seconds.max(sizes.wait_seconds);
        }

        counted.then_some(load)
    }
}
