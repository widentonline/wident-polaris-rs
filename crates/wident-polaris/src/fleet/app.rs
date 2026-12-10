use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use wident_polaris_api::Runtime;
use wident_polaris_api::connector::Registration;

use super::pool::{Pool, PoolFile};
use super::valid_name;

/// An application's `polaris.toml`, as its repository holds it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppFile {
    #[serde(default)]
    queues: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    workers: Vec<PoolFile>,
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

        let file: AppFile =
            toml::from_str(&registration.config).map_err(|error| format!("polaris.toml: {}", error.message()))?;
        Self::build(name, registration.runtime, dir, registration.command.clone(), file)
            .map_err(|error| format!("polaris.toml: {error}"))
    }

    fn build(name: &str, runtime: Runtime, dir: PathBuf, command: Vec<String>, file: AppFile) -> Result<Self, String> {
        let pools = if file.workers.is_empty() {
            vec![PoolFile::default().resolve(runtime, 0)?]
        } else {
            let pools: Vec<Pool> = file
                .workers
                .into_iter()
                .enumerate()
                .map(|(index, pool)| {
                    pool.resolve(runtime, index)
                        .map_err(|error| format!("workers[{index}]: {error}"))
                })
                .collect::<Result<_, _>>()?;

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
            pools,
        })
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
}
