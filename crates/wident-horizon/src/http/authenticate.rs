use laravel::http::{Next, Request, Response, middleware};
use laravel::model::update;
use laravel::time::{Dates, ToSpan};

use crate::models::ApiToken;

/// Lets a request through when it comes from someone signed in to the dashboard, or carries a
/// token made with `token:create`, as the desktop app sends it.
///
/// A signed-in browser's request that changes something must come from the dashboard's own pages:
/// the browser says so with `Sec-Fetch-Site: same-origin`. The session cookie is `SameSite`, and
/// this holds even for a browser that ignores that.
#[middleware]
pub async fn authenticate(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(token) = request.bearer_token() {
        let found = ApiToken::query()
            .filter(ApiToken::token_hash.eq(ApiToken::hash(token)))
            .first()
            .await?;
        let Some(mut found) = found else {
            return Err(laravel::abort(401));
        };

        let stale = found
            .last_used_at
            .is_none_or(|at| at < laravel::now().minus(1.minutes()).timestamp());
        if stale {
            update!(found {
                last_used_at: Some(laravel::now().timestamp())
            })
            .await?;
        }

        return Ok(next.run(request).await);
    }

    laravel::abort_unless(request.authenticated().await?, 401)?;

    let reads = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    let same_origin = request.header("sec-fetch-site") == Some("same-origin");
    laravel::abort_unless(reads || same_origin, 403)?;

    Ok(next.run(request).await)
}
