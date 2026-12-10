use laravel::console::{Console, clap};
use laravel::hash::PasswordHash;
use laravel::model::{create, update};

use crate::models::User;

/// Let someone sign in to the dashboard, with a new password printed once. For someone who can
/// already sign in, this replaces their password.
#[derive(clap::Parser)]
#[command(name = "user:create")]
pub struct UserCreateCommand {
    /// The email they sign in with.
    email: String,
    /// The name the dashboard greets them by.
    #[arg(long)]
    name: Option<String>,
}

#[laravel::console::command]
impl UserCreateCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let email = self.email.trim().to_lowercase();
        if !email.contains('@') {
            return Err(laravel::Error::msg("That is not an email address."));
        }

        let password = laravel::str::password(24);
        let existing = User::query().filter(User::email.eq(&email)).first().await?;

        match existing {
            Some(mut user) => {
                update!(user {
                    password: PasswordHash::from(password.as_str())
                })
                .await?;
                console.info(format!("{email} has a new password."));
            }
            None => {
                let name = self
                    .name
                    .unwrap_or_else(|| email.split('@').next().unwrap_or_default().to_owned());
                create!(User {
                    name,
                    email: &email,
                    password: password.as_str(),
                })
                .await?;
                console.info(format!("{email} can sign in now."));
            }
        }

        console.line(format!("Password: {password}"));
        console.warn("It is shown only this once.");

        Ok(())
    }
}
