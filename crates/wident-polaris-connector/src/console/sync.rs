use laravel::console::{Console, clap};
use wident_polaris_api::connector::SyncReport;

use crate::models::{FailedJob, JobBatch};
use crate::tables;

/// Print the failed jobs and the recent batches, as JSON, for Polaris.
#[derive(clap::Parser)]
#[command(name = "polaris:sync")]
pub struct SyncCommand;

#[laravel::console::command]
impl SyncCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let report = SyncReport {
            failed_jobs: tables::failed_jobs()
                .await?
                .into_iter()
                .map(FailedJob::into_synced)
                .collect(),
            batches: tables::batches()
                .await?
                .into_iter()
                .map(JobBatch::into_synced)
                .collect(),
        };

        console.line(serde_json::to_string(&report)?);

        Ok(())
    }
}
