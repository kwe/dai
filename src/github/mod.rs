mod dependabot;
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
    pub suspended_at: Option<Timestamp>,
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
    #[serde(default)]
    pub run_attempt: i64,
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
    #[serde(default)]
    pub id: i64,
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
    pub id: i64,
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

/// Every installation of the app that isn't suspended.
pub async fn installations() -> laravel::Result<Vec<Installation>> {
    let jwt = app_jwt()?;
    let mut installations = Vec::new();

    for page in 1.. {
        let batch: Vec<Installation> = api(&jwt)
            .get(format!("/app/installations?per_page=100&page={page}"))
            .await?
            .json()?;
        let done = batch.len() < 100;

        installations.extend(
            batch
                .into_iter()
                .filter(|installation| installation.suspended_at.is_none()),
        );

        if done {
            break;
        }
    }

    Ok(installations)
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

/// The newest runs on any branch, and separately the newest on one branch, so busy feature branches can't hide it.
pub async fn recent_runs(token: &str, repo: &str, branch: Option<&str>) -> laravel::Result<Vec<WorkflowRun>> {
    #[derive(Deserialize)]
    struct Page {
        workflow_runs: Vec<WorkflowRun>,
    }

    let path = match branch {
        Some(branch) => format!(
            "/repos/{repo}/actions/runs?per_page=10&exclude_pull_requests=true&branch={}",
            urlencode(branch)
        ),
        None => format!("/repos/{repo}/actions/runs?per_page=30&exclude_pull_requests=true"),
    };
    let page: Option<Page> = get(token, &path).await?;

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

    let mut jobs = Vec::new();

    for page in 1.. {
        let path = format!("/repos/{repo}/actions/runs/{run_id}/jobs?filter=latest&per_page=100&page={page}");
        let batch: Vec<Job> = get::<Page>(token, &path)
            .await?
            .map(|page| page.jobs)
            .unwrap_or_default();
        let done = batch.len() < 100;

        jobs.extend(batch);

        if done {
            break;
        }
    }

    Ok(jobs)
}

/// A job's plain-text log, which is where Dependabot writes why an update failed.
pub async fn job_log(token: &str, repo: &str, job_id: i64) -> laravel::Result<Option<String>> {
    let response = request(token)
        .get(format!("/repos/{repo}/actions/jobs/{job_id}/logs"))
        .await?;

    if response.status() == 404 || response.status() == 410 {
        return Ok(None);
    }

    // GitHub answers with a short-lived download link; it is signed, so the token stays with GitHub...
    let response = match response.header("location").filter(|_| response.redirect()) {
        Some(location) => client::get(location.to_owned()).await?,
        None => response,
    };

    Ok(Some(response.ensure_successful()?.text().into_owned()))
}

#[derive(Clone, Debug, Deserialize)]
pub struct DependabotAlert {
    pub number: i64,
    pub html_url: String,
    pub security_advisory: Advisory,
    pub security_vulnerability: Vulnerability,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Advisory {
    pub summary: String,
    pub severity: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Vulnerability {
    pub first_patched_version: Option<PatchedVersion>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PatchedVersion {
    pub identifier: String,
}

/// The open Dependabot alerts for a package, or `None` when the app may not read alerts: that takes the "Dependabot alerts" permission, which installations grant separately.
pub async fn dependabot_alerts(
    token: &str,
    repo: &str,
    package: &str,
) -> laravel::Result<Option<Vec<DependabotAlert>>> {
    let path = format!(
        "/repos/{repo}/dependabot/alerts?state=open&per_page=100&package={}",
        urlencode(package)
    );

    get_unless(token, &path, &[403, 404]).await
}

/// The newest deployment to the environment that succeeded; a failed or pending one isn't what's live...
pub async fn latest_deployment(token: &str, repo: &str, environment: &str) -> laravel::Result<Option<Deployment>> {
    #[derive(Deserialize)]
    struct Status {
        state: String,
    }

    // Looks a few pages back, past a run of failed attempts, without reading the whole history every minute...
    for page in 1..=5 {
        let path = format!(
            "/repos/{repo}/deployments?per_page=10&page={page}&environment={}",
            urlencode(environment)
        );
        let deployments: Vec<Deployment> = get(token, &path).await?.unwrap_or_default();
        let done = deployments.len() < 10;

        for deployment in deployments {
            let path = format!("/repos/{repo}/deployments/{}/statuses?per_page=1", deployment.id);
            let statuses: Vec<Status> = get(token, &path).await?.unwrap_or_default();

            if statuses.first().is_some_and(|status| status.state == "success") {
                return Ok(Some(deployment));
            }
        }

        if done {
            break;
        }
    }

    Ok(None)
}

pub async fn latest_release(token: &str, repo: &str) -> laravel::Result<Option<Release>> {
    get(token, &format!("/repos/{repo}/releases/latest")).await
}

/// Starts a workflow, sending the run's options as inputs when the workflow declares them. GitHub names the new run only where it supports `return_run_details`...
pub async fn dispatch(
    token: &str,
    repo: &str,
    workflow: &str,
    git_ref: &str,
    mut inputs: Value,
) -> laravel::Result<Option<Dispatched>> {
    let path = format!("/repos/{repo}/actions/workflows/{}/dispatches", urlencode(workflow));
    let body = json!({ "ref": git_ref, "inputs": inputs, "return_run_details": true });
    let response = api(token).post(&path).json(&body).send().await;

    let response = match response {
        Err(client::Error::Status(response)) if response.status() == 422 => {
            let unexpected = unexpected_inputs(&response.text());

            if unexpected.is_empty() {
                return Err(client::Error::Status(response).into());
            }

            if let Some(inputs) = inputs.as_object_mut() {
                inputs.retain(|name, _| !unexpected.contains(name));
            }

            api(token)
                .post(&path)
                .json(json!({ "ref": git_ref, "inputs": inputs, "return_run_details": true }))
                .await?
        }
        response => response?,
    };

    if response.status() == 204 {
        return Ok(None);
    }

    Ok(Some(response.json()?))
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

pub enum Rerun {
    Accepted,
    /// GitHub won't rerun this attempt, with its reason.
    Refused(String),
    /// GitHub is rate limiting the app; worth trying again after the wait.
    Limited(String),
}

/// Runs a finished run's failed jobs again, and the jobs that depend on them, under the same run id. A server error or lost response leaves it unknown...
pub async fn rerun_failed_jobs(token: &str, repo: &str, run_id: i64) -> laravel::Result<Rerun> {
    let response = request(token)
        .post(format!("/repos/{repo}/actions/runs/{run_id}/rerun-failed-jobs"))
        .await?;

    if !response.client_error() {
        response.ensure_successful()?;

        return Ok(Rerun::Accepted);
    }

    let body: Value = serde_json::from_str(&response.text()).unwrap_or_default();
    let reason = format!(
        "{} ({})",
        body["message"].as_str().unwrap_or("no reason given"),
        response.status()
    );
    let retry_after = response
        .header("retry-after")
        .and_then(|seconds| seconds.parse::<u64>().ok());
    let reset_at = response
        .header("x-ratelimit-reset")
        .filter(|_| response.header("x-ratelimit-remaining") == Some("0"))
        .and_then(|epoch| epoch.parse::<u64>().ok());

    if response.status() == 429 || retry_after.is_some() || reset_at.is_some() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let wait = retry_after
            .or(reset_at.map(|reset| reset.saturating_sub(now)))
            .unwrap_or(60);

        return Ok(Rerun::Limited(format!("{reason}. Try again in {}", wait_label(wait))));
    }

    Ok(Rerun::Refused(reason))
}

fn wait_label(seconds: u64) -> String {
    match seconds.div_ceil(60) {
        0 | 1 => "a minute".to_owned(),
        minutes => format!("{minutes} minutes"),
    }
}

/// A repository of the app's installations that the person behind a user token can see on GitHub.
#[derive(Clone, Debug, Deserialize)]
pub struct Accessible {
    pub id: i64,
    #[serde(default)]
    pub permissions: Permissions,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub push: bool,
}

/// Every repository of the app's installations the person behind a user token can see, with whether they can push to it.
pub async fn accessible_repositories(user_token: &str) -> laravel::Result<Vec<Accessible>> {
    #[derive(Deserialize)]
    struct Installations {
        installations: Vec<Installation>,
    }

    #[derive(Deserialize)]
    struct Repositories {
        repositories: Vec<Accessible>,
    }

    let mut accessible = Vec::new();

    for page in 1.. {
        let batch: Installations = api(user_token)
            .get(format!("/user/installations?per_page=100&page={page}"))
            .await?
            .json()?;
        let done = batch.installations.len() < 100;

        for installation in &batch.installations {
            for page in 1.. {
                let repositories: Repositories = api(user_token)
                    .get(format!(
                        "/user/installations/{}/repositories?per_page=100&page={page}",
                        installation.id
                    ))
                    .await?
                    .json()?;
                let done = repositories.repositories.len() < 100;

                accessible.extend(repositories.repositories);

                if done {
                    break;
                }
            }
        }

        if done {
            break;
        }
    }

    Ok(accessible)
}

pub fn short_sha(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Reads with GitHub's ETags so an unchanged resource costs nothing against the rate limit...
async fn get<T: DeserializeOwned>(token: &str, path: &str) -> laravel::Result<Option<T>> {
    get_unless(token, path, &[404]).await
}

/// Like `get`, with `None` for each of `absent`: a 403, for one, where the app lacks an optional permission.
async fn get_unless<T: DeserializeOwned>(token: &str, path: &str, absent: &[u16]) -> laravel::Result<Option<T>> {
    #[derive(Deserialize, Serialize)]
    struct Cached {
        etag: String,
        body: Value,
    }

    let key = format!("github:etag:{}:{path}", fingerprint(token));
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

    if absent.contains(&response.status().as_u16()) {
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

/// Keeps each token's cached responses apart, since one path answers differently for each installation...
fn fingerprint(token: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    token.hash(&mut hasher);
    hasher.finish()
}

/// The input names in GitHub's `Unexpected inputs provided: ["kind", "target"]` refusal...
fn unexpected_inputs(body: &str) -> Vec<String> {
    let message: Value = serde_json::from_str(body).unwrap_or_default();
    let Some(list) = message["message"]
        .as_str()
        .and_then(|message| message.split_once("Unexpected inputs provided:"))
    else {
        return Vec::new();
    };

    serde_json::from_str(list.1.trim()).unwrap_or_default()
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
