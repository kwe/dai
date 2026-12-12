use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::github;
use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            live => github::is_live(),
            user => user.as_ref().map(SignedIn::from),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignedIn {
    name: String,
    avatar_url: Option<String>,
}

impl From<&User> for SignedIn {
    fn from(user: &User) -> Self {
        SignedIn {
            name: user.name.clone(),
            avatar_url: user.avatar_url.clone(),
        }
    }
}
