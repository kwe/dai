mod sync;

use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use laravel::cache;
use laravel::http::client::{self, PendingRequest};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::services::GitHub;

pub use sync::{SYNCED_AT_KEY, fleet as sync};

const API: &str = "https://api.github.com";

pub fn is_live() -> bool {
    laravel::config().section::<GitHub>().is_live()
}

pub fn config() -> GitHub {
    laravel::config().section::<GitHub>().clone()
}

#[derive(Clone, Debug, Deserialize)]
pub struct Installation {
    pub id: i64,
    pub account: Account,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Account {
    pub login: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Repository {
    pub id: i64,
    pub name: String,
    pub full_name: String,
    pub default_branch: String,
    #[serde(default)]
    pub archived: bool,
    pub pushed_at: Option<Timestamp>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WorkflowRun {
    pub id: i64,
    pub name: Option<String>,
    pub display_title: Option<String>,
    pub run_number: i64,
    pub event: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub head_branch: Option<String>,
    pub head_sha: String,
    pub path: Option<String>,
    pub html_url: String,
    pub run_started_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub actor: Option<Account>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Job {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Step {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Deployment {
    pub sha: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub published_at: Option<Timestamp>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Dispatched {
    pub workflow_run_id: i64,
    pub html_url: String,
}

/// Every installation of the app, each with a token that acts on its repositories.
pub async fn installations() -> laravel::Result<Vec<(Installation, String)>> {
    let jwt = app_jwt()?;
    let installations: Vec<Installation> = api(&jwt).get("/app/installations?per_page=100").await?.json()?;
    let mut tokens = Vec::with_capacity(installations.len());

    for installation in installations {
        let token = installation_token(installation.id).await?;
        tokens.push((installation, token));
    }

    Ok(tokens)
}

pub async fn installation_token(installation_id: i64) -> laravel::Result<String> {
    #[derive(Deserialize, Serialize)]
    struct AccessToken {
        token: String,
    }

    let key = format!("github:installation:{installation_id}:token");

    // Installation tokens last an hour; keep each for a little less...
    let token: AccessToken = cache::remember(&key, 50.minutes(), async || {
        Ok(api(&app_jwt()?)
            .post("/app/installations/{id}/access_tokens")
            .url_parameters([("id", installation_id.to_string())])
            .await?
            .json()?)
    })
    .await?;

    Ok(token.token)
}

pub async fn repositories(token: &str) -> laravel::Result<Vec<Repository>> {
    #[derive(Deserialize)]
    struct Page {
        repositories: Vec<Repository>,
    }

    let mut repositories = Vec::new();

    for page in 1.. {
        let batch: Page = get(token, &format!("/installation/repositories?per_page=100&page={page}"))
            .await?
            .unwrap_or(Page { repositories: vec![] });
        let done = batch.repositories.len() < 100;

        repositories.extend(batch.repositories);

        if done {
            break;
        }
    }

    Ok(repositories)
}

pub async fn recent_runs(token: &str, repo: &str) -> laravel::Result<Vec<WorkflowRun>> {
    #[derive(Deserialize)]
    struct Page {
        workflow_runs: Vec<WorkflowRun>,
    }

    let page: Option<Page> = get(
        token,
        &format!("/repos/{repo}/actions/runs?per_page=10&exclude_pull_requests=true"),
    )
    .await?;

    Ok(page.map(|page| page.workflow_runs).unwrap_or_default())
}

pub async fn run(token: &str, repo: &str, run_id: i64) -> laravel::Result<Option<WorkflowRun>> {
    get(token, &format!("/repos/{repo}/actions/runs/{run_id}")).await
}

pub async fn jobs(token: &str, repo: &str, run_id: i64) -> laravel::Result<Vec<Job>> {
    #[derive(Deserialize)]
    struct Page {
        jobs: Vec<Job>,
    }

    let page: Option<Page> = get(
        token,
        &format!("/repos/{repo}/actions/runs/{run_id}/jobs?filter=latest&per_page=50"),
    )
    .await?;

    Ok(page.map(|page| page.jobs).unwrap_or_default())
}

pub async fn latest_deployment(token: &str, repo: &str, environment: &str) -> laravel::Result<Option<Deployment>> {
    let path = format!(
        "/repos/{repo}/deployments?per_page=1&environment={}",
        urlencode(environment)
    );
    let deployments: Option<Vec<Deployment>> = get(token, &path).await?;

    Ok(deployments.and_then(|deployments| deployments.into_iter().next()))
}

pub async fn latest_release(token: &str, repo: &str) -> laravel::Result<Option<Release>> {
    get(token, &format!("/repos/{repo}/releases/latest")).await
}

/// Starts a workflow, sending the run's options as inputs when the workflow declares them...
pub async fn dispatch(
    token: &str,
    repo: &str,
    workflow: &str,
    git_ref: &str,
    inputs: Value,
) -> laravel::Result<Dispatched> {
    let path = format!("/repos/{repo}/actions/workflows/{}/dispatches", urlencode(workflow));
    let body = json!({ "ref": git_ref, "inputs": inputs, "return_run_details": true });
    let response = api(token).post(&path).json(&body).send().await;

    let response = match response {
        Err(client::Error::Status(response)) if response.status() == 422 && is_unexpected_inputs(&response.text()) => {
            api(token)
                .post(&path)
                .json(json!({ "ref": git_ref, "return_run_details": true }))
                .await?
        }
        response => response?,
    };

    Ok(response.json()?)
}

pub async fn cancel(token: &str, repo: &str, run_id: i64) -> laravel::Result<()> {
    let response = request(token)
        .post(format!("/repos/{repo}/actions/runs/{run_id}/cancel"))
        .await?;

    // A run that already finished can't be cancelled, which is fine here...
    if response.failed() && response.status() != 409 {
        response.ensure_successful()?;
    }

    Ok(())
}

/// Whether the person behind a user token can see a repository the app is installed on.
pub async fn can_see_an_installation(user_token: &str) -> laravel::Result<bool> {
    let installations: Value = api(user_token).get("/user/installations?per_page=1").await?.json()?;

    Ok(installations["total_count"].as_i64().unwrap_or_default() > 0)
}

pub fn short_sha(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Reads with GitHub's ETags so an unchanged resource costs nothing against the rate limit...
async fn get<T: DeserializeOwned>(token: &str, path: &str) -> laravel::Result<Option<T>> {
    #[derive(Deserialize, Serialize)]
    struct Cached {
        etag: String,
        body: Value,
    }

    let key = format!("github:etag:{path}");
    let cached: Option<Cached> = cache::get(&key).await.ok().flatten();
    let mut pending = request(token).get(path);

    if let Some(cached) = &cached {
        pending = pending.header("if-none-match", cached.etag.as_str());
    }

    let response = pending.await?;

    if response.status() == 304
        && let Some(cached) = cached
    {
        return Ok(Some(serde_json::from_value(cached.body)?));
    }

    if response.status() == 404 {
        return Ok(None);
    }

    let response = response.ensure_successful()?;
    let body: Value = response.json()?;

    if let Some(etag) = response.header("etag") {
        cache::put(
            &key,
            Cached {
                etag: etag.to_owned(),
                body: body.clone(),
            },
            1.day(),
        )
        .await?;
    }

    Ok(Some(serde_json::from_value(body)?))
}

fn api(token: &str) -> PendingRequest {
    request(token).ensure_successful()
}

fn request(token: &str) -> PendingRequest {
    client::base_url(API)
        .token(token)
        .accept("application/vnd.github+json")
        .header("x-github-api-version", "2022-11-28")
}

/// A short-lived token that proves a request comes from the app itself.
fn app_jwt() -> laravel::Result<String> {
    #[derive(Serialize)]
    struct Claims<'a> {
        iat: u64,
        exp: u64,
        iss: &'a str,
    }

    let config = config();
    let Some(app_id) = config.app_id.as_deref() else {
        return Err(laravel::Error::msg("GITHUB_APP_ID is not set"));
    };
    let pem = private_key(&config)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // GitHub allows a minute of clock drift and tokens of at most ten minutes...
    let claims = Claims {
        iat: now - 60,
        exp: now + 9 * 60,
        iss: app_id,
    };
    let key = EncodingKey::from_rsa_pem(pem.as_bytes())
        .map_err(|error| laravel::Error::msg(format!("GitHub App private key: {error}")))?;

    jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &key)
        .map_err(|error| laravel::Error::msg(format!("GitHub App token: {error}")))
}

fn private_key(config: &GitHub) -> laravel::Result<String> {
    if let Some(pem) = &config.private_key {
        return Ok(pem.replace("\\n", "\n"));
    }

    match &config.private_key_path {
        Some(path) => Ok(std::fs::read_to_string(path)?),
        None => Err(laravel::Error::msg("GITHUB_APP_PRIVATE_KEY is not set")),
    }
}

fn is_unexpected_inputs(body: &str) -> bool {
    body.contains("Unexpected inputs")
}

fn urlencode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
