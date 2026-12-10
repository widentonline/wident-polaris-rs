//! The servers the app knows: their names and addresses in a file, their tokens in the system
//! keychain, never in the file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;

const KEYCHAIN_SERVICE: &str = "online.wident.horizon";

/// A server as the window sees it: no token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    /// The API's address, such as `https://example.com/horizon/api`.
    pub url: String,
}

/// The saved list, in the app's configuration folder.
pub struct Servers {
    file: PathBuf,
}

impl Servers {
    pub fn new(folder: &Path) -> Self {
        Self {
            file: folder.join("servers.json"),
        }
    }

    pub fn all(&self) -> Result<Vec<Server>, AppError> {
        match std::fs::read_to_string(&self.file) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| AppError::Storage(error.to_string())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(AppError::Storage(error.to_string())),
        }
    }

    pub fn find(&self, id: &str) -> Result<Server, AppError> {
        self.all()?
            .into_iter()
            .find(|server| server.id == id)
            .ok_or(AppError::UnknownServer)
    }

    fn write(&self, servers: &[Server]) -> Result<(), AppError> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| AppError::Storage(error.to_string()))?;
        }
        let text = serde_json::to_string_pretty(servers).map_err(|error| AppError::Storage(error.to_string()))?;

        std::fs::write(&self.file, text).map_err(|error| AppError::Storage(error.to_string()))
    }

    /// Adds the server, or replaces the one with its ID, and returns it.
    pub fn save(&self, server: Server) -> Result<Server, AppError> {
        let mut servers = self.all()?;

        match servers.iter_mut().find(|saved| saved.id == server.id) {
            Some(saved) => *saved = server.clone(),
            None => servers.push(server.clone()),
        }
        self.write(&servers)?;

        Ok(server)
    }

    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        let mut servers = self.all()?;
        servers.retain(|server| server.id != id);

        self.write(&servers)
    }
}

/// The server's token in the system keychain.
pub struct Token;

impl Token {
    fn entry(id: &str) -> Result<keyring::Entry, AppError> {
        keyring::Entry::new(KEYCHAIN_SERVICE, id).map_err(|error| AppError::Keychain(error.to_string()))
    }

    pub fn get(id: &str) -> Result<String, AppError> {
        Self::entry(id)?
            .get_password()
            .map_err(|error| AppError::Keychain(error.to_string()))
    }

    pub fn set(id: &str, token: &str) -> Result<(), AppError> {
        Self::entry(id)?
            .set_password(token)
            .map_err(|error| AppError::Keychain(error.to_string()))
    }

    pub fn forget(id: &str) -> Result<(), AppError> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(AppError::Keychain(error.to_string())),
        }
    }
}

/// The address as the app keeps it: http or https, with no trailing slash, query or fragment.
pub fn normalize_url(address: &str) -> Result<String, AppError> {
    let parsed = url::Url::parse(address.trim()).map_err(|_| AppError::BadAddress)?;

    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(AppError::BadAddress);
    }

    let mut url = format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or_default());
    if let Some(port) = parsed.port() {
        url.push_str(&format!(":{port}"));
    }
    url.push_str(parsed.path().trim_end_matches('/'));

    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_address_without_its_trailing_slash_query_or_fragment() {
        assert_eq!(
            normalize_url(" https://example.com/horizon/api/?x=1#y ").unwrap(),
            "https://example.com/horizon/api"
        );
        assert_eq!(
            normalize_url("http://localhost:8000/horizon/api").unwrap(),
            "http://localhost:8000/horizon/api"
        );
        assert!(normalize_url("ftp://example.com").is_err());
        assert!(normalize_url("example.com").is_err());
    }

    #[test]
    fn saves_replaces_and_deletes_servers_in_its_file() {
        let folder = std::env::temp_dir().join(format!("horizon-servers-{}", uuid::Uuid::new_v4()));
        let servers = Servers::new(&folder);
        let server = |id: &str, name: &str| Server {
            id: id.to_owned(),
            name: name.to_owned(),
            url: "https://example.com/horizon/api".to_owned(),
        };

        assert!(servers.all().unwrap().is_empty());
        servers.save(server("a", "Production")).unwrap();
        servers.save(server("b", "Staging")).unwrap();
        servers.save(server("a", "Live")).unwrap();
        assert_eq!(servers.all().unwrap(), [server("a", "Live"), server("b", "Staging")]);

        servers.delete("a").unwrap();
        assert_eq!(servers.all().unwrap(), [server("b", "Staging")]);
        assert!(matches!(servers.find("a"), Err(AppError::UnknownServer)));

        std::fs::remove_dir_all(folder).unwrap();
    }
}
