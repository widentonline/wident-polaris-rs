use laravel::model::model;
use laravel::time::Timestamp;
use wident_polaris_api::Runtime;
use wident_polaris_api::connector::Registration;

/// An application as its last deploy registered it: Polaris builds its workers from this row
/// again when it starts.
#[model(table = "polaris_apps")]
pub struct App {
    pub id: u64,
    pub name: String,
    pub runtime: String,
    pub dir: String,
    /// The program and its first arguments, as a JSON array.
    pub command: String,
    /// The text of the application's `polaris.toml`.
    pub config: String,
    /// The `APP_ENV` the last deploy ran under.
    pub environment: Option<String>,
    pub registered_at: Timestamp,
    pub deployed_at: Timestamp,
}

/// How the runtime is stored.
pub fn runtime_name(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Rust => "rust",
        Runtime::Php => "php",
    }
}

impl App {
    /// The registration the row holds, or `None` for a row Polaris cannot read.
    pub fn registration(&self) -> Option<Registration> {
        Some(Registration {
            app: self.name.clone(),
            runtime: match self.runtime.as_str() {
                "rust" => Runtime::Rust,
                "php" => Runtime::Php,
                _ => return None,
            },
            dir: self.dir.clone(),
            command: serde_json::from_str(&self.command).ok()?,
            config: self.config.clone(),
            environment: self.environment.clone(),
        })
    }
}
