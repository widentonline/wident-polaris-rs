use laravel::model::model;
use laravel::time::Timestamp;
use wident_horizon_api as api;

/// Horizon's copy of an application's job batch.
#[model(table = "horizon_batches")]
pub struct Batch {
    pub id: u64,
    pub app: String,
    pub batch_id: String,
    pub name: Option<String>,
    pub total_jobs: u64,
    pub pending_jobs: u64,
    pub failed_jobs: u64,
    pub created_at: Timestamp,
    pub cancelled_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
}

impl Batch {
    pub fn to_api(&self) -> api::Batch {
        api::Batch {
            app: self.app.clone(),
            id: self.batch_id.clone(),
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
