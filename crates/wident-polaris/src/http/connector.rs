//! What the applications' connectors send: their job events, and a registration on each deploy.

use std::sync::Arc;

use laravel::prelude::*;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use wident_polaris_api::Done;
use wident_polaris_api::connector::{APP_HEADER, EventBatch, Registration};

use crate::config::PolarisConfig;
use crate::fleet::{AppConfig, Fleet};
use crate::supervisor::Supervisor;
use crate::{recorder, registry};

/// Whether the request signs with Polaris's key. The comparison runs over digests in constant
/// time, so the answer's timing gives no key away. Without a key set, nothing is signed.
fn signed(request: &Request) -> laravel::Result<()> {
    let config = laravel::config();
    let config = config.section::<PolarisConfig>();
    let Some(key) = config.key() else {
        tracing::warn!(target: "wident_polaris", "A connector called, but POLARIS_KEY is not set: refused");
        return Err(laravel::abort(401));
    };
    let given = request.bearer_token().unwrap_or_default();
    let matches: bool = Sha256::digest(given.as_bytes())
        .ct_eq(&Sha256::digest(key.as_bytes()))
        .into();

    if matches { Ok(()) } else { Err(laravel::abort(401)) }
}

/// The registered application the request names, once it signs with the key.
fn sender(request: &Request, fleet: &Fleet) -> laravel::Result<Arc<AppConfig>> {
    signed(request)?;

    fleet
        .get(request.header(APP_HEADER).unwrap_or_default())
        .ok_or_else(|| laravel::abort(404))
}

fn body<T: serde::de::DeserializeOwned>(request: &Request) -> laravel::Result<T> {
    serde_json::from_slice(request.content().map_or(&[][..], |bytes| bytes.as_ref())).map_err(|_| laravel::abort(422))
}

/// Keeps the attempts a worker finished.
pub async fn events(fleet: Inject<Fleet>, request: Request) -> laravel::Result<Json<Done>> {
    let app = sender(&request, &fleet)?;
    let batch: EventBatch = body(&request)?;
    let stored = recorder::store(&app.name, batch.events).await?;

    Ok(Json(Done {
        message: format!("{stored} event(s) kept."),
    }))
}

/// Adds the application on its first deploy, or takes its new settings, and restarts its workers
/// on the code just deployed. A registration Polaris cannot run is answered with why, for the
/// deploy's output.
pub async fn deployed(
    fleet: Inject<Fleet>,
    supervisor: Inject<Supervisor>,
    request: Request,
) -> laravel::Result<Response> {
    signed(&request)?;
    let registration: Registration = body(&request)?;

    match registry::register(&registration, &fleet, &supervisor).await {
        Ok(app) => {
            let processes: u16 = app.pools.iter().map(|pool| pool.min_processes).sum();
            tracing::info!(target: "wident_polaris", app = %app.name, "Deployed: restarting the workers");

            Ok(Json(Done {
                message: format!(
                    "Polaris restarts the workers of {} on the new code: {} pool(s), {processes} process(es) to start with.",
                    app.name,
                    app.pools.len()
                ),
            })
            .into_response())
        }
        Err(error) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(Done {
                message: error.to_string(),
            }),
        )
            .into_response()),
    }
}

/// Takes the application off Polaris: its workers finish their jobs and stop.
pub async fn leave(fleet: Inject<Fleet>, request: Request) -> laravel::Result<Json<Done>> {
    let app = sender(&request, &fleet)?;
    registry::forget(&app.name, &fleet).await?;

    Ok(Json(Done {
        message: format!("{} left Polaris: its workers stop once their jobs are done.", app.name),
    }))
}
