use laravel::console::{Console, clap};
use laravel::container::Inject;

use crate::fleet::Fleet;

/// List the applications registered with Polaris, and what is wrong with each.
#[derive(clap::Parser)]
#[command(name = "polaris:apps")]
pub struct AppsCommand;

#[laravel::console::command]
impl AppsCommand {
    async fn handle(self, console: &mut Console, fleet: Inject<Fleet>) -> laravel::Result<u8> {
        if fleet.is_empty() {
            console.warn("No application has registered yet: deploy one with `polaris:deployed`.");
            return Ok(0);
        }

        let mut problems = 0;
        for app in fleet.apps() {
            let processes: u16 = app.pools.iter().map(|pool| pool.min_processes).sum();
            console.line(format!(
                "{}  {:?}  {}  {} pool(s), {processes} process(es)",
                app.name,
                app.runtime,
                app.dir.display(),
                app.pools.len()
            ));

            if !app.dir.is_dir() {
                problems += 1;
                console.error(format!("  {} is not a folder", app.dir.display()));
            }
            if !app.program().is_file() {
                problems += 1;
                console.error(format!("  {} is not a file", app.program().display()));
            }
        }

        Ok(u8::from(problems > 0))
    }
}
