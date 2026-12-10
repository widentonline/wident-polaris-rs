use laravel::config::Section;

/// What the package records, for how long, and who may read it.
#[derive(Debug, Clone, Section)]
pub struct HorizonConfig {
    /// Whether the worker's job runs are recorded and the API answers.
    #[env("HORIZON_ENABLED", default = true)]
    pub enabled: bool,

    /// The bearer token the desktop app sends. Without one the API answers nothing but 404, so a
    /// fresh install shows nobody its queues.
    #[env("HORIZON_TOKEN")]
    pub token: Option<String>,

    /// Where the API is served, under the application's own address.
    #[env("HORIZON_PATH", default = "horizon/api")]
    pub path: String,

    /// Queues to watch besides the default connection's default queue, as `connection:queue`, comma separated:
    /// `redis:mail,redis:subscriptions`. A queue a job ran on in the last day is watched anyway.
    #[env("HORIZON_QUEUES", default = "")]
    pub queues: String,

    /// Hours a job run and a queue snapshot are kept before `horizon:prune` deletes them.
    #[env("HORIZON_KEEP_HOURS", default = 168)]
    pub keep_hours: i64,

    /// Whether the package's migrations run with the application's. An application that owns its
    /// copy of the two tables turns this off.
    #[env("HORIZON_LOAD_MIGRATIONS", default = true)]
    pub load_migrations: bool,
}

impl HorizonConfig {
    /// The `connection:queue` pairs `HORIZON_QUEUES` names, each once.
    pub fn named_queues(&self) -> Vec<(String, String)> {
        let mut queues: Vec<(String, String)> = Vec::new();

        for entry in self.queues.split(',') {
            let Some((connection, queue)) = entry.trim().split_once(':') else {
                continue;
            };
            let pair = (connection.trim().to_owned(), queue.trim().to_owned());

            if !pair.0.is_empty() && !pair.1.is_empty() && !queues.contains(&pair) {
                queues.push(pair);
            }
        }

        queues
    }

    /// The token, when one is set and not blank.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref().map(str::trim).filter(|token| !token.is_empty())
    }
}
