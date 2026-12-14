use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use wident_polaris_api::Runtime;
use wident_polaris_api::connector::Registration;

use super::pool::{Pool, PoolFile};
use super::valid_name;

/// An application's `polaris.toml`, as its repository holds it, its environment's overrides
/// applied.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppFile {
    #[serde(default)]
    queues: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    waits: BTreeMap<String, u64>,
    #[serde(default)]
    keep: KeepFile,
    #[serde(default)]
    silenced: Vec<String>,
    #[serde(default)]
    silenced_tags: Vec<String>,
    #[serde(default)]
    workers: Vec<PoolFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeepFile {
    completed: Option<u64>,
    failed: Option<u64>,
}

/// How long Polaris keeps an application's job runs, in seconds. `None` is `POLARIS_KEEP_HOURS`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Keep {
    /// Runs that succeeded. Nobody reads them for long, and a busy queue writes thousands.
    pub completed: Option<u64>,
    /// Runs that failed or were retried: the history somebody goes looking for.
    pub failed: Option<u64>,
}

impl Keep {
    pub fn is_default(&self) -> bool {
        self.completed.is_none() && self.failed.is_none()
    }
}

/// An application Polaris manages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub name: String,
    pub runtime: Runtime,
    /// Where its commands and workers run, so its `.env` applies.
    pub dir: PathBuf,
    /// The program and its first arguments: its binary, or `php` and `artisan`.
    pub command: Vec<String>,
    /// Queues to watch besides those its workers work, as `connection:queue`.
    pub queues: Vec<String>,
    /// Variables its processes get. They get nothing else of Polaris's environment but `PATH`,
    /// `HOME`, `LANG` and `TZ`, so Polaris's own settings never leak into an application.
    pub env: BTreeMap<String, String>,
    /// Seconds a queue's oldest job may wait before the application needs a look, by
    /// `connection:queue` or by bare queue name.
    pub waits: BTreeMap<String, u64>,
    pub keep: Keep,
    /// Jobs, by name, whose runs that succeed stay out of the list: Horizon's `silenced`.
    pub silenced: Vec<String>,
    /// ... and jobs carrying one of these tags: Horizon's `silenced_tags`.
    pub silenced_tags: Vec<String>,
    pub pools: Vec<Pool>,
}

impl AppConfig {
    /// Reads what a deploy sent, with the `polaris.toml` it carried.
    ///
    /// # Errors
    ///
    /// Fails, in words for the deploy's output, on a registration Polaris cannot run.
    pub fn from_registration(registration: &Registration) -> Result<Self, String> {
        let name = registration.app.trim();
        if !valid_name(name) {
            return Err(format!(
                "The application name `{name}` may hold only lowercase letters, digits, `-` and `_`: set POLARIS_APP."
            ));
        }

        let dir = PathBuf::from(&registration.dir);
        if !dir.is_absolute() {
            return Err(format!("The folder {} is not an absolute path.", dir.display()));
        }
        match registration.command.first() {
            Some(program) if Path::new(program).is_absolute() => {}
            _ => return Err("The command must start with the absolute path of a program.".to_owned()),
        }

        let table: toml::Table =
            toml::from_str(&registration.config).map_err(|error| format!("polaris.toml: {}", error.message()))?;
        let table = for_environment(table, registration.environment.as_deref())
            .map_err(|error| format!("polaris.toml: {error}"))?;
        let file = AppFile::deserialize(table).map_err(|error| format!("polaris.toml: {}", error.message()))?;
        Self::build(name, registration.runtime, dir, registration.command.clone(), file)
            .map_err(|error| format!("polaris.toml: {error}"))
    }

    fn build(name: &str, runtime: Runtime, dir: PathBuf, command: Vec<String>, file: AppFile) -> Result<Self, String> {
        let pools = if file.workers.is_empty() {
            PoolFile::default().resolve(runtime, 0)?
        } else {
            let pools: Vec<Pool> = file
                .workers
                .into_iter()
                .enumerate()
                .map(|(index, pool)| {
                    pool.resolve(runtime, index)
                        .map_err(|error| format!("workers[{index}]: {error}"))
                })
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .flatten()
                .collect();

            let mut names: Vec<&str> = pools.iter().map(|pool| pool.name.as_str()).collect();
            names.sort_unstable();
            if let Some(twice) = names.windows(2).find(|pair| pair[0] == pair[1]) {
                return Err(format!(
                    "two workers are named `{}`: give each its own `name`",
                    twice[0]
                ));
            }

            pools
        };

        Ok(Self {
            name: name.to_owned(),
            runtime,
            dir,
            command,
            queues: file.queues,
            env: file.env,
            waits: file.waits,
            keep: Keep {
                completed: file.keep.completed,
                failed: file.keep.failed,
            },
            silenced: file.silenced,
            silenced_tags: file.silenced_tags,
            pools,
        })
    }

    /// Whether a run of the job `name` with these tags is left out of the list when it succeeds.
    pub fn silences(&self, name: &str, tags: &[String]) -> bool {
        self.silenced.iter().any(|silenced| silenced == name) || tags.iter().any(|tag| self.silenced_tags.contains(tag))
    }

    /// Seconds the oldest job of `connection:queue` may wait, when `polaris.toml` says.
    pub fn wait_limit(&self, connection: &str, queue: &str) -> Option<u64> {
        self.waits
            .get(&format!("{connection}:{queue}"))
            .or_else(|| self.waits.get(queue))
            .copied()
    }

    /// The program that starts the application's commands.
    pub fn program(&self) -> &Path {
        Path::new(self.command.first().map_or("", String::as_str))
    }

    /// The file whose change means new code: a Rust application's binary. A PHP application's code
    /// changes under the same `php`, so only its deploy says so.
    pub fn watched(&self) -> Option<&Path> {
        (self.runtime == Runtime::Rust).then(|| self.program())
    }

    /// The queues `polaris:probe` is asked about: each pool's queues, on the pool's connection,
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

/// Applies the `[environments.<environment>]` table of a `polaris.toml`, as Horizon applies its
/// `environments`, and drops the rest.
///
/// A key of the environment's table replaces the file's own, except `workers`: that one is a table
/// of worker names, each holding the settings that change for that worker.
///
/// ```toml
/// [[workers]]
/// name = "site"
/// max_processes = 1
///
/// [environments.production.workers.site]
/// max_processes = 8
/// ```
fn for_environment(mut table: toml::Table, environment: Option<&str>) -> Result<toml::Table, String> {
    let environments = match table.remove("environments") {
        None => return Ok(table),
        Some(toml::Value::Table(environments)) => environments,
        Some(_) => return Err("`environments` must be a table of environment names".to_owned()),
    };
    let Some(overrides) = environment.and_then(|environment| environments.get(environment)) else {
        return Ok(table);
    };
    let environment = environment.unwrap_or_default();
    let toml::Value::Table(overrides) = overrides else {
        return Err(format!("`environments.{environment}` must be a table"));
    };

    for (key, value) in overrides {
        if key != "workers" {
            table.insert(key.clone(), value.clone());
            continue;
        }

        let toml::Value::Table(by_name) = value else {
            return Err(format!(
                "`environments.{environment}.workers` must be a table of worker names"
            ));
        };
        let mut workers = match table.remove("workers") {
            None => Vec::new(),
            Some(toml::Value::Array(workers)) => workers,
            Some(_) => return Err("`workers` must be a list: write each as `[[workers]]`".to_owned()),
        };

        for (name, settings) in by_name {
            let toml::Value::Table(settings) = settings else {
                return Err(format!("`environments.{environment}.workers.{name}` must be a table"));
            };
            let worker = workers
                .iter_mut()
                .enumerate()
                .find(|(index, worker)| worker_name(worker, *index).as_deref() == Some(name.as_str()))
                .and_then(|(_, worker)| worker.as_table_mut())
                .ok_or_else(|| format!("`environments.{environment}.workers.{name}`: no worker is named `{name}`"))?;
            for (setting, value) in settings {
                worker.insert(setting.clone(), value.clone());
            }
        }

        table.insert("workers".to_owned(), toml::Value::Array(workers));
    }

    Ok(table)
}

/// The name a `[[workers]]` entry resolves to, as [`PoolFile`] names it.
fn worker_name(worker: &toml::Value, index: usize) -> Option<String> {
    let worker = worker.as_table()?;
    let named = worker.get("name").and_then(toml::Value::as_str);
    let first_queue = worker
        .get("queues")
        .and_then(toml::Value::as_array)
        .and_then(|queues| queues.first())
        .and_then(toml::Value::as_str);

    Some(named.or(first_queue).map_or_else(
        || {
            if index == 0 {
                "default".to_owned()
            } else {
                format!("pool-{index}")
            }
        },
        str::to_owned,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(runtime: Runtime, config: &str) -> Registration {
        Registration {
            app: "shop".to_owned(),
            runtime,
            dir: "/srv/shop".to_owned(),
            command: vec!["/srv/shop/app".to_owned()],
            config: config.to_owned(),
            environment: None,
        }
    }

    #[test]
    fn reads_the_workers_of_a_registration() {
        let shop = AppConfig::from_registration(&registration(
            Runtime::Rust,
            r#"
            queues = ["redis:reports"]
            env = { RUST_LOG = "info" }

            [[workers]]
            connection = "redis"
            queues = ["high", "default"]
            concurrency = 8
            max_processes = 3
            memory = 512
            "#,
        ))
        .unwrap();

        assert_eq!(shop.dir, Path::new("/srv/shop"));
        assert_eq!(shop.watched(), Some(Path::new("/srv/shop/app")));
        assert_eq!(shop.env.get("RUST_LOG").map(String::as_str), Some("info"));
        assert_eq!(shop.pools.len(), 1);
        assert_eq!(shop.pools[0].queues, ["high", "default"]);
        assert_eq!(
            (
                shop.pools[0].concurrency,
                shop.pools[0].min_processes,
                shop.pools[0].max_processes,
                shop.pools[0].memory
            ),
            (8, 1, 3, Some(512))
        );
        assert_eq!(shop.probed_queues(), ["redis:default", "redis:high", "redis:reports"]);

        let bare = AppConfig::from_registration(&registration(Runtime::Php, "")).unwrap();
        assert_eq!(bare.pools.len(), 1, "an application without workers gets one");
        assert_eq!(bare.watched(), None);
        assert_eq!(bare.probed_queues(), Vec::<String>::new());
    }

    #[test]
    fn refuses_what_it_cannot_run() {
        let refused = |change: &dyn Fn(&mut Registration)| {
            let mut registration = registration(Runtime::Rust, "");
            change(&mut registration);
            AppConfig::from_registration(&registration).unwrap_err()
        };

        assert!(refused(&|r| r.app = "Shop".to_owned()).contains("POLARIS_APP"));
        assert!(refused(&|r| r.dir = "shop".to_owned()).contains("absolute"));
        assert!(refused(&|r| r.command = vec!["app".to_owned()]).contains("absolute"));
        assert!(refused(&|r| r.config = "colour = 'red'".to_owned()).contains("colour"));
        assert!(
            refused(&|r| r.config = "[[workers]]\nprocesses = 3\nmax_processes = 2".to_owned())
                .contains("max_processes")
        );
        assert!(
            refused(&|r| r.config = "[[workers]]\nqueues = ['a']\n[[workers]]\nqueues = ['a']".to_owned())
                .contains("named")
        );
        assert!(refused(&|r| r.config = "[[workers]]\ntimeout = 60".to_owned()).contains("job"));
        assert!(
            refused(&|r| {
                r.runtime = Runtime::Php;
                r.config = "[[workers]]\nconcurrency = 4".to_owned();
            })
            .contains("processes")
        );
    }

    #[test]
    fn applies_the_overrides_of_the_environment_it_runs_in() {
        let file = r#"
            [waits]
            "redis:mail" = 60
            default = 600

            [keep]
            completed = 3600
            failed = 604800

            [[workers]]
            name = "site"
            connection = "redis"
            queues = ["mail", "subscriptions", "default"]
            max_processes = 1
            memory = 192
            tries = 3
            timeout = 60

            [environments.production.workers.site]
            max_processes = 8

            [environments.local.workers.site]
            max_processes = 3

            [environments.local.waits]
            "redis:mail" = 5
        "#;
        let in_env = |environment: Option<&str>| {
            let mut registration = registration(Runtime::Php, file);
            registration.environment = environment.map(str::to_owned);
            AppConfig::from_registration(&registration).unwrap()
        };

        let production = in_env(Some("production"));
        assert_eq!(production.pools[0].max_processes, 8);
        assert_eq!(
            production.pools[0].memory,
            Some(192),
            "what the override does not name stays"
        );
        assert_eq!(production.wait_limit("redis", "mail"), Some(60));
        assert_eq!(
            production.wait_limit("redis", "default"),
            Some(600),
            "a bare queue name matches any connection"
        );
        assert_eq!(production.wait_limit("redis", "subscriptions"), None);
        assert_eq!(
            production.keep,
            Keep {
                completed: Some(3600),
                failed: Some(604800)
            }
        );

        let local = in_env(Some("local"));
        assert_eq!(local.pools[0].max_processes, 3);
        assert_eq!(local.wait_limit("redis", "mail"), Some(5));
        assert_eq!(
            local.wait_limit("redis", "default"),
            None,
            "a table the environment sets replaces the file's"
        );

        assert_eq!(in_env(Some("staging")).pools[0].max_processes, 1);
        assert_eq!(in_env(None).pools[0].max_processes, 1);
    }

    #[test]
    fn refuses_an_override_of_a_worker_that_does_not_exist() {
        let mut registration = registration(
            Runtime::Php,
            "[[workers]]\nname = 'site'\n[environments.production.workers.mail]\nmax_processes = 2",
        );
        registration.environment = Some("production".to_owned());

        let error = AppConfig::from_registration(&registration).unwrap_err();

        assert!(error.contains("no worker is named `mail`"), "{error}");
    }

    #[test]
    fn the_example_file_is_one_polaris_reads() {
        let mut registration = registration(Runtime::Rust, include_str!("../../../../polaris.example.toml"));
        registration.environment = Some("production".to_owned());

        let app = AppConfig::from_registration(&registration).unwrap();

        // `main` is balanced `auto`: a pool for each queue, sharing production's eight processes.
        let main = app.pools.iter().find(|pool| pool.name == "main:images").unwrap();
        assert_eq!(main.group.as_ref().unwrap().max_processes, 8);
        assert_eq!(main.nice, Some(10));
        assert_eq!(app.silenced, ["App\\Jobs\\Heartbeat"]);
        assert_eq!(app.wait_limit("redis", "mail"), Some(60));
        assert_eq!(app.keep.completed, Some(3600));
    }
}
