use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::github;
use crate::http::handlers::{dashboard, login};
use crate::models::User;

pub async fn redirect() -> laravel::Result<Redirect> {
    if !github::is_live() {
        return Ok(Redirect::to("/"));
    }

    social::redirect(Provider::GITHUB)
}

/// Signs in someone who can see at least one repository the GitHub App is installed on.
pub async fn callback(auth: Auth<User>) -> laravel::Result<Redirect> {
    let profile = match social::user(Provider::GITHUB).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(redirect!(login::show)),
        Err(error) => return Err(error.into()),
    };

    let accessible = github::accessible_repositories(&profile.token.access).await?;

    if accessible.is_empty() {
        return Ok(redirect!(login::show).with(
            "status",
            "Your GitHub account can't see any repository the app is installed on.",
        ));
    }

    let mut user = find_or_create_user(&profile).await?;
    let writable = accessible.iter().filter(|repository| repository.permissions.push);
    update!(user {
        writable_repository_ids: Json(writable.map(|repository| repository.id).collect::<Vec<_>>()),
        repository_ids: Json(accessible.iter().map(|repository| repository.id).collect::<Vec<_>>()),
    })
    .await?;

    // Not remembered, so access GitHub has since taken away is checked again at the next sign-in...
    auth.login(&user).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

async fn find_or_create_user(profile: &social::User) -> laravel::Result<User> {
    let name = profile
        .name
        .as_deref()
        .or(profile.nickname.as_deref())
        .unwrap_or(&profile.id);
    let linked = User::first_where(User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id)).await?;

    if let Some(mut user) = linked {
        update!(user {
            name,
            avatar_url: &profile.avatar
        })
        .await?;
        return Ok(user);
    }

    // People who keep their address private still need a unique one; GitHub's noreply address is theirs alone...
    // Accounts are linked by GitHub id only, never by email, so an address taken by another account falls back to the noreply one...
    let noreply = match &profile.nickname {
        Some(login) => format!("{}+{login}@users.noreply.github.com", profile.id),
        None => format!("{}@users.noreply.github.com", profile.id),
    };
    let email = match profile.verified_email() {
        Some(email) if User::first_where(User::email.eq(email)).await?.is_none() => email.to_owned(),
        _ => noreply,
    };

    create!(User {
        name,
        email,
        email_verified_at: laravel::now(),
        provider: &profile.provider,
        provider_id: &profile.id,
        avatar_url: &profile.avatar,
    })
    .await
}
