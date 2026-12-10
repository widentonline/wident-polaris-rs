//! The applications Polaris manages, as `polaris.toml` describes them.
//!
//! ```toml
//! [apps.shop]
//! dir = "/srv/shop/current"           # where the application runs, with its .env
//! binary = "target/release/app"       # relative to dir, or absolute
//! token_env = "POLARIS_SHOP_TOKEN"    # or token = "...": what its connector signs with
//! queues = ["redis:reports"]          # more queues to watch than the workers work
//!
//! [[apps.shop.workers]]
//! connection = "redis"
//! queues = ["high", "default"]
//! concurrency = 8
//! processes = 1
//! max_processes = 4                   # scale out while jobs wait
//! ```

mod app;
mod pool;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

pub use app::{AppConfig, AppFile};
pub use pool::{Pool, PoolFile};

/// Every application Polaris manages, by name.
#[derive(Debug, Clone, Default)]
pub struct Fleet {
    apps: BTreeMap<String, Arc<AppConfig>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FleetFile {
    #[serde(default)]
    apps: BTreeMap<String, AppFile>,
}

impl Fleet {
    /// Reads `polaris.toml`. Relative directories count from the file's own folder, and
    /// `token_env` names a variable of Polaris's environment.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or says something Polaris cannot run.
    pub fn load(path: &Path, env: impl Fn(&str) -> Option<String>) -> laravel::Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| laravel::Error::msg(format!("Could not read {}: {error}", path.display())))?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));

        Self::parse(&text, base, env).map_err(|error| laravel::Error::msg(format!("{}: {error}", path.display())))
    }

    /// Reads the TOML of `polaris.toml`, with relative directories counted from `base`.
    ///
    /// # Errors
    ///
    /// Fails on TOML Polaris cannot run, naming the application and the setting.
    pub fn parse(text: &str, base: &Path, env: impl Fn(&str) -> Option<String>) -> laravel::Result<Self> {
        let file: FleetFile = toml::from_str(text).map_err(|error| laravel::Error::msg(error.to_string()))?;
        let mut apps = BTreeMap::new();

        for (name, app) in file.apps {
            let app = app
                .resolve(&name, base, &env)
                .map_err(|error| laravel::Error::msg(format!("apps.{name}: {error}")))?;
            apps.insert(name, Arc::new(app));
        }

        Ok(Self { apps })
    }

    /// Builds a fleet from applications already resolved, as tests do.
    pub fn from_apps(apps: impl IntoIterator<Item = AppConfig>) -> Self {
        Self {
            apps: apps.into_iter().map(|app| (app.name.clone(), Arc::new(app))).collect(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Arc<AppConfig>> {
        self.apps.get(name)
    }

    /// The applications, by name.
    pub fn apps(&self) -> impl Iterator<Item = &Arc<AppConfig>> {
        self.apps.values()
    }

    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

/// Whether `name` is fit for a URL and a log line: lowercase letters, digits, `-` and `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '-' | '_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(name: &str) -> Option<String> {
        (name == "SHOP_TOKEN").then(|| "shop-secret-0123456789".to_owned())
    }

    #[test]
    fn reads_applications_with_their_workers() {
        let fleet = Fleet::parse(
            r#"
            [apps.shop]
            dir = "shop"
            binary = "target/release/app"
            token_env = "SHOP_TOKEN"
            queues = ["redis:reports"]
            env = { RUST_LOG = "info" }

            [[apps.shop.workers]]
            connection = "redis"
            queues = ["high", "default"]
            concurrency = 8
            max_processes = 3

            [apps.blog]
            dir = "/srv/blog"
            binary = "/srv/blog/app"
            token = "blog-secret-0123456789"
            "#,
            Path::new("/etc/polaris"),
            env,
        )
        .unwrap();

        let shop = fleet.get("shop").unwrap();
        assert_eq!(shop.dir, Path::new("/etc/polaris/shop"));
        assert_eq!(shop.binary, Path::new("/etc/polaris/shop/target/release/app"));
        assert_eq!(shop.token, "shop-secret-0123456789");
        assert_eq!(shop.env.get("RUST_LOG").map(String::as_str), Some("info"));
        assert_eq!(shop.pools.len(), 1);
        assert_eq!(shop.pools[0].queues, ["high", "default"]);
        assert_eq!(
            (
                shop.pools[0].concurrency,
                shop.pools[0].min_processes,
                shop.pools[0].max_processes
            ),
            (8, 1, 3)
        );
        assert_eq!(shop.probed_queues(), ["redis:default", "redis:high", "redis:reports"]);

        let blog = fleet.get("blog").unwrap();
        assert_eq!(blog.pools.len(), 1, "an application without workers gets one");
        assert_eq!(blog.pools[0].queues, Vec::<String>::new());
        assert_eq!(blog.probed_queues(), Vec::<String>::new());
    }

    #[test]
    fn refuses_what_it_cannot_run() {
        let parse = |text: &str| Fleet::parse(text, Path::new("/"), env).unwrap_err().to_string();

        assert!(parse("[apps.Shop]\ndir='/a'\nbinary='b'\ntoken='0123456789abcdef'").contains("name"));
        assert!(parse("[apps.shop]\ndir='/a'\nbinary='b'").contains("token"));
        assert!(parse("[apps.shop]\ndir='/a'\nbinary='b'\ntoken='short'").contains("16"));
        assert!(parse("[apps.shop]\ndir='/a'\nbinary='b'\ntoken_env='MISSING'").contains("MISSING"));
        assert!(
            parse("[apps.shop]\ndir='/a'\nbinary='b'\ntoken='0123456789abcdef'\n[[apps.shop.workers]]\nprocesses=3\nmax_processes=2")
                .contains("max_processes")
        );
        assert!(parse("[apps.shop]\ndir='/a'\nbinary='b'\ntoken='0123456789abcdef'\ncolour='red'").contains("colour"));
    }
}
