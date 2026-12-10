use serde::{Serialize, Serializer};

/// Whatever stopped a command, in words the window can show as they are.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("No saved server has this ID.")]
    UnknownServer,
    #[error("The address must be an http or https URL, such as https://example.com/horizon/api.")]
    BadAddress,
    #[error("The API path is not one the app asks for.")]
    BadPath,
    #[error("The server refused the token. Check it against HORIZON_TOKEN on the server.")]
    Unauthorized,
    #[error("There is no Horizon API at this address, or HORIZON_TOKEN is not set on the server.")]
    NotFound,
    #[error("The server is busy answering this app: wait a minute.")]
    TooManyRequests,
    #[error("The server answered {status}: {message}")]
    Server { status: u16, message: String },
    #[error("Could not reach the server: {0}")]
    Network(String),
    #[error("The system keychain refused: {0}")]
    Keychain(String),
    #[error("Could not keep the server list: {0}")]
    Storage(String),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl AppError {
    /// The error for a response that was not a success.
    pub fn from_status(status: u16, body: &str) -> Self {
        match status {
            401 => Self::Unauthorized,
            404 => Self::NotFound,
            429 => Self::TooManyRequests,
            _ => Self::Server {
                status,
                message: serde_json::from_str::<serde_json::Value>(body)
                    .ok()
                    .and_then(|body| {
                        body.get("message")
                            .and_then(|message| message.as_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| body.chars().take(200).collect()),
            },
        }
    }
}
