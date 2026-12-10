use laravel::model::model;
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

/// A token the desktop app signs in with. Only its SHA-256 is kept, so the table gives no token
/// away.
#[model(table = "horizon_api_tokens")]
pub struct ApiToken {
    pub id: u64,
    pub name: String,
    pub token_hash: String,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl ApiToken {
    /// The hex SHA-256 of a token, as the table keeps it.
    pub fn hash(token: &str) -> String {
        Sha256::digest(token.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
