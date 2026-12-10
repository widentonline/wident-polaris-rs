use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;
use wident_horizon_api as api;

/// A job that failed for good, in the table the framework keeps them in. The package reads the
/// table under its default name, `failed_jobs`, and changes it only through the framework's own
/// `queue:retry` and `queue:forget`.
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
    /// The payload as JSON, or as the text it is when it is not JSON.
    pub fn payload_value(&self) -> Value {
        serde_json::from_str(&self.payload).unwrap_or_else(|_| Value::String(self.payload.clone()))
    }

    /// The job's name as `queue:failed` gives it: the display name the payload carries, else its
    /// registered name.
    pub fn name(&self) -> String {
        let payload = self.payload_value();

        ["display_name", "job"]
            .into_iter()
            .find_map(|key| payload.get(key).and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| "unknown".to_owned())
    }

    /// The first line of the error.
    pub fn message(&self) -> String {
        self.error.lines().next().unwrap_or_default().trim().to_owned()
    }

    pub fn to_api(&self) -> api::FailedJob {
        api::FailedJob {
            id: self.id,
            job_id: self.job_id.clone(),
            name: self.name(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            message: self.message(),
            failed_at: self.failed_at.as_second(),
        }
    }

    pub fn to_detail(&self) -> api::FailedJobDetail {
        api::FailedJobDetail {
            id: self.id,
            job_id: self.job_id.clone(),
            name: self.name(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            error: self.error.clone(),
            payload: self.payload_value(),
            failed_at: self.failed_at.as_second(),
        }
    }
}
