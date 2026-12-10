//! The JSON API the desktop app reads, under `HORIZON_PATH`, behind the bearer token.

mod authorization;
mod batches;
mod failed;
mod jobs;
mod overview;
mod queues;

use laravel::http::middleware::Throttle;
use laravel::routing::Router;

pub use authorization::authorize;

/// The API's routes, under `prefix`.
pub fn routes(route: &mut Router, prefix: &str) {
    route
        .prefix(prefix)
        .middleware(authorize)
        .middleware(Throttle::per_minute(240).bucket("horizon-api"))
        .group(|route| {
            route.get("/overview", overview::show);

            route.get("/queues", queues::index);
            route.get("/queues/{connection}/{queue}/history", queues::history);
            route.post("/queues/{connection}/{queue}/pause", queues::pause);
            route.post("/queues/{connection}/{queue}/continue", queues::resume);

            route.get("/jobs", jobs::index);
            route.get("/jobs/metrics", jobs::metrics);
            route.get("/jobs/{job_id}", jobs::show);

            route.get("/failed", failed::index);
            route.post("/failed/retry", failed::retry_all);
            route.get("/failed/{id}", failed::show);
            route.post("/failed/{id}/retry", failed::retry);
            route.delete("/failed/{id}", failed::forget);

            route.get("/batches", batches::index);
        });
}
