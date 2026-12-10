use serde::Deserialize;

/// A group of identical workers as `horizon.toml` writes it.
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
    /// Jobs each process runs at once.
    pub concurrency: u16,
    /// Processes that always run.
    pub min_processes: u16,
    /// Processes that run at most, while jobs wait.
    pub max_processes: u16,
    /// A process stops, and Horizon starts a fresh one, after this many jobs.
    pub max_jobs: Option<u64>,
    /// A process stops, and Horizon starts a fresh one, after this many seconds.
    pub max_time: Option<u64>,
    /// Another process starts once the oldest waiting job has waited this many seconds.
    pub scale_after_wait: u64,
    /// How long a stopping process may take to finish its jobs before it is killed, in seconds.
    pub stop_timeout: u64,
}

impl PoolFile {
    pub(super) fn resolve(self, app: &str, index: usize) -> Result<Pool, String> {
        let concurrency = self.concurrency.unwrap_or(1);
        let min_processes = self.processes.unwrap_or(1);
        let max_processes = self.max_processes.unwrap_or(min_processes);

        if concurrency == 0 {
            return Err("`concurrency` must be at least 1".to_owned());
        }
        if max_processes < min_processes || max_processes == 0 {
            return Err("`max_processes` must be at least `processes`, and at least 1".to_owned());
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
                "the pool name `{name}` of {app} may hold only lowercase letters, digits, `-` and `_`"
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
            scale_after_wait: self.scale_after_wait.unwrap_or(30),
            stop_timeout: self.stop_timeout.unwrap_or(300),
        })
    }
}

impl Pool {
    /// The arguments that start one of the pool's workers.
    pub fn worker_arguments(&self) -> Vec<String> {
        let mut arguments = vec!["queue:work".to_owned()];

        arguments.extend(self.connection.clone());
        if !self.queues.is_empty() {
            arguments.push(format!("--queue={}", self.queues.join(",")));
        }
        arguments.push(format!("--concurrency={}", self.concurrency));
        arguments.extend(self.max_jobs.map(|jobs| format!("--max-jobs={jobs}")));
        arguments.extend(self.max_time.map(|seconds| format!("--max-time={seconds}")));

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
        .resolve("shop", 0)
        .unwrap();

        assert_eq!(pool.name, "high");
        assert_eq!(
            pool.worker_arguments(),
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
}
