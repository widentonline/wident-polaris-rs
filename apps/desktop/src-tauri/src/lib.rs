//! The desktop app's side of the window: the saved servers and the calls to their APIs.

mod client;
mod error;
mod servers;

use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::client::Method;
use crate::error::AppError;
use crate::servers::{Server, Servers, Token, normalize_url};

fn store(app: &AppHandle) -> Result<Servers, AppError> {
    let folder = app
        .path()
        .app_config_dir()
        .map_err(|error| AppError::Storage(error.to_string()))?;

    Ok(Servers::new(&folder))
}

#[tauri::command]
fn list_servers(app: AppHandle) -> Result<Vec<Server>, AppError> {
    store(&app)?.all()
}

/// A server as the window sends it: a token only when it is new or changed.
#[derive(Debug, Deserialize)]
struct ServerInput {
    id: Option<String>,
    name: String,
    url: String,
    token: Option<String>,
}

/// Saves the server, keeping a new token in the keychain.
#[tauri::command]
fn save_server(app: AppHandle, server: ServerInput) -> Result<Server, AppError> {
    let saved = Server {
        id: server.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        name: server.name.trim().to_owned(),
        url: normalize_url(&server.url)?,
    };

    if let Some(token) = server.token.as_deref().map(str::trim).filter(|token| !token.is_empty()) {
        Token::set(&saved.id, token)?;
    }

    store(&app)?.save(saved)
}

#[tauri::command]
fn delete_server(app: AppHandle, id: String) -> Result<(), AppError> {
    store(&app)?.delete(&id)?;

    Token::forget(&id)
}

/// Asks a Polaris for its applications with a token, before the server is saved.
#[tauri::command]
async fn check_server(url: String, token: String) -> Result<Value, AppError> {
    let url = normalize_url(&url)?;

    client::send(&url, token.trim(), Method::Get, &["api".to_owned(), "fleet".to_owned()], &[]).await
}

/// Calls a saved server's API.
#[tauri::command]
async fn request(
    app: AppHandle,
    server: String,
    method: Method,
    path: Vec<String>,
    query: Option<Vec<(String, String)>>,
) -> Result<Value, AppError> {
    let saved = store(&app)?.find(&server)?;
    let token = Token::get(&saved.id)?;

    client::send(&saved.url, &token, method, &path, &query.unwrap_or_default()).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_servers,
            save_server,
            delete_server,
            check_server,
            request
        ])
        .run(tauri::generate_context!())
        .expect("the window could not start");
}
