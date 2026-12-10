use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;
use wident_polaris_api as api;
use wident_polaris_api::connector::SyncedFailedJob;

/// Polaris's copy of a job that failed for good in an application. The application keeps the
/// original, and changes it only through its own `queue:retry` and `queue:forget`.
#[model(table = "polaris_failed_jobs")]
pub struct FailedJob {
    pub id: u64,
    pub app: String,
    pub failed_id: u64,
    pub job_id: String,
    pub name: String,
    pub connection: String,
    pub queue: String,
    pub payload: String,
    pub error: String,
    pub failed_at: Timestamp,
}

/// The payload as JSON, or as the text it is when it is not JSON.
pub fn payload_value(payload: &str) -> Value {
    serde_json::from_str(payload).unwrap_or_else(|_| Value::String(payload.to_owned()))
}

/// The job's name as `queue:failed` gives it: the display name the payload carries, else its
/// registered name. Laravel Rust writes `display_name`, and Laravel on PHP `displayName`.
pub fn name_in(payload: &str) -> String {
    let payload = payload_value(payload);

    ["display_name", "displayName", "job"]
        .into_iter()
        .find_map(|key| payload.get(key).and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned())
}

impl FailedJob {
    /// The name a synced row gets.
    pub fn name_of(synced: &SyncedFailedJob) -> String {
        name_in(&synced.payload)
    }

    /// The first line of the error.
    pub fn message(&self) -> String {
        self.error.lines().next().unwrap_or_default().trim().to_owned()
    }

    pub fn to_api(&self) -> api::FailedJob {
        api::FailedJob {
            id: self.failed_id,
            app: self.app.clone(),
            job_id: self.job_id.clone(),
            name: self.name.clone(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            message: self.message(),
            failed_at: self.failed_at.as_second(),
        }
    }

    pub fn to_detail(&self) -> api::FailedJobDetail {
        api::FailedJobDetail {
            id: self.failed_id,
            app: self.app.clone(),
            job_id: self.job_id.clone(),
            name: self.name.clone(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            error: self.error.clone(),
            payload: payload_value(&self.payload),
            failed_at: self.failed_at.as_second(),
        }
    }
}
