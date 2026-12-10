use std::path::PathBuf;

use laravel::config::Section;

/// Where Polaris finds its applications, and how long it keeps what they report.
#[derive(Debug, Clone, Section)]
pub struct PolarisConfig {
    /// The file that lists the applications, relative to where Polaris runs.
    #[env("POLARIS_APPS", default = "polaris.toml")]
    pub apps: String,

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

    /// The applications file, from the folder Polaris runs in.
    pub fn apps_path(&self) -> PathBuf {
        let path = PathBuf::from(&self.apps);

        if path.is_absolute() {
            path
        } else {
            std::env::current_dir().unwrap_or_default().join(path)
        }
    }
}
