use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::{Host, ServiceProvider};
use laravel::time::ToSpan;

use crate::config::PolarisConfig;
use crate::console::{AppsCommand, TokenCreateCommand, UserCreateCommand};
use crate::fleet::Fleet;
use crate::probes::Probes;
use crate::runner::{AppRunner, ProcessRunner};
use crate::stopping;
use crate::supervisor::Supervisor;
use crate::upkeep;

/// Registers Polaris's services, commands and the work it does while it serves.
///
/// A test replaces [`Fleet`] and [`AppRunner`] in `with_services`.
pub struct PolarisServiceProvider;

fn serving(host: &Host) -> bool {
    matches!(host, Host::Server)
}

impl ServiceProvider for PolarisServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| {
            let path = laravel::config().section::<PolarisConfig>().apps_path();
            if !path.exists() {
                tracing::warn!(target: "wident_polaris", path = %path.display(), "No applications file: Polaris manages nothing");
                return Ok(Fleet::default());
            }

            Fleet::load(&path, |name| std::env::var(name).ok())
        });
        app.singleton(async |_| Ok(Probes::default()));
        app.singleton(async |container| {
            let fleet: Arc<Fleet> = container.resolve().await?;
            Ok(Supervisor::new(fleet))
        });
        app.singleton_as(async |_| Ok(Arc::new(ProcessRunner) as Arc<dyn AppRunner>));

        let probe_every = app.config().section::<PolarisConfig>().probe_seconds.max(1);
        let supervise = app.config().section::<PolarisConfig>().supervise;
        let ticks = app.ticks();
        ticks
            .every(i64::try_from(probe_every).unwrap_or(5).seconds(), upkeep::probe_all)
            .name("polaris-probe")
            .when(serving);
        ticks
            .every(1.minutes(), upkeep::sync_all)
            .name("polaris-sync")
            .when(serving);
        ticks
            .every(1.minutes(), upkeep::snapshot_all)
            .name("polaris-snapshot")
            .when(serving);
        ticks.every(1.hours(), prune).name("polaris-prune").when(serving);
        if supervise {
            ticks
                .every(1.seconds(), upkeep::supervise)
                .name("polaris-supervise")
                .when(serving);
            ticks
                .every(1.seconds(), upkeep::stop_workers)
                .name("polaris-stop-workers")
                .when(|host| serving(host) && stopping::requested())
                .run_on_shutdown();
        }

        app.commands()
            .add::<UserCreateCommand>()
            .add::<TokenCreateCommand>()
            .add::<AppsCommand>();
    }
}

async fn prune() -> laravel::Result<()> {
    let deleted = upkeep::prune().await?;
    tracing::debug!(target: "wident_polaris", deleted, "Pruned old job runs and snapshots");

    Ok(())
}
