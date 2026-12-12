use laravel::prelude::*;
use serde_json::json;

pub fn routes(route: &mut Router) {
    route.post("/github/webhook", crate::http::handlers::signals::webhook);
    route.post("/health/readings", crate::http::handlers::signals::health);
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
}
