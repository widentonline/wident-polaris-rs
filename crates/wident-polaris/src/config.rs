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

    /// The lowest user ID Polaris runs an application's processes as: an application whose folder
    /// belongs to root or to a system user below it is refused. 1000, the first account on Debian
    /// and Ubuntu, unless set.
    #[env("POLARIS_MIN_UID", default = 1000)]
    pub min_uid: u32,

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

    /// Who gets an email when an application needs a look, separated by commas: Horizon's
    /// `routeMailNotificationsTo`. Sent through `MAIL_MAILER`.
    #[env("POLARIS_NOTIFY_MAIL")]
    pub notify_mail: Option<String>,

    /// A Slack incoming webhook that gets the same: Horizon's `routeSlackNotificationsTo`.
    #[env("POLARIS_NOTIFY_SLACK")]
    pub notify_slack: Option<String>,

    /// Minutes before Polaris tells again of a problem that lasts.
    #[env("POLARIS_NOTIFY_REPEAT_MINUTES", default = 60)]
    pub notify_repeat_minutes: u64,
}

impl PolarisConfig {
    /// Where the applications' connectors send what they report.
    pub fn connect_url(&self) -> String {
        match &self.connect_url {
            Some(url) if !url.trim().is_empty() => url.trim().trim_end_matches('/').to_owned(),
            _ => laravel::config().app.url.clone(),
        }
    }

    /// The email addresses notifications go to.
    pub fn notify_mail(&self) -> Vec<String> {
        self.notify_mail
            .as_deref()
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|address| !address.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The Slack webhook notifications go to.
    pub fn notify_slack(&self) -> Option<&str> {
        self.notify_slack
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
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
