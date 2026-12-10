use laravel::model::model;
use laravel::time::Timestamp;
use wident_horizon_api::connector::SyncedBatch;

/// A batch of jobs, as the framework keeps it. [`crate::tables::batches`] reads it from the
/// connection and table the queue configuration names.
#[model(table = "job_batches")]
pub struct JobBatch {
    pub id: String,
    pub name: Option<String>,
    pub total_jobs: u64,
    pub pending_jobs: u64,
    pub failed_jobs: u64,
    pub created_at: Timestamp,
    pub cancelled_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

impl JobBatch {
    pub fn into_synced(self) -> SyncedBatch {
        SyncedBatch {
            id: self.id,
            name: self.name,
            total_jobs: self.total_jobs,
            pending_jobs: self.pending_jobs,
            failed_jobs: self.failed_jobs,
            created_at: self.created_at.as_second(),
            cancelled_at: self.cancelled_at.map(|at| at.as_second()),
            finished_at: self.finished_at.map(|at| at.as_second()),
        }
    }
}
