//! The dashboard's pages: the React app, built into `apps/desktop/dist` and embedded in the
//! binary, so a server needs nothing but Horizon's binary to show it.

use laravel::embed::Embedded;
use laravel::http::header;
use laravel::prelude::*;

static DASHBOARD: Embedded = laravel::embed!("../../apps/desktop/dist");

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json" | "webmanifest") => "application/json",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// A file of the dashboard, or its `index.html` for any page the React router owns.
pub async fn show(request: Request) -> laravel::Result<Response> {
    let path = request.path().trim_start_matches('/');

    if let Some(contents) = (!path.is_empty()).then(|| DASHBOARD.get(path)).flatten() {
        // Vite names the built assets by their hash, so they never change under one name.
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };

        return Ok((
            [
                (header::CONTENT_TYPE, content_type(path)),
                (header::CACHE_CONTROL, cache),
            ],
            contents,
        )
            .into_response());
    }

    let index = DASHBOARD.get("index.html").ok_or_else(|| laravel::abort(404))?;

    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        index,
    )
        .into_response())
}
