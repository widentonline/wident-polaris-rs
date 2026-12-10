use laravel::console::{Console, clap};
use laravel::http::client;
use laravel::time::ToSpan;
use wident_polaris_api::connector::{APP_HEADER, DEPLOYED_PATH};

use crate::config;

/// Tell Polaris the application was deployed, so it restarts the workers on the new code.
///
/// Run it last in the deploy script, once the new binary is in place. The workers finish the jobs
/// they hold before they stop.
#[derive(clap::Parser)]
#[command(name = "polaris:deployed")]
pub struct DeployedCommand;

#[laravel::console::command]
impl DeployedCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let Some(target) = config::current().target() else {
            console.warn("Polaris is not configured: set POLARIS_URL, POLARIS_APP and POLARIS_APP_TOKEN.");
            return Ok(());
        };

        let response = client::post(format!("{}{DEPLOYED_PATH}", target.url))
            .token(&target.token)
            .header(APP_HEADER, &target.app)
            .timeout(30.seconds())
            .send()
            .await
            .map_err(|error| laravel::Error::msg(format!("Could not reach Polaris at {}: {error}", target.url)))?;

        if !response.successful() {
            return Err(laravel::Error::msg(format!(
                "Polaris refused the deploy: {}",
                response.status()
            )));
        }

        console.success(format!("Polaris restarts the workers of {}.", target.app));

        Ok(())
    }
}
