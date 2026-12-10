use laravel::console::{Console, clap};
use laravel::model::create;

use crate::models::ApiToken;

/// Make a token for the desktop app, printed once.
#[derive(clap::Parser)]
#[command(name = "token:create")]
pub struct TokenCreateCommand {
    /// What the token is for, such as `laptop`.
    name: String,
}

#[laravel::console::command]
impl TokenCreateCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let token = format!("pls_{}", laravel::str::random(40));

        create!(ApiToken {
            name: self.name.trim(),
            token_hash: ApiToken::hash(&token),
        })
        .await?;

        console.line(format!("Token: {token}"));
        console.warn("It is shown only this once. Polaris keeps only its hash.");

        Ok(())
    }
}
