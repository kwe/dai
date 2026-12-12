use laravel::inertia::Page;
use laravel::prelude::*;

use crate::http::handlers::dashboard::{self, DESIGN_SESSION_KEY, Design};

pub async fn show(session: Session, Params(design): Params<Design>) -> laravel::Result<Page> {
    session.put(DESIGN_SESSION_KEY, design);

    dashboard::render(design).await
}
