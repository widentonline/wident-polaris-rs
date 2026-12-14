use std::sync::Arc;

use laravel::config::mail::MailerConfig;
use laravel::config::{Config, Env};
use laravel::container::{Inject, Registrar};
use laravel::foundation::{Host, ServiceProvider};
use laravel::time::ToSpan;

use crate::config::PolarisConfig;
use crate::console::{AppsCommand, TokenCreateCommand, UpdateCommand, UserCreateCommand};
use crate::fleet::Fleet;
use crate::mail::{Smtp, SmtpTransport};
use crate::notifications::{self, Notifier};
use crate::probes::Probes;
use crate::registry;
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
        // Laravel Rust has no SMTP transport; Polaris's notifications need one.
        config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| Ok(registry::load().await));
        app.singleton(async |_| Ok(Probes::default()));
        app.singleton(async |container| {
            let fleet: Arc<Fleet> = container.resolve().await?;
            Ok(Supervisor::new(fleet))
        });
        app.singleton_as(async |_| Ok(Arc::new(ProcessRunner) as Arc<dyn AppRunner>));
        app.singleton(async |_| Ok(Notifier::default()));
        app.mail().extend("smtp", async |app, _mailer| {
            SmtpTransport::new(app.config().section::<Smtp>())
        });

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
        ticks
            .every(1.minutes(), notifications::check)
            .name("polaris-notify")
            .when(serving);
        // Often enough that a `keep` of an hour means about an hour.
        ticks.every(10.minutes(), prune).name("polaris-prune").when(serving);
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
            .add::<AppsCommand>()
            .add::<UpdateCommand>();
    }
}

async fn prune(fleet: Inject<Fleet>) -> laravel::Result<()> {
    let deleted = upkeep::prune(&fleet).await?;
    tracing::debug!(target: "wident_polaris", deleted, "Pruned old job runs and snapshots");

    Ok(())
}
