//! Changes to the queues: retrying and forgetting failed jobs, pausing and resuming a queue.
//!
//! The framework keeps the code that does these inside its own commands, so the package runs the
//! application's binary with them, as `queue:retry 42` would be typed in a shell. A test replaces
//! the [`QueueControl`] service with one that records what it was asked.

use async_trait::async_trait;
use laravel::Error;

/// Runs one of the framework's queue commands.
#[async_trait]
pub trait QueueControl: Send + Sync + 'static {
    /// Runs the command with `arguments` and returns what it printed, or the error it ended with.
    async fn run(&self, arguments: Vec<String>) -> laravel::Result<String>;
}

/// The application's own binary, which is the one that serves the API.
pub struct ProcessQueueControl;

#[async_trait]
impl QueueControl for ProcessQueueControl {
    async fn run(&self, arguments: Vec<String>) -> laravel::Result<String> {
        let binary = std::env::current_exe()?;
        let output = tokio::process::Command::new(binary).args(&arguments).output().await?;
        let printed = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let printed = printed.trim().to_owned();

        if output.status.success() {
            Ok(printed)
        } else {
            Err(Error::msg(format!("`{}` failed: {printed}", arguments.join(" "))))
        }
    }
}
