//! The applications Polaris manages.
//!
//! An application joins on its first deploy, when its connector sends a
//! [`Registration`](wident_polaris_api::connector::Registration): where it runs, how to start its
//! commands, and the `polaris.toml` from its repository. Polaris keeps the registration in its
//! database, so it knows the application again after a restart, and every later deploy replaces
//! it. The fleet changes while Polaris runs: the supervisor starts, restarts and stops workers to
//! match it.
//!
//! An application's `polaris.toml`:
//!
//! ```toml
//! queues = ["redis:reports"]          # more queues to watch than the workers work
//!
//! [[workers]]
//! connection = "redis"
//! queues = ["high", "default"]
//! concurrency = 8                     # Rust only: jobs each process runs at once
//! processes = 1
//! max_processes = 4                   # scale out while jobs wait
//! memory = 512                        # megabytes: past it, a worker restarts after its jobs
//!
//! [waits]                             # seconds the oldest job may wait before it needs a look
//! "redis:high" = 60
//!
//! [keep]                              # seconds the job runs are kept
//! completed = 3600
//! failed = 604800
//!
//! [environments.production.workers.high]
//! max_processes = 8                   # what changes when APP_ENV is `production`
//! ```

mod app;
mod pool;

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

pub use app::{AppConfig, AppFile, Keep};
pub use pool::{Balance, Group, Pool, PoolFile, ScaleBy};

/// Every application Polaris manages, by name.
#[derive(Debug, Default)]
pub struct Fleet {
    apps: RwLock<BTreeMap<String, Arc<AppConfig>>>,
}

/// A copy of the applications as they are now: a fleet of its own, which later changes to this one
/// do not reach.
impl Clone for Fleet {
    fn clone(&self) -> Self {
        Self {
            apps: RwLock::new(self.apps.read().unwrap_or_else(PoisonError::into_inner).clone()),
        }
    }
}

impl Fleet {
    /// Builds a fleet from applications already resolved.
    pub fn from_apps(apps: impl IntoIterator<Item = AppConfig>) -> Self {
        Self {
            apps: RwLock::new(apps.into_iter().map(|app| (app.name.clone(), Arc::new(app))).collect()),
        }
    }

    pub fn get(&self, name: &str) -> Option<Arc<AppConfig>> {
        self.apps
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .cloned()
    }

    /// The applications, by name, as they are now.
    pub fn apps(&self) -> Vec<Arc<AppConfig>> {
        self.apps
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.read().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    /// Adds the application, or replaces the one of the same name.
    pub fn insert(&self, app: AppConfig) -> Arc<AppConfig> {
        let app = Arc::new(app);
        self.apps
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(app.name.clone(), Arc::clone(&app));

        app
    }

    /// Takes the application off the fleet.
    pub fn remove(&self, name: &str) -> Option<Arc<AppConfig>> {
        self.apps.write().unwrap_or_else(PoisonError::into_inner).remove(name)
    }
}

/// Whether `name` is fit for a URL and a log line: lowercase letters, digits, `-` and `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '-' | '_')
        })
}
