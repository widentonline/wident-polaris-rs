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
    stop_timeout: Option<u64>,
}

/// A group of identical `queue:work` processes of one application.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// How long a stopping process may take to finish its jobs before it is killed, in seconds.
    pub stop_timeout: u64,
}

impl PoolFile {
    pub(super) fn resolve(self, runtime: Runtime, index: usize) -> Result<Pool, String> {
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
            stop_timeout: self.stop_timeout.unwrap_or(300),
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
        if runtime == Runtime::Php {
            // PHP's own check stops a worker past 128 MB unless told otherwise: Polaris's limit,
            // or none it would hit first.
            arguments.push(format!("--memory={}", self.memory.unwrap_or(4096)));
            arguments.extend(self.timeout.map(|seconds| format!("--timeout={seconds}")));
            arguments.extend(self.tries.map(|tries| format!("--tries={tries}")));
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
        .unwrap();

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
        .unwrap();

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
}
