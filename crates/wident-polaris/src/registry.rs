//! Applications join Polaris on deploy, and leave when asked.
//!
//! A deploy's [`Registration`] is checked, kept in `polaris_apps`, and put in the [`Fleet`], and
//! the supervisor restarts the application's workers on it. Nothing on the server is edited by
//! hand: the application's repository holds its `polaris.toml`, and its `.env` holds Polaris's
//! address and key.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use laravel::model::{create, update};
use wident_polaris_api::Runtime;
use wident_polaris_api::connector::Registration;

use crate::config::PolarisConfig;
use crate::fleet::{AppConfig, Fleet};
use crate::identity::{self, RunAs};
use crate::models::{App, Batch, FailedJob, runtime_name};
use crate::supervisor::Supervisor;

/// Whether `path` lies inside one of the folders, both resolved, so `..` and links lead nowhere
/// else.
fn inside(path: &Path, folders: &[PathBuf]) -> bool {
    let Ok(path) = path.canonicalize() else {
        return false;
    };

    folders
        .iter()
        .filter_map(|folder| folder.canonicalize().ok())
        .any(|folder| path.starts_with(folder))
}

/// Checks that Polaris may run what the registration names: a folder that exists in an allowed
/// place, and a program there, or `php` for a PHP application.
fn allowed(app: &AppConfig, folders: &[PathBuf]) -> Result<(), String> {
    let shown = folders
        .iter()
        .map(|folder| folder.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");

    if !app.dir.is_dir() {
        return Err(format!("{} is not a folder on Polaris's server.", app.dir.display()));
    }
    if !inside(&app.dir, folders) {
        return Err(format!(
            "{} is outside the folders Polaris runs applications from ({shown}): add it to POLARIS_ALLOWED_DIRS.",
            app.dir.display()
        ));
    }

    let program = app.program();
    if !program.is_file() {
        return Err(format!("{} is not a file on Polaris's server.", program.display()));
    }
    match app.runtime {
        Runtime::Rust if !inside(program, folders) => Err(format!(
            "{} is outside the folders Polaris runs applications from ({shown}).",
            program.display()
        )),
        Runtime::Php
            if !program
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("php")) =>
        {
            Err(format!("{} is not a PHP binary.", program.display()))
        }
        _ => Ok(()),
    }
}

/// For an application that runs as another user than Polaris's: checks that all Polaris would run
/// as that user is that user's own, so that a deploy signed with the shared key cannot have
/// another site's user run someone else's code. The program is the application's own binary, or
/// the server's PHP with the folder's `artisan`; and the `polaris.toml` sent, which names the
/// variables the workers get, is the one in the folder, read as its owner.
async fn its_own(app: &AppConfig, run_as: &RunAs, config: &str) -> Result<(), String> {
    if *run_as == RunAs::Polaris {
        return Ok(());
    }

    match app.runtime {
        Runtime::Php => {
            let artisan = app.dir.join("artisan");
            if app.command.len() != 2 || Path::new(&app.command[1]) != artisan {
                return Err(format!(
                    "A PHP application runs as `php {}`, and nothing else.",
                    artisan.display()
                ));
            }
            run_as.owns(app.program(), true)?;
            run_as.owns(&artisan, false)?;
        }
        Runtime::Rust => {
            if app.command.len() != 1 {
                return Err("A Rust application runs as its binary, with no arguments before Polaris's.".to_owned());
            }
            run_as.owns(app.program(), false)?;
        }
    }

    let path = app.dir.join("polaris.toml");
    let on_disk = run_as.read(&path).await?.unwrap_or_default();
    if on_disk != config {
        return Err(format!(
            "The polaris.toml sent is not {}: deploy from the application's own folder.",
            path.display()
        ));
    }
    Ok(())
}

/// Adds the application, or updates it, and restarts its workers on what was just deployed.
///
/// # Errors
///
/// Fails with words for the deploy's output when the registration cannot run, and when the
/// database cannot be written.
pub async fn register(
    registration: &Registration,
    fleet: &Fleet,
    supervisor: &Supervisor,
) -> laravel::Result<Arc<AppConfig>> {
    let app = AppConfig::from_registration(registration).map_err(laravel::Error::msg)?;
    let config = laravel::config();
    let config = config.section::<PolarisConfig>();
    allowed(&app, &config.allowed_dirs()).map_err(laravel::Error::msg)?;
    let run_as = identity::resolve(&app.dir, config.min_uid).map_err(laravel::Error::msg)?;
    run_as.check().await.map_err(laravel::Error::msg)?;
    its_own(&app, &run_as, &registration.config)
        .await
        .map_err(laravel::Error::msg)?;

    let now = laravel::now().timestamp();
    let command = serde_json::to_string(&registration.command)?;
    match App::query().filter(App::name.eq(&app.name)).first().await? {
        Some(mut row) => {
            if row.dir != registration.dir {
                tracing::info!(target: "wident_polaris", app = %app.name, from = %row.dir, to = %registration.dir, "An application moved");
            }
            update!(row {
                runtime: runtime_name(app.runtime),
                dir: registration.dir.clone(),
                command,
                config: registration.config.clone(),
                environment: registration.environment.clone(),
                deployed_at: now,
            })
            .await?;
        }
        None => {
            create!(App {
                name: &app.name,
                runtime: runtime_name(app.runtime),
                dir: &registration.dir,
                command,
                config: &registration.config,
                environment: registration.environment.clone(),
                registered_at: now,
                deployed_at: now,
            })
            .await?;
            tracing::info!(target: "wident_polaris", app = %app.name, dir = %app.dir.display(), "A new application joined");
        }
    }

    let app = fleet.insert(app);
    supervisor.restart(&app.name);

    Ok(app)
}

/// Takes the application off Polaris: its workers finish their jobs and stop, and Polaris forgets
/// its copies of the application's failed jobs and batches. Its job runs age out as usual.
///
/// Returns `false` for an application Polaris does not know.
///
/// # Errors
///
/// Fails when the database does.
pub async fn forget(name: &str, fleet: &Fleet) -> laravel::Result<bool> {
    let known = fleet.remove(name).is_some();
    let deleted = App::query().filter(App::name.eq(name)).delete().await?;
    FailedJob::query().filter(FailedJob::app.eq(name)).delete().await?;
    Batch::query().filter(Batch::app.eq(name)).delete().await?;

    if known || deleted > 0 {
        tracing::info!(target: "wident_polaris", app = %name, "An application left");
    }

    Ok(known || deleted > 0)
}

/// The applications registered before, as Polaris starts. A row Polaris cannot run any more is
/// logged and left out.
pub async fn load() -> Fleet {
    let rows = match App::query().order_by(App::name.asc()).get().await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::warn!(target: "wident_polaris", %error, "Could not read the applications: has `migrate` run?");
            return Fleet::default();
        }
    };

    let apps = rows.into_iter().filter_map(|row| {
        let registration = row.registration()?;
        AppConfig::from_registration(&registration)
            .inspect_err(|error| {
                tracing::error!(target: "wident_polaris", app = %row.name, %error, "Could not read a registered application");
            })
            .ok()
    });

    Fleet::from_apps(apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_only_what_lies_in_the_allowed_folders() {
        let root = std::env::temp_dir().join(format!("polaris-allowed-{}", std::process::id()));
        let app_dir = root.join("apps/shop");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::write(app_dir.join("app"), "").unwrap();
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("php8.4"), "").unwrap();

        let app = |runtime, dir: &Path, program: &Path| {
            AppConfig::from_registration(&Registration {
                app: "shop".to_owned(),
                runtime,
                dir: dir.display().to_string(),
                command: vec![program.display().to_string()],
                config: String::new(),
                environment: None,
            })
            .unwrap()
        };
        let folders = [root.join("apps")];

        assert_eq!(
            allowed(&app(Runtime::Rust, &app_dir, &app_dir.join("app")), &folders),
            Ok(())
        );
        assert_eq!(
            allowed(&app(Runtime::Php, &app_dir, &elsewhere.join("php8.4")), &folders),
            Ok(())
        );
        assert!(
            allowed(&app(Runtime::Rust, &elsewhere, &app_dir.join("app")), &folders)
                .unwrap_err()
                .contains("POLARIS_ALLOWED_DIRS")
        );
        assert!(
            allowed(&app(Runtime::Rust, &app_dir, &elsewhere.join("php8.4")), &folders)
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            allowed(&app(Runtime::Php, &app_dir, &app_dir.join("app")), &folders)
                .unwrap_err()
                .contains("PHP")
        );
        assert!(
            allowed(
                &app(
                    Runtime::Rust,
                    &app_dir.join("../../apps/shop/../../elsewhere"),
                    &app_dir.join("app")
                ),
                &folders
            )
            .is_err()
        );

        std::fs::remove_dir_all(root).unwrap();
    }
}
