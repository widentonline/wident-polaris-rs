use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::pool::{Pool, PoolFile};
use super::valid_name;

/// The shortest token Horizon accepts from `horizon.toml`.
const MIN_TOKEN: usize = 16;

/// An application as `horizon.toml` writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppFile {
    dir: PathBuf,
    binary: PathBuf,
    token: Option<String>,
    token_env: Option<String>,
    #[serde(default)]
    queues: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    workers: Vec<PoolFile>,
}

/// An application Horizon manages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub name: String,
    /// Where its commands and workers run, so its `.env` applies.
    pub dir: PathBuf,
    pub binary: PathBuf,
    /// What its connector signs with.
    pub token: String,
    /// Queues to watch besides those its workers work, as `connection:queue`.
    pub queues: Vec<String>,
    /// Variables its processes get. They get nothing else of Horizon's environment but `PATH`,
    /// `HOME`, `LANG` and `TZ`, so Horizon's own settings never leak into an application.
    pub env: BTreeMap<String, String>,
    pub pools: Vec<Pool>,
}

impl AppFile {
    pub(super) fn resolve(
        self,
        name: &str,
        base: &Path,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<AppConfig, String> {
        if !valid_name(name) {
            return Err("the name may hold only lowercase letters, digits, `-` and `_`".to_owned());
        }

        let token = match (self.token, self.token_env) {
            (Some(token), None) => token,
            (None, Some(variable)) => {
                env(&variable).ok_or_else(|| format!("`token_env` names {variable}, which is not set"))?
            }
            (Some(_), Some(_)) => return Err("set `token` or `token_env`, not both".to_owned()),
            (None, None) => return Err("set `token` or `token_env`: the connector signs with it".to_owned()),
        };
        let token = token.trim().to_owned();
        if token.len() < MIN_TOKEN {
            return Err(format!("the token must be at least {MIN_TOKEN} characters"));
        }

        let dir = base.join(self.dir);
        let binary = dir.join(self.binary);
        let pools = if self.workers.is_empty() {
            vec![PoolFile::default().resolve(name, 0)?]
        } else {
            self.workers
                .into_iter()
                .enumerate()
                .map(|(index, pool)| {
                    pool.resolve(name, index)
                        .map_err(|error| format!("workers[{index}]: {error}"))
                })
                .collect::<Result<_, _>>()?
        };

        Ok(AppConfig {
            name: name.to_owned(),
            dir,
            binary,
            token,
            queues: self.queues,
            env: self.env,
            pools,
        })
    }
}

impl AppConfig {
    /// The queues `horizon:probe` is asked about: each pool's queues, on the pool's connection,
    /// and the extra ones, each once. The probe adds the application's default queue.
    pub fn probed_queues(&self) -> Vec<String> {
        let mut queues: Vec<String> = self
            .pools
            .iter()
            .flat_map(|pool| {
                pool.queues.iter().map(|queue| match &pool.connection {
                    Some(connection) => format!("{connection}:{queue}"),
                    None => queue.clone(),
                })
            })
            .chain(self.queues.iter().cloned())
            .collect();
        queues.sort();
        queues.dedup();

        queues
    }
}
