use laravel::prelude::*;
use wident_horizon_api as api;

use crate::fleet::Fleet;
use crate::probes::Probes;
use crate::stats;
use crate::supervisor::Supervisor;

/// Every application at a glance.
pub async fn show(
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    supervisor: Inject<Supervisor>,
) -> laravel::Result<Json<api::Fleet>> {
    Ok(Json(stats::fleet(&fleet, &probes, &supervisor).await?))
}
