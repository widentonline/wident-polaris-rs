use laravel::config::Section;

/// Where Polaris is, the application's name there, and the key it signs with.
#[derive(Debug, Clone, Section)]
pub struct ConnectorConfig {
    /// Whether the connector reports anything. Off, the commands still answer Polaris.
    #[env("POLARIS_ENABLED", default = true)]
    pub enabled: bool,

    /// Polaris's address, as the application's server reaches it, such as
    /// `http://10.0.0.5:8090`.
    #[env("POLARIS_URL")]
    pub url: Option<String>,

    /// The application's name in Polaris. `APP_NAME` in lowercase, with `-` for anything but
    /// letters and digits, when unset.
    #[env("POLARIS_APP")]
    pub app: Option<String>,

    /// Polaris's key, the same for every application on its server.
    #[env("POLARIS_KEY")]
    pub key: Option<String>,

    /// The most events kept in memory while Polaris does not answer. Past it, the oldest go.
    #[env("POLARIS_BUFFER_LIMIT", default = 5000)]
    pub buffer_limit: usize,
}

/// Where to send, once everything needed is set.
#[derive(Debug, Clone)]
pub struct Target {
    pub url: String,
    pub app: String,
    pub key: String,
}

/// `name` as Polaris names applications: lowercase letters and digits, `-` for anything else.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();

    for character in name.trim().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }

    slug.trim_end_matches('-').to_owned()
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
            app: set(&self.app).unwrap_or_else(|| slug(&laravel::config().app.name)),
            key: set(&self.key)?,
        })
    }
}

/// The connector's settings, as the application configured them.
pub fn current() -> ConnectorConfig {
    laravel::config().section::<ConnectorConfig>().clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_the_application_as_polaris_does() {
        assert_eq!(super::slug("Wident Online"), "wident-online");
        assert_eq!(super::slug("  Shop_2 (EU) "), "shop-2-eu");
    }
}
