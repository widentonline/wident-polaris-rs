use serde::Deserialize;
use wident_polaris_api::Runtime;

/// A group of identical workers as `polaris.toml` writes it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolFile {
    name: Option<String>,
    connection: Option<String>,
    #[serde(default)]
    queues: Vec<String>,
    concurrency: Option<u16>,
    processes: Option<u16>,
    max_processes: Option<u16>,
    max_jobs: Option<u64>,
    max_time: Option<u64>,
    memory: Option<u64>,
    timeout: Option<u64>,
    tries: Option<u32>,
    scale_after_wait: Option<u64>,
    scale_after_jobs: Option<u64>,
    scale_by: Option<ScaleBy>,
    balance: Option<Balance>,
    stop_timeout: Option<u64>,
    sleep: Option<u64>,
    rest: Option<u64>,
    backoff: Option<Backoff>,
    force: Option<bool>,
    nice: Option<u8>,
}

/// `backoff = 10` or `backoff = [10, 60, 300]`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Backoff {
    One(u64),
    Each(Vec<u64>),
}

/// How a pool with several queues spreads its processes over them, as Horizon's `balance`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Balance {
    /// Every process works every queue, in priority order.
    #[default]
    Off,
    /// Each queue gets its share of `max_processes`, fixed.
    Simple,
    /// Each queue gets `processes` of its own, and more while its jobs wait, up to
    /// `max_processes` across the queues.
    Auto,
}

/// What makes a pool grow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScaleBy {
    /// How long the oldest job has waited: `scale_after_wait` seconds.
    #[default]
    Wait,
    /// How many jobs wait: more than `scale_after_jobs` for each job the processes run at once.
    Size,
}

/// Pools that share one budget of processes: the queues of a pool balanced `auto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The pool's name in `polaris.toml`.
    pub name: String,
    /// Processes the pools run at most, together.
    pub max_processes: u16,
}

/// A group of identical `queue:work` processes of one application.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pool {
    /// Unique within the application, such as `default` or `mail`.
    pub name: String,
    /// The connection the workers work, or `None` for the application's default.
    pub connection: Option<String>,
    /// The queues, in priority order, or none for the connection's own.
    pub queues: Vec<String>,
    /// Jobs each process runs at once: always 1 for PHP.
    pub concurrency: u16,
    /// Processes that always run.
    pub min_processes: u16,
    /// Processes that run at most, while jobs wait.
    pub max_processes: u16,
    /// A process stops, and Polaris starts a fresh one, after this many jobs.
    pub max_jobs: Option<u64>,
    /// A process stops, and Polaris starts a fresh one, after this many seconds.
    pub max_time: Option<u64>,
    /// Megabytes a process may hold. Past it, Polaris asks it to finish its jobs and starts a fresh
    /// one.
    pub memory: Option<u64>,
    /// PHP only: seconds a job may run, and attempts it gets, unless the job says otherwise.
    pub timeout: Option<u64>,
    pub tries: Option<u32>,
    /// Another process starts once the oldest waiting job has waited this many seconds.
    pub scale_after_wait: u64,
    /// With `scale_by = "size"`: another process starts once more jobs wait than this many for
    /// each job the processes run at once.
    pub scale_after_jobs: u64,
    pub scale_by: ScaleBy,
    /// The pool these processes are one queue of, when it is balanced `auto`.
    pub group: Option<Group>,
    /// How long a stopping process may take to finish its jobs before it is killed, in seconds.
    pub stop_timeout: u64,
    /// Seconds a worker waits before asking again when no job is available.
    pub sleep: Option<u64>,
    /// PHP only: seconds a worker rests between two jobs.
    pub rest: Option<u64>,
    /// PHP only: seconds before a job that threw is tried again, one for each attempt.
    pub backoff: Vec<u64>,
    /// PHP only: work while the application is down for maintenance.
    pub force: bool,
    /// The processes' niceness, 0 to 19: higher yields the CPU to the web requests.
    pub nice: Option<u8>,
}

impl PoolFile {
    /// The pools the worker entry runs: itself, or one per queue when it is balanced.
    pub(super) fn resolve(self, runtime: Runtime, index: usize) -> Result<Vec<Pool>, String> {
        let balance = self.balance.unwrap_or_default();
        let pool = self.resolve_one(runtime, index)?;

        if balance == Balance::Off || pool.queues.len() < 2 {
            return Ok(vec![pool]);
        }

        let queues = u16::try_from(pool.queues.len()).unwrap_or(u16::MAX);
        let per_queue = match balance {
            Balance::Off => unreachable!(),
            // `max_processes` split evenly, the first queues taking what does not divide.
            Balance::Simple => {
                if pool.max_processes < queues {
                    return Err(format!(
                        "`balance = \"simple\"` gives each of the {queues} queues a process of its own: `max_processes` must be at least {queues}"
                    ));
                }
                (0..queues)
                    .map(|index| {
                        let share = pool.max_processes / queues + u16::from(index < pool.max_processes % queues);
                        (share, share)
                    })
                    .collect::<Vec<_>>()
            }
            // `processes` each, and room to grow into what the others leave.
            Balance::Auto => {
                let floor = pool.min_processes.max(1);
                let reserved = floor.saturating_mul(queues);
                if pool.max_processes < reserved {
                    return Err(format!(
                        "`balance = \"auto\"` keeps `processes` ({floor}) running for each of the {queues} queues: `max_processes` must be at least {reserved}"
                    ));
                }
                let ceiling = pool.max_processes - (reserved - floor);
                vec![(floor, ceiling); usize::from(queues)]
            }
        };

        let group = (balance == Balance::Auto).then(|| Group {
            name: pool.name.clone(),
            max_processes: pool.max_processes,
        });

        Ok(pool
            .queues
            .iter()
            .zip(per_queue)
            .map(|(queue, (min_processes, max_processes))| Pool {
                name: format!("{}:{queue}", pool.name),
                queues: vec![queue.clone()],
                min_processes,
                max_processes,
                group: group.clone(),
                ..pool.clone()
            })
            .collect())
    }

    fn resolve_one(self, runtime: Runtime, index: usize) -> Result<Pool, String> {
        let concurrency = self.concurrency.unwrap_or(1);
        let min_processes = self.processes.unwrap_or(1);
        let max_processes = self.max_processes.unwrap_or(min_processes);

        if concurrency == 0 {
            return Err("`concurrency` must be at least 1".to_owned());
        }
        if runtime == Runtime::Php && concurrency > 1 {
            return Err(
                "a PHP worker runs one job at a time: raise `processes` and `max_processes` instead of `concurrency`"
                    .to_owned(),
            );
        }
        if runtime == Runtime::Rust && (self.timeout.is_some() || self.tries.is_some()) {
            return Err("a Laravel Rust job sets its own `timeout` and `tries`: set them on the job".to_owned());
        }
        if max_processes < min_processes || max_processes == 0 {
            return Err("`max_processes` must be at least `processes`, and at least 1".to_owned());
        }
        if self.memory == Some(0) {
            return Err("`memory` is in megabytes, and must be at least 1".to_owned());
        }
        if runtime == Runtime::Rust {
            let php_only = [
                ("rest", self.rest.is_some()),
                ("backoff", self.backoff.is_some()),
                ("force", self.force.is_some()),
            ];
            if let Some((setting, _)) = php_only.iter().find(|(_, set)| *set) {
                return Err(format!(
                    "`{setting}` is a PHP worker's: a Laravel Rust worker has no such option, and a Rust job sets its own backoff"
                ));
            }
        }
        if self.nice.is_some_and(|nice| nice > 19) {
            return Err("`nice` goes from 0 to 19: Polaris does not raise a worker above the web requests".to_owned());
        }

        let name = self.name.or_else(|| self.queues.first().cloned()).unwrap_or_else(|| {
            if index == 0 {
                "default".to_owned()
            } else {
                format!("pool-{index}")
            }
        });
        if !super::valid_name(&name) {
            return Err(format!(
                "the worker name `{name}` may hold only lowercase letters, digits, `-` and `_`"
            ));
        }

        Ok(Pool {
            name,
            connection: self.connection,
            queues: self.queues,
            concurrency,
            min_processes,
            max_processes,
            max_jobs: self.max_jobs,
            max_time: self.max_time,
            memory: self.memory,
            timeout: self.timeout,
            tries: self.tries,
            scale_after_wait: self.scale_after_wait.unwrap_or(30),
            scale_after_jobs: self.scale_after_jobs.unwrap_or(4).max(1),
            scale_by: self.scale_by.unwrap_or_default(),
            group: None,
            stop_timeout: self.stop_timeout.unwrap_or(300),
            sleep: self.sleep,
            rest: self.rest,
            backoff: match self.backoff {
                None => Vec::new(),
                Some(Backoff::One(seconds)) => vec![seconds],
                Some(Backoff::Each(seconds)) => seconds,
            },
            force: self.force.unwrap_or(false),
            nice: self.nice,
        })
    }
}

impl Pool {
    /// The arguments that start one of the pool's workers, after the application's command.
    pub fn worker_arguments(&self, runtime: Runtime) -> Vec<String> {
        let mut arguments = vec!["queue:work".to_owned()];

        arguments.extend(self.connection.clone());
        if !self.queues.is_empty() {
            arguments.push(format!("--queue={}", self.queues.join(",")));
        }
        if runtime == Runtime::Rust {
            arguments.push(format!("--concurrency={}", self.concurrency));
        }
        arguments.extend(self.max_jobs.map(|jobs| format!("--max-jobs={jobs}")));
        arguments.extend(self.max_time.map(|seconds| format!("--max-time={seconds}")));
        arguments.extend(self.sleep.map(|seconds| format!("--sleep={seconds}")));
        if runtime == Runtime::Php {
            // PHP's own check stops a worker past 128 MB unless told otherwise: Polaris's limit,
            // or none it would hit first.
            arguments.push(format!("--memory={}", self.memory.unwrap_or(4096)));
            arguments.extend(self.timeout.map(|seconds| format!("--timeout={seconds}")));
            arguments.extend(self.tries.map(|tries| format!("--tries={tries}")));
            arguments.extend(self.rest.map(|seconds| format!("--rest={seconds}")));
            if !self.backoff.is_empty() {
                let seconds: Vec<String> = self.backoff.iter().map(u64::to_string).collect();
                arguments.push(format!("--backoff={}", seconds.join(",")));
            }
            if self.force {
                arguments.push("--force".to_owned());
            }
        }

        arguments
    }

    /// Whether the pool works `connection:queue`, given the application's default connection.
    pub fn works(&self, connection: &str, queue: &str, default_connection: Option<&str>) -> bool {
        let own = self.connection.as_deref().or(default_connection);

        own.is_none_or(|own| own == connection)
            && (self.queues.is_empty() || self.queues.iter().any(|name| name == queue))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_workers_with_the_pool_settings() {
        let pool = PoolFile {
            connection: Some("redis".to_owned()),
            queues: vec!["high".to_owned(), "default".to_owned()],
            concurrency: Some(4),
            max_jobs: Some(1000),
            ..PoolFile::default()
        }
        .resolve(Runtime::Rust, 0)
        .unwrap()
        .remove(0);

        assert_eq!(pool.name, "high");
        assert_eq!(
            pool.worker_arguments(Runtime::Rust),
            [
                "queue:work",
                "redis",
                "--queue=high,default",
                "--concurrency=4",
                "--max-jobs=1000"
            ]
        );
        assert!(pool.works("redis", "default", None));
        assert!(!pool.works("redis", "mail", None));
        assert!(!pool.works("database", "high", None));
    }

    #[test]
    fn starts_php_workers_with_their_own_flags() {
        let pool = PoolFile {
            queues: vec!["mail".to_owned()],
            memory: Some(256),
            timeout: Some(90),
            tries: Some(3),
            ..PoolFile::default()
        }
        .resolve(Runtime::Php, 0)
        .unwrap()
        .remove(0);

        assert_eq!(
            pool.worker_arguments(Runtime::Php),
            [
                "queue:work",
                "--queue=mail",
                "--memory=256",
                "--timeout=90",
                "--tries=3"
            ]
        );
    }

    fn worker(toml: &str, runtime: Runtime) -> Result<Vec<Pool>, String> {
        toml::from_str::<PoolFile>(toml)
            .map_err(|error| error.to_string())?
            .resolve(runtime, 0)
    }

    #[test]
    fn passes_the_php_worker_options_and_refuses_them_for_rust() {
        let pool = worker(
            "queues = ['mail']\nsleep = 1\nrest = 2\nbackoff = [10, 60]\nforce = true\nnice = 10",
            Runtime::Php,
        )
        .unwrap()
        .remove(0);

        assert_eq!(
            pool.worker_arguments(Runtime::Php),
            [
                "queue:work",
                "--queue=mail",
                "--sleep=1",
                "--memory=4096",
                "--rest=2",
                "--backoff=10,60",
                "--force"
            ]
        );
        assert_eq!(pool.nice, Some(10));
        assert_eq!(worker("backoff = 5", Runtime::Php).unwrap()[0].backoff, [5]);

        let rust = worker("sleep = 1", Runtime::Rust).unwrap().remove(0);
        assert!(rust.worker_arguments(Runtime::Rust).contains(&"--sleep=1".to_owned()));
        for php_only in ["rest = 1", "backoff = 1", "force = true"] {
            let error = worker(php_only, Runtime::Rust).unwrap_err();
            assert!(error.contains("PHP worker's"), "{php_only}: {error}");
        }
        assert!(worker("nice = 20", Runtime::Php).unwrap_err().contains("0 to 19"));
    }

    #[test]
    fn balances_a_pool_over_its_queues() {
        let simple = worker(
            "name = 'site'\nqueues = ['mail', 'subscriptions', 'default']\nbalance = 'simple'\nmax_processes = 8",
            Runtime::Php,
        )
        .unwrap();
        let shares: Vec<_> = simple
            .iter()
            .map(|pool| {
                (
                    pool.name.as_str(),
                    pool.queues.join(","),
                    pool.min_processes,
                    pool.max_processes,
                )
            })
            .collect();
        assert_eq!(
            shares,
            [
                ("site:mail", "mail".to_owned(), 3, 3),
                ("site:subscriptions", "subscriptions".to_owned(), 3, 3),
                ("site:default", "default".to_owned(), 2, 2),
            ]
        );
        assert!(simple.iter().all(|pool| pool.group.is_none()));

        let auto = worker(
            "name = 'site'\nqueues = ['mail', 'default']\nbalance = 'auto'\nprocesses = 1\nmax_processes = 8\nscale_by = 'size'",
            Runtime::Php,
        )
        .unwrap();
        assert_eq!(auto.len(), 2);
        assert!(
            auto.iter()
                .all(|pool| (pool.min_processes, pool.max_processes) == (1, 7))
        );
        assert!(auto.iter().all(|pool| pool.scale_by == ScaleBy::Size));
        assert_eq!(
            auto[0].group,
            Some(Group {
                name: "site".to_owned(),
                max_processes: 8
            })
        );

        assert_eq!(
            worker("queues = ['mail']\nbalance = 'auto'", Runtime::Php)
                .unwrap()
                .len(),
            1,
            "one queue has nothing to balance"
        );
        assert!(
            worker(
                "queues = ['a', 'b', 'c']\nbalance = 'simple'\nmax_processes = 2",
                Runtime::Php
            )
            .unwrap_err()
            .contains("at least 3")
        );
        assert!(
            worker(
                "queues = ['a', 'b']\nbalance = 'auto'\nprocesses = 2\nmax_processes = 3",
                Runtime::Php
            )
            .unwrap_err()
            .contains("at least 4")
        );
    }
}
