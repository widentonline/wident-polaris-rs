//! What the applications' connectors send.

use std::sync::Arc;

use laravel::prelude::*;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use wident_polaris_api::Done;
use wident_polaris_api::connector::{APP_HEADER, EventBatch};

use crate::fleet::{AppConfig, Fleet};
use crate::recorder;
use crate::supervisor::Supervisor;

/// The application the request names, when it signs with that application's token. The
/// comparison runs over digests in constant time, so the answer's timing gives no token away.
fn signed_by(request: &Request, fleet: &Fleet) -> laravel::Result<Arc<AppConfig>> {
    let name = request.header(APP_HEADER).unwrap_or_default();
    let given = request.bearer_token().unwrap_or_default();
    let app = fleet.get(name).cloned();

    let expected = app.as_ref().map_or("", |app| app.token.as_str());
    let matches: bool = Sha256::digest(given.as_bytes())
        .ct_eq(&Sha256::digest(expected.as_bytes()))
        .into();

    match app {
        Some(app) if matches && !given.is_empty() => Ok(app),
        _ => Err(laravel::abort(401)),
    }
}

/// Keeps the attempts a worker finished.
pub async fn events(fleet: Inject<Fleet>, request: Request) -> laravel::Result<Json<Done>> {
    let app = signed_by(&request, &fleet)?;
    let batch: EventBatch = serde_json::from_slice(request.content().map_or(&[][..], |bytes| bytes.as_ref()))
        .map_err(|_| laravel::abort(422))?;
    let stored = recorder::store(&app.name, batch.events).await?;

    Ok(Json(Done {
        message: format!("{stored} event(s) kept."),
    }))
}

/// Restarts the application's workers on the code just deployed.
pub async fn deployed(
    fleet: Inject<Fleet>,
    supervisor: Inject<Supervisor>,
    request: Request,
) -> laravel::Result<Json<Done>> {
    let app = signed_by(&request, &fleet)?;
    supervisor.restart(&app.name);
    tracing::info!(target: "wident_polaris", app = %app.name, "Deployed: restarting the workers");

    Ok(Json(Done {
        message: format!("The workers of {} restart on the new code.", app.name),
    }))
}
