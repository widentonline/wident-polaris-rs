use laravel::http::{Next, Request, Response, middleware};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::config::HorizonConfig;

/// Lets a request through when it carries the configured token as a bearer token.
///
/// Without a token configured, or with the package switched off, the API is not there at all: a
/// 404, so a scan of the application learns nothing. A wrong token is a 401. The comparison runs
/// over digests in constant time, so the answer's timing says nothing about the token.
#[middleware]
pub async fn authorize(request: Request, next: Next) -> laravel::Result<Response> {
    let app = laravel::config();
    let config = app.section::<HorizonConfig>();
    let Some(expected) = config.token().filter(|_| config.enabled) else {
        return Err(laravel::abort(404));
    };

    let given = request.bearer_token().unwrap_or_default();
    let matches: bool = Sha256::digest(given.as_bytes())
        .ct_eq(&Sha256::digest(expected.as_bytes()))
        .into();
    laravel::abort_unless(matches, 401)?;

    Ok(next.run(request).await)
}
