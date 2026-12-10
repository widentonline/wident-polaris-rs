use laravel::console::{Console, clap};
use wident_polaris_api::connector::Probe;

use crate::{queues, tables};

/// Print the queues' sizes and whether each is paused, as JSON, for Polaris.
#[derive(clap::Parser)]
#[command(name = "polaris:probe")]
pub struct ProbeCommand {
    /// Queues to look at besides the default one, as `connection:queue`.
    queues: Vec<String>,
}

#[laravel::console::command]
impl ProbeCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let probe = Probe {
            default_connection: laravel::config().queue.default.clone(),
            queues: queues::probe(&self.queues).await,
            failed_jobs: tables::failed_count().await.unwrap_or_else(|error| {
                tracing::debug!(target: "wident_polaris", %error, "Could not count the failed jobs");
                0
            }),
        };

        console.line(serde_json::to_string(&probe)?);

        Ok(())
    }
}
