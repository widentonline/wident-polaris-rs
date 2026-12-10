use laravel::model::model;
use laravel::time::Timestamp;
use wident_polaris_api as api;

/// A queue's sizes at one moment, from the probe Polaris runs each minute.
#[model(table = "polaris_queue_snapshots")]
pub struct QueueSnapshot {
    pub id: u64,
    pub app: String,
    pub connection: String,
    pub queue: String,
    pub pending: u64,
    pub delayed: u64,
    pub reserved: u64,
    pub wait_seconds: Option<u64>,
    pub taken_at: Timestamp,
}

impl QueueSnapshot {
    pub fn to_api(&self) -> api::QueuePoint {
        api::QueuePoint {
            taken_at: self.taken_at.as_second(),
            pending: self.pending,
            delayed: self.delayed,
            reserved: self.reserved,
            wait_seconds: self.wait_seconds,
        }
    }
}
