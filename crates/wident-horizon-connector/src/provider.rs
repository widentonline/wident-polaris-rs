use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::time::ToSpan;

use crate::buffer;
use crate::console::{DeployedCommand, ProbeCommand, SyncCommand};

/// Registers the settings, the listeners that collect each job attempt, the tick that sends them
/// to Horizon, and the `horizon:probe`, `horizon:sync` and `horizon:deployed` commands.
pub struct ConnectorServiceProvider;

async fn send_events() -> laravel::Result<()> {
    buffer::flush().await
}

impl ServiceProvider for ConnectorServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.ticks()
            .every(2.seconds(), send_events)
            .name("horizon-send-events")
            .run_on_shutdown();

        app.commands()
            .add::<ProbeCommand>()
            .add::<SyncCommand>()
            .add::<DeployedCommand>();

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
