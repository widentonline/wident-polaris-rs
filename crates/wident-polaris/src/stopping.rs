//! Whether Polaris was asked to stop.
//!
//! The framework checks a tick's condition before its shutdown run too, and offers no public
//! way to ask whether the process is stopping, so Polaris listens for the signals itself. The
//! tick that stops the workers runs only once one has come.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);
static LISTENING: Once = Once::new();

/// Starts listening for Ctrl+C and `SIGTERM`, once. Call it inside the runtime.
pub fn listen() {
    LISTENING.call_once(|| {
        tokio::spawn(async {
            wait().await;
            REQUESTED.store(true, Ordering::Release);
        });
    });
}

/// Whether Ctrl+C or `SIGTERM` has come since [`listen`].
pub fn requested() -> bool {
    REQUESTED.load(Ordering::Acquire)
}

#[cfg(unix)]
async fn wait() {
    use tokio::signal::unix::{SignalKind, signal};

    match signal(SignalKind::terminate()) {
        Ok(mut terminate) => {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        }
        Err(error) => {
            tracing::warn!(target: "wident_polaris", %error, "Cannot listen for SIGTERM: only Ctrl+C stops the workers");
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

#[cfg(not(unix))]
async fn wait() {
    let _ = tokio::signal::ctrl_c().await;
}
