use std::sync::Arc;

use laravel::prelude::*;
use wident_horizon_api::{self as api, Done};

use crate::fleet::{AppConfig, Fleet};
use crate::probes::Probes;
use crate::stats;
use crate::supervisor::Supervisor;

/// The application the path names, or a 404.
pub fn find(fleet: &Fleet, name: &str) -> laravel::Result<Arc<AppConfig>> {
    fleet.get(name).cloned().ok_or_else(|| laravel::abort(404))
}

/// One application's last hour, its queues and its workers.
pub async fn overview(
    Params(app): Params<String>,
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    supervisor: Inject<Supervisor>,
) -> laravel::Result<Json<api::Overview>> {
    let app = find(&fleet, &app)?;

    Ok(Json(stats::overview(&app, &probes, &supervisor).await?))
}

/// The application's workers.
pub async fn workers(
    Params(app): Params<String>,
    fleet: Inject<Fleet>,
    supervisor: Inject<Supervisor>,
) -> laravel::Result<Json<Vec<api::Worker>>> {
    let app = find(&fleet, &app)?;

    Ok(Json(supervisor.workers(&app.name)))
}

/// Restarts the application's workers, as a deploy would.
pub async fn restart(
    Params(app): Params<String>,
    fleet: Inject<Fleet>,
    supervisor: Inject<Supervisor>,
) -> laravel::Result<Json<Done>> {
    let app = find(&fleet, &app)?;
    supervisor.restart(&app.name);

    Ok(Json(Done {
        message: format!("The workers of {} finish their jobs and start again.", app.name),
    }))
}
