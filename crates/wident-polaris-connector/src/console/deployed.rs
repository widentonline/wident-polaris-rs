use laravel::console::{Console, clap};
use laravel::http::client;
use laravel::time::ToSpan;
use wident_polaris_api::connector::{CONFIG_FILE, DEPLOYED_PATH, Registration};
use wident_polaris_api::{Done, Runtime};

use crate::config;

/// Register the application with Polaris, which restarts its workers on the new code.
///
/// Run it last in the deploy script, from the application's folder, once the new binary is in
/// place. The first run adds the application to Polaris; every run sends its `polaris.toml`
/// again. The old workers finish the jobs they hold before they stop.
#[derive(clap::Parser)]
#[command(name = "polaris:deployed")]
pub struct DeployedCommand;

#[laravel::console::command]
impl DeployedCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        let Some(target) = config::current().target() else {
            console.warn("Polaris is not configured: set POLARIS_URL and POLARIS_KEY.");
            return Ok(0);
        };

        let dir = std::env::current_dir()?;
        let config = match std::fs::read_to_string(dir.join(CONFIG_FILE)) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(laravel::Error::msg(format!("Could not read {CONFIG_FILE}: {error}"))),
        };
        let registration = Registration {
            app: target.app.clone(),
            runtime: Runtime::Rust,
            dir: dir.display().to_string(),
            command: vec![std::env::current_exe()?.display().to_string()],
            config,
            environment: Some(laravel::config().app.env.to_string()),
        };

        let response = client::post(format!("{}{DEPLOYED_PATH}", target.url))
            .token(&target.key)
            .timeout(30.seconds())
            .json(&registration)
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
            console.error(format!("Polaris refused the deploy of {}: {message}", target.app));
            Ok(1)
        }
    }
}
