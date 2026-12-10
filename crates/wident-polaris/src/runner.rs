//! Runs an application's own command, as a shell in its folder would: its binary, or `php artisan`.
//!
//! Polaris reads an application and changes its queues only through its commands:
//! `polaris:probe` and `polaris:sync` from the connector, and the framework's `queue:retry`,
//! `queue:forget`, `queue:pause` and `queue:continue`. A test replaces [`AppRunner`] with one that
//! answers for the application.

use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;

use crate::config::PolarisConfig;
use crate::fleet::AppConfig;

/// The variables of Polaris's own environment an application's processes still get.
const PASSED_THROUGH: [&str; 4] = ["PATH", "HOME", "LANG", "TZ"];

/// How long a command may run before Polaris gives up on it.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A command of the application, in its folder, with its environment and none of Polaris's, so
/// Polaris's database and settings never reach it. Its connector learns where Polaris is, its
/// name there and how to sign from `POLARIS_URL`, `POLARIS_APP` and `POLARIS_KEY`, which the
/// application's `env` in `polaris.toml` may still override.
pub fn command(app: &AppConfig, arguments: &[String]) -> Command {
    let mut command = Command::new(app.program());

    command
        .args(app.command.iter().skip(1))
        .args(arguments)
        .current_dir(&app.dir)
        .env_clear();
    for name in PASSED_THROUGH {
        if let Ok(value) = std::env::var(name) {
            command.env(name, value);
        }
    }
    let config = laravel::config();
    let config = config.section::<PolarisConfig>();
    command
        .env("POLARIS_URL", config.connect_url())
        .env("POLARIS_APP", &app.name)
        .env("POLARIS_KEY", config.key().unwrap_or_default())
        .envs(&app.env);

    command
}

/// Runs one command of an application's binary.
#[async_trait]
pub trait AppRunner: Send + Sync + 'static {
    /// Runs the command and returns what it printed to stdout, or an error with what it printed.
    async fn run(&self, app: &AppConfig, arguments: Vec<String>) -> laravel::Result<String>;
}

/// Runs the real binary.
pub struct ProcessRunner;

#[async_trait]
impl AppRunner for ProcessRunner {
    async fn run(&self, app: &AppConfig, arguments: Vec<String>) -> laravel::Result<String> {
        let shown = arguments.join(" ");
        let output = tokio::time::timeout(TIMEOUT, command(app, &arguments).kill_on_drop(true).output())
            .await
            .map_err(|_| laravel::Error::msg(format!("`{shown}` of {} ran past {}s", app.name, TIMEOUT.as_secs())))?
            .map_err(|error| laravel::Error::msg(format!("Could not run {}: {error}", app.program().display())))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() {
            return Ok(stdout);
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(laravel::Error::msg(format!(
            "`{shown}` of {} failed ({}): {}",
            app.name,
            output.status,
            if stderr.is_empty() { stdout } else { stderr }
        )))
    }
}

/// The JSON line a command printed, skipping anything else it wrote.
///
/// # Errors
///
/// Fails when no line holds the JSON expected.
pub fn json_line<T: serde::de::DeserializeOwned>(printed: &str) -> laravel::Result<T> {
    printed
        .lines()
        .rev()
        .filter(|line| line.trim_start().starts_with('{'))
        .find_map(|line| serde_json::from_str(line).ok())
        .ok_or_else(|| {
            laravel::Error::msg("The command printed no JSON Polaris could read. Is the connector installed?")
        })
}
