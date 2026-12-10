use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::time::ToSpan;

use crate::buffer;
use crate::console::{DeployedCommand, LeaveCommand, ProbeCommand, SyncCommand};

/// Registers the settings, the listeners that collect each job attempt, the tick that sends them
/// to Polaris, and the `polaris:probe`, `polaris:sync`, `polaris:deployed` and `polaris:leave`
/// commands.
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
            .name("polaris-send-events")
            .run_on_shutdown();

        app.commands()
            .add::<ProbeCommand>()
            .add::<SyncCommand>()
            .add::<DeployedCommand>()
            .add::<LeaveCommand>();

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
