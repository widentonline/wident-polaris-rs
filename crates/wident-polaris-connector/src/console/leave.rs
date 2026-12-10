use laravel::console::{Console, clap};
use laravel::http::client;
use laravel::time::ToSpan;
use wident_polaris_api::Done;
use wident_polaris_api::connector::{APP_HEADER, LEAVE_PATH};

use crate::config;

/// Take the application off Polaris: its workers finish their jobs and stop. The next
/// `polaris:deployed` brings it back.
#[derive(clap::Parser)]
#[command(name = "polaris:leave")]
pub struct LeaveCommand;

#[laravel::console::command]
impl LeaveCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        let Some(target) = config::current().target() else {
            console.warn("Polaris is not configured: set POLARIS_URL and POLARIS_KEY.");
            return Ok(0);
        };

        let response = client::post(format!("{}{LEAVE_PATH}", target.url))
            .token(&target.key)
            .header(APP_HEADER, &target.app)
            .timeout(30.seconds())
            .send()
            .await
            .map_err(|error| laravel::Error::msg(format!("Could not reach Polaris at {}: {error}", target.url)))?;
        let message = response
            .json::<Done>()
            .map(|done| done.message)
            .unwrap_or_else(|_| format!("Polaris answered {}", response.status()));

        if response.successful() {
            console.success(message);
            Ok(0)
        } else {
            console.error(message);
            Ok(1)
        }
    }
}
