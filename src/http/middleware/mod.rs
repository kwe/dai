mod handle_inertia_requests;

use laravel::auth::Authenticate;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;

use crate::github;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}

/// Live repositories are only for people signed in with GitHub; the demo fleet is open to anyone...
#[middleware]
pub async fn sign_in_when_live(request: Request, next: Next) -> laravel::Result<Response> {
    if github::is_live() {
        return Authenticate.handle(request, next).await;
    }

    Ok(next.run(request).await)
}
