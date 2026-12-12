use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::github;
use crate::http::handlers::{dashboard, login};
use crate::models::User;

pub async fn redirect() -> laravel::Result<Redirect> {
    social::redirect(Provider::GITHUB)
}

/// Signs in someone who can see at least one repository the GitHub App is installed on.
pub async fn callback(auth: Auth<User>) -> laravel::Result<Redirect> {
    let profile = match social::user(Provider::GITHUB).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(redirect!(login::show)),
        Err(error) => return Err(error.into()),
    };

    if !github::can_see_an_installation(&profile.token.access).await? {
        return Ok(redirect!(login::show).with(
            "status",
            "Your GitHub account can't see any repository the app is installed on.",
        ));
    }

    let user = find_or_create_user(&profile).await?;
    auth.login(&user).remember(true).await?;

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
    let email = match (profile.verified_email(), &profile.nickname) {
        (Some(email), _) => email.to_owned(),
        (None, Some(login)) => format!("{}+{login}@users.noreply.github.com", profile.id),
        (None, None) => format!("{}@users.noreply.github.com", profile.id),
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
