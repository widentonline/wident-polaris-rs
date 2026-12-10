//! Runs an application's own binary, as a shell in its folder would.
//!
//! Horizon reads an application and changes its queues only through its commands:
//! `horizon:probe` and `horizon:sync` from the connector, and the framework's `queue:retry`,
//! `queue:forget`, `queue:pause` and `queue:continue`. A test replaces [`AppRunner`] with one that
//! answers for the application.

use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;

use crate::config::HorizonConfig;
use crate::fleet::AppConfig;

/// The variables of Horizon's own environment an application's processes still get.
const PASSED_THROUGH: [&str; 4] = ["PATH", "HOME", "LANG", "TZ"];

/// How long a command may run before Horizon gives up on it.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A command for the application's binary, in its folder, with its environment and none of
/// Horizon's, so Horizon's database and keys never reach it. Its connector learns where Horizon
/// is and how to sign from `HORIZON_URL`, `HORIZON_APP` and `HORIZON_APP_TOKEN`, which the
/// application's `env` in `horizon.toml` may still override.
pub fn command(app: &AppConfig, arguments: &[String]) -> Command {
    let mut command = Command::new(&app.binary);

    command.args(arguments).current_dir(&app.dir).env_clear();
    for name in PASSED_THROUGH {
        if let Ok(value) = std::env::var(name) {
            command.env(name, value);
        }
    }
    command
        .env(
            "HORIZON_URL",
            laravel::config().section::<HorizonConfig>().connect_url(),
        )
        .env("HORIZON_APP", &app.name)
        .env("HORIZON_APP_TOKEN", &app.token)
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
            .map_err(|error| laravel::Error::msg(format!("Could not run {}: {error}", app.binary.display())))?;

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
            laravel::Error::msg("The command printed no JSON Horizon could read. Is the connector installed?")
        })
}
