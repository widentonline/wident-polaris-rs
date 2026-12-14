use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use wident_polaris_api as api;

/// One attempt of a queued job, as an application's connector reported it.
#[model(table = "polaris_job_runs")]
pub struct JobRun {
    pub id: u64,
    pub app: String,
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    pub attempt: u32,
    pub outcome: String,
    pub duration_ms: u64,
    pub error: Option<String>,
    pub finished_at: Timestamp,
    pub tags: Json<Vec<String>>,
    pub silenced: bool,
}

impl JobRun {
    /// The longest error kept on a run. The application's failed jobs keep the whole of it.
    pub const MAX_ERROR: usize = 4000;

    /// The run as the API sends it.
    pub fn to_api(&self) -> api::JobRun {
        api::JobRun {
            id: self.id,
            app: self.app.clone(),
            job_id: self.job_id.clone(),
            name: self.name.clone(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            attempt: self.attempt,
            outcome: api::Outcome::parse(&self.outcome).unwrap_or(api::Outcome::Succeeded),
            duration_ms: self.duration_ms,
            error: self.error.clone(),
            finished_at: self.finished_at.as_second(),
            tags: self.tags.0.clone(),
            silenced: self.silenced,
        }
    }
}
