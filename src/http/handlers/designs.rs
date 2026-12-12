use laravel::auth::Auth;
use laravel::inertia::Page;
use laravel::prelude::*;

use crate::http::handlers::dashboard::{self, DESIGN_SESSION_KEY, Design};
use crate::models::User;

pub async fn show(session: Session, auth: Auth<User>, Params(design): Params<Design>) -> laravel::Result<Page> {
    session.put(DESIGN_SESSION_KEY, design);

    dashboard::render(design, auth.user().await?.as_ref()).await
}
