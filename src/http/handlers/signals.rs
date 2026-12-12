use crate::{github, models::App};
use hmac::{Hmac, KeyInit, Mac};
use laravel::{cache, model::update, prelude::*};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

fn verify(request: &Request, secret: Option<String>) -> laravel::Result<()> {
    let secret = secret.filter(|s| github::is_live() && !s.is_empty()).or_abort(404)?;
    let signature = request
        .header("x-hub-signature-256")
        .and_then(|s| s.strip_prefix("sha256="))
        .and_then(|s| hex::decode(s).ok())
        .or_abort(401)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| laravel::abort(401))?;
    mac.update(request.content().or_abort(400)?);
    mac.verify_slice(&signature).map_err(|_| laravel::abort(401))
}

#[derive(laravel::validation::Validate, Deserialize)]
struct Event {
    installation: Id,
    repository: Id,
}
#[derive(laravel::validation::Validate, Deserialize)]
struct Id {
    id: i64,
}

pub async fn webhook(request: Request) -> laravel::Result<&'static str> {
    verify(&request, github::config().webhook_secret)?;
    if !matches!(
        request.header("x-github-event"),
        Some("workflow_run" | "workflow_job" | "deployment" | "deployment_status" | "release" | "push")
    ) {
        return Ok("ignored");
    }
    let event: Event = request.json()?;
    let delivery = request
        .header("x-github-delivery")
        .filter(|s| s.len() <= 80 && !s.is_empty())
        .or_abort(400)?;
    let key = format!("github:delivery:{delivery}");
    if !cache::add(&key, true, 1.day()).await? {
        return Ok("duplicate");
    }
    let result = github::RefreshRepository {
        github_id: event.repository.id,
        installation_id: event.installation.id,
    }
    .dispatch()
    .await;
    if let Err(error) = result {
        cache::forget(&key).await?;
        return Err(error);
    }
    Ok("queued")
}

#[derive(laravel::validation::Validate, Deserialize, Serialize)]
struct Reading {
    repo: String,
    observed: i64,
    check: Option<bool>,
    alarms: Vec<Alarm>,
    metrics: Vec<Metric>,
}
#[derive(laravel::validation::Validate, Deserialize, Serialize)]
struct Alarm {
    name: String,
    state: String,
}
#[derive(laravel::validation::Validate, Deserialize, Serialize)]
struct Metric {
    name: String,
    value: Option<f64>,
    unit: String,
}

pub async fn health(request: Request) -> laravel::Result<&'static str> {
    verify(&request, github::config().health_secret)?;
    let reading: Reading = request.json()?;
    let now = laravel::now().timestamp().as_second();
    if now.abs_diff(reading.observed) > 300 || reading.alarms.len() > 100 || reading.metrics.len() > 100 {
        return Err(laravel::abort(422));
    }
    let mut app = App::query()
        .filter(App::github_id.is_not_null() & App::repo.eq(&reading.repo))
        .first()
        .await?
        .or_abort(404)?;
    if app
        .health
        .as_ref()
        .and_then(|v| v["observed"].as_i64())
        .is_some_and(|t| t >= reading.observed)
    {
        return Ok("ignored");
    }
    update!(app {
        health: serde_json::to_value(reading)?
    })
    .await?;
    Ok("recorded")
}
