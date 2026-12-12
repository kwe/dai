use laravel::prelude::*;

use crate::http::handlers::{dashboard, designs, runs};

pub fn routes(route: &mut Router) {
    route.get("/", dashboard::show);
    route.get("/designs/{design}", designs::show);
    route.post("/runs", runs::store);

    route.fallback(async || laravel::abort(404));
}
