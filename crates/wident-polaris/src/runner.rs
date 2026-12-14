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
use crate::identity::{self, RunAs};

/// The variables of Polaris's own environment an application's processes still get.
const PASSED_THROUGH: [&str; 4] = ["PATH", "HOME", "LANG", "TZ"];

/// How long a command may run before Polaris gives up on it.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A command of the application, in its folder, as the user that owns the folder, with its
/// environment and none of Polaris's, so Polaris's database and settings never reach it. Its
/// connector learns where Polaris is, its name there and how to sign from `POLARIS_URL`,
/// `POLARIS_APP` and `POLARIS_KEY`, which the application's `env` in `polaris.toml` may still
/// override.
///
/// # Errors
///
/// Fails when Polaris may not run the application's processes: see [`identity::resolve`].
pub fn command(app: &AppConfig, arguments: &[String]) -> std::io::Result<(Command, RunAs)> {
    let config = laravel::config();
    let config = config.section::<PolarisConfig>();
    let run_as = identity::resolve(&app.dir, config.min_uid).map_err(std::io::Error::other)?;

    let mut env: Vec<(String, String)> = PASSED_THROUGH
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
        .collect();
    env.push(("POLARIS_URL".to_owned(), config.connect_url()));
    env.push(("POLARIS_APP".to_owned(), app.name.clone()));
    env.push(("POLARIS_KEY".to_owned(), config.key().unwrap_or_default().to_owned()));
    for (name, value) in &app.env {
        env.retain(|(kept, _)| kept != name);
        env.push((name.clone(), value.clone()));
    }

    let arguments: Vec<String> = app.command.iter().skip(1).chain(arguments).cloned().collect();
    let command = run_as.command(app.program(), &arguments, &app.dir, &env);

    Ok((command, run_as))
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
        let (mut command, _) = command(app, &arguments)
            .map_err(|error| laravel::Error::msg(format!("Could not run {}: {error}", app.name)))?;
        let output = tokio::time::timeout(TIMEOUT, command.kill_on_drop(true).output())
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
