use laravel::auth::RedirectIfAuthenticated;
use laravel::prelude::*;

use crate::http::handlers::{dashboard, designs, login, retries, runs, social};
use crate::http::middleware::sign_in_when_live;

pub fn routes(route: &mut Router) {
    route.middleware(sign_in_when_live).group(|route| {
        route.get("/", dashboard::show);
        route.get("/designs/{design}", designs::show);
        route.post("/runs", runs::store);
        route.post("/runs/{run}/retries", retries::store);
        route.post("/logout", login::destroy);
    });

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", login::show);
        route.get("/auth/github/redirect", social::redirect);
        route.get("/auth/github/callback", social::callback);
    });

    route.fallback(async || laravel::abort(404));
}
