use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use wident_polaris_api::{Done, Me};

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct SignIn {
    #[validate(required, max_length(255))]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

fn to_me(user: &User) -> Me {
    Me {
        name: user.name.clone(),
        email: user.email.clone(),
    }
}

/// Signs in with an email and a password. A wrong pair is a `422` that says so on `email`.
pub async fn login(auth: Auth<User>, Valid(form): Valid<SignIn>) -> laravel::Result<Json<Me>> {
    let user = auth
        .attempt(form.email.trim(), &form.password)
        .remember(form.remember)
        .await?;

    Ok(Json(to_me(&user)))
}

/// Signs out, here and on every device that was remembered.
pub async fn logout(auth: Auth<User>) -> laravel::Result<Json<Done>> {
    if auth.check().await? {
        auth.logout().await?;
    }

    Ok(Json(Done {
        message: "Signed out.".to_owned(),
    }))
}

/// Who is signed in, or a `401`.
pub async fn me(auth: Auth<User>) -> laravel::Result<Json<Me>> {
    let user = auth.user().await?.ok_or_else(|| laravel::abort(401))?;

    Ok(Json(to_me(&user)))
}
