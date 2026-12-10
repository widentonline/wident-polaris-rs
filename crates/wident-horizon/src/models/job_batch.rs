use laravel::model::model;
use laravel::time::Timestamp;
use wident_horizon_api as api;

/// A batch of jobs, in the table the framework keeps them in under its default name.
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
    pub fn to_api(&self) -> api::Batch {
        api::Batch {
            id: self.id.clone(),
            name: self.name.clone(),
            total_jobs: self.total_jobs,
            pending_jobs: self.pending_jobs,
            failed_jobs: self.failed_jobs,
            created_at: self.created_at.as_second(),
            cancelled_at: self.cancelled_at.map(|at| at.as_second()),
            finished_at: self.finished_at.map(|at| at.as_second()),
        }
    }
}
