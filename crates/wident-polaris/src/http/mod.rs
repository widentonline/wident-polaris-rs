//! The dashboard's pages and JSON API, and the endpoints the connectors send to.

mod apps;
mod authenticate;
mod batches;
mod connector;
mod failed;
mod fleet;
mod jobs;
mod queues;
mod session;
mod spa;

use laravel::http::middleware::Throttle;
use laravel::routing::Router;
use wident_polaris_api::connector::{DEPLOYED_PATH, EVENTS_PATH, LEAVE_PATH};

/// The routes of the `web` group: the dashboard, signing in, and the API it reads.
pub fn web(route: &mut Router) {
    route
        .prefix("/auth")
        .middleware(Throttle::per_minute(10).bucket("polaris-sign-in"))
        .group(|route| {
            route.post("/login", session::login);
        });
    route.post("/auth/logout", session::logout);
    route.get("/auth/me", session::me);

    route
        .prefix("/api")
        .middleware(authenticate::authenticate)
        .middleware(Throttle::per_minute(600).bucket("polaris-api"))
        .group(|route| {
            route.get("/fleet", fleet::show);

            route.get("/jobs", jobs::index);
            route.get("/jobs/metrics", jobs::metrics);
            route.get("/failed", failed::index);
            route.get("/batches", batches::index);

            route.get("/apps/{app}/overview", apps::overview);
            route.get("/apps/{app}/workers", apps::workers);
            route.post("/apps/{app}/restart", apps::restart);
            route.delete("/apps/{app}", apps::destroy);

            route.get("/apps/{app}/queues", queues::index);
            route.get("/apps/{app}/queues/{connection}/{queue}/history", queues::history);
            route.post("/apps/{app}/queues/{connection}/{queue}/pause", queues::pause);
            route.post("/apps/{app}/queues/{connection}/{queue}/continue", queues::resume);
            route.post("/apps/{app}/queues/{connection}/{queue}/clear", queues::clear);
            route.post("/apps/{app}/batches/{batch}/retry", batches::retry);

            route.get("/apps/{app}/jobs/{job_id}", jobs::show);

            route.post("/apps/{app}/failed/retry", failed::retry_all);
            route.get("/apps/{app}/failed/{id}", failed::show);
            route.post("/apps/{app}/failed/{id}/retry", failed::retry);
            route.delete("/apps/{app}/failed/{id}", failed::forget);
        });

    route.get("/", spa::show);
    route.fallback(spa::show);
}

/// The routes the connectors send to, outside the `web` group: no session, no CSRF token, signed
/// with Polaris's key.
pub fn connectors(route: &mut Router) {
    route
        .middleware(Throttle::per_minute(1200).bucket("polaris-connectors"))
        .group(|route| {
            route.post(EVENTS_PATH, connector::events);
            route.post(DEPLOYED_PATH, connector::deployed);
            route.post(LEAVE_PATH, connector::leave);
        });
}
