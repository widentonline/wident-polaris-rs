use laravel::model::model;
use laravel::time::Timestamp;
use wident_polaris_api::connector::SyncedFailedJob;

/// A job that failed for good, as the framework keeps it. [`crate::tables::failed_jobs`] reads it
/// from the connection and table the queue configuration names.
#[model(table = "failed_jobs")]
pub struct FailedJob {
    pub id: u64,
    pub job_id: String,
    pub connection: String,
    pub queue: String,
    pub payload: String,
    pub error: String,
    pub failed_at: Timestamp,
}

impl FailedJob {
    pub fn into_synced(self) -> SyncedFailedJob {
        SyncedFailedJob {
            id: self.id,
            job_id: self.job_id,
            connection: self.connection,
            queue: self.queue,
            payload: self.payload,
            error: self.error,
            failed_at: self.failed_at.as_second(),
        }
    }
}
