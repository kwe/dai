use laravel::auth::Auth;
use laravel::inertia::{self, Inertia, props};
use laravel::prelude::*;

use crate::github;
use crate::models::User;

#[laravel::auth::page(login)]
pub async fn show() -> laravel::Result<Response> {
    if !github::is_live() {
        return Ok(Redirect::to("/").into_response());
    }

    Ok(inertia::render("Login", props! {}).into_response())
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;

    inertia.clear_history();

    Ok(Redirect::to("/login"))
}
