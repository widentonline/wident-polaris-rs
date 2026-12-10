use laravel::config::Section;

/// Where Polaris is, and how the application signs what it sends.
#[derive(Debug, Clone, Section)]
pub struct ConnectorConfig {
    /// Whether the connector reports anything. Off, the commands still answer Polaris.
    #[env("POLARIS_ENABLED", default = true)]
    pub enabled: bool,

    /// Polaris's address, as the application's server reaches it, such as
    /// `http://10.0.0.5:8090`.
    #[env("POLARIS_URL")]
    pub url: Option<String>,

    /// The application's name in Polaris's `polaris.toml`.
    #[env("POLARIS_APP")]
    pub app: Option<String>,

    /// The token Polaris's `polaris.toml` gives the application.
    #[env("POLARIS_APP_TOKEN")]
    pub token: Option<String>,

    /// The most events kept in memory while Polaris does not answer. Past it, the oldest go.
    #[env("POLARIS_BUFFER_LIMIT", default = 5000)]
    pub buffer_limit: usize,
}

/// Where to send, once everything needed is set.
#[derive(Debug, Clone)]
pub struct Target {
    pub url: String,
    pub app: String,
    pub token: String,
}

impl ConnectorConfig {
    /// The target, or `None` when the connector is off or a setting is missing or blank.
    pub fn target(&self) -> Option<Target> {
        let set = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };

        if !self.enabled {
            return None;
        }

        Some(Target {
            url: set(&self.url)?.trim_end_matches('/').to_owned(),
            app: set(&self.app)?,
            token: set(&self.token)?,
        })
    }
}

/// The connector's settings, as the application configured them.
pub fn current() -> ConnectorConfig {
    laravel::config().section::<ConnectorConfig>().clone()
}
