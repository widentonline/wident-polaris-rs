use std::path::PathBuf;

use laravel::config::Section;

/// The shortest key Polaris trusts.
pub const MIN_KEY: usize = 32;

/// What the applications sign with, where they may run, and how long Polaris keeps what they
/// report.
#[derive(Debug, Clone, Section)]
pub struct PolarisConfig {
    /// The key every application's connector signs with: it registers an application on deploy,
    /// so whoever holds it can have Polaris run a program in the allowed folders. At least 32
    /// characters; without it, Polaris takes no registration and no event.
    #[env("POLARIS_KEY")]
    pub key: Option<String>,

    /// The folders an application may run from, separated by commas: an application registered
    /// elsewhere is refused. Polaris's own home folder when unset.
    #[env("POLARIS_ALLOWED_DIRS")]
    pub allowed_dirs: Option<String>,

    /// Hours a job run and a queue snapshot are kept.
    #[env("POLARIS_KEEP_HOURS", default = 168)]
    pub keep_hours: i64,

    /// Seconds between two probes of an application's queues.
    #[env("POLARIS_PROBE_SECONDS", default = 5)]
    pub probe_seconds: u64,

    /// Whether Polaris runs the applications' workers. Off, it only shows what they report, for
    /// workers that another supervisor runs.
    #[env("POLARIS_SUPERVISE", default = true)]
    pub supervise: bool,

    /// Where the applications reach Polaris, given to their processes as `POLARIS_URL`. `APP_URL`
    /// when unset.
    #[env("POLARIS_CONNECT_URL")]
    pub connect_url: Option<String>,
}

impl PolarisConfig {
    /// Where the applications' connectors send what they report.
    pub fn connect_url(&self) -> String {
        match &self.connect_url {
            Some(url) if !url.trim().is_empty() => url.trim().trim_end_matches('/').to_owned(),
            _ => laravel::config().app.url.clone(),
        }
    }

    /// The key, once it is long enough to trust.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref().map(str::trim).filter(|key| key.len() >= MIN_KEY)
    }

    /// The folders an application may run from: those set, or Polaris's home folder.
    pub fn allowed_dirs(&self) -> Vec<PathBuf> {
        match self.allowed_dirs.as_deref().map(str::trim) {
            Some(dirs) if !dirs.is_empty() => dirs
                .split(',')
                .map(str::trim)
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .collect(),
            _ => std::env::var_os("HOME").map(PathBuf::from).into_iter().collect(),
        }
    }
}
