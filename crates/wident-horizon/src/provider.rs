use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::HorizonConfig;
use crate::control::{ProcessQueueControl, QueueControl};
use crate::http;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the configuration, the two tables, the listeners that record every job run, the
/// `horizon:snapshot` and `horizon:prune` commands with their schedule, and the API routes.
///
/// An application replaces how queues are paused and failed jobs retried with its own
/// `singleton_as::<dyn QueueControl>` in `with_services`.
pub struct HorizonServiceProvider;

impl ServiceProvider for HorizonServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<HorizonConfig>().clone();

        if config.load_migrations {
            app.migrations().add(migrations());
        }

        app.singleton_as(async |_| Ok(Arc::new(ProcessQueueControl) as Arc<dyn QueueControl>));

        let prefix = format!("/{}", config.path.trim_matches('/'));
        app.routing().routes(move |route| http::routes(route, &prefix));

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
