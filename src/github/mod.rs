pub mod pipeline;
mod sync;

fn failed_conclusion(status: &str) -> bool {
    matches!(status, "failure" | "timed_out" | "startup_failure")
}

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

pub use sync::{RefreshRepository, SYNCED_AT_KEY, fleet as sync};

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
    pub event: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub head_branch: Option<String>,
    pub head_sha: String,
    pub path: Option<String>,
    pub html_url: String,
    pub run_started_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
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
    pub id: i64,
    pub sha: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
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

/// Only revisions older than the current deployment, including superseded successes.
pub async fn previous_deployment(token: &str, repo: &str, env: &str, current: &str) -> laravel::Result<Option<String>> {
    let path = format!(
        "/repos/{repo}/deployments?per_page=10&page=1&environment={}",
        urlencode(env)
    );
    let deployments: Vec<Deployment> = get(token, &path).await?.unwrap_or_default();
    let mut seen = false;
    for deployment in deployments {
        if deployment.sha == current {
            seen = true;
            continue;
        }
        if !seen {
            continue;
        }
        let path = format!("/repos/{repo}/deployments/{}/statuses?per_page=10", deployment.id);
        let statuses: Vec<Value> = get(token, &path).await?.unwrap_or_default();
        if statuses
            .iter()
            .find(|s| s["state"] != "inactive")
            .is_some_and(|s| s["state"] == "success")
        {
            return Ok(Some(deployment.sha));
        }
    }
    Ok(None)
}

pub async fn matching_release(token: &str, repo: &str, sha: &str) -> laravel::Result<Option<String>> {
    #[derive(Deserialize)]
    struct Commit {
        sha: String,
    }
    if sha.is_empty() {
        return Ok(None);
    }
    let Some(release) = get::<Release>(token, &format!("/repos/{repo}/releases/latest")).await? else {
        return Ok(None);
    };
    let tag = urlencode(&format!("refs/tags/{}", release.tag_name));
    let commit = get::<Commit>(token, &format!("/repos/{repo}/commits/{tag}")).await?;
    Ok(commit.filter(|c| c.sha == sha).map(|_| release.tag_name))
}

pub async fn file(token: &str, repo: &str, path: &str, git_ref: &str) -> laravel::Result<Option<Vec<u8>>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    #[derive(Deserialize)]
    struct File {
        content: String,
        encoding: String,
    }
    let path = format!("/repos/{repo}/contents/{path}?ref={}", urlencode(git_ref));
    let Some(file) = get::<File>(token, &path).await? else {
        return Ok(None);
    };
    if file.encoding != "base64" || file.content.len() > 512 * 1024 {
        return Err(laravel::Error::msg("Expected a small GitHub configuration file"));
    }
    Ok(Some(STANDARD.decode(file.content.replace('\n', ""))?))
}

fn check_inputs(yaml: &[u8], inputs: &Value) -> laravel::Result<()> {
    let definition: Value = serde_yaml_ng::from_slice(yaml)?;
    let declared = definition["on"]["workflow_dispatch"]["inputs"]
        .as_object()
        .ok_or_else(|| laravel::Error::msg("Missing workflow_dispatch inputs"))?;
    for (key, value) in inputs.as_object().expect("dispatch inputs are an object") {
        let spec = declared
            .get(key)
            .ok_or_else(|| laravel::Error::msg(format!("Missing input {key}")))?;
        if let Some(choices) = spec["options"].as_array()
            && !choices.contains(value)
        {
            return Err(laravel::Error::msg(format!("Unsupported choice for {key}")));
        }
    }
    for (key, spec) in declared {
        if spec["required"] == true && spec.get("default").is_none() && inputs.get(key).is_none() {
            return Err(laravel::Error::msg(format!("Missing value for {key}")));
        }
    }
    Ok(())
}

pub async fn dispatch(
    token: &str,
    repo: &str,
    workflow: &str,
    git_ref: &str,
    inputs: Value,
) -> laravel::Result<Option<Dispatched>> {
    let workflow = urlencode(workflow);
    let yaml = file(token, repo, &format!(".github/workflows/{workflow}"), git_ref)
        .await?
        .ok_or_else(|| laravel::Error::msg("Workflow not found"))?;
    check_inputs(&yaml, &inputs)?;
    let path = format!("/repos/{repo}/actions/workflows/{workflow}/dispatches");
    let body = json!({ "ref": git_ref, "inputs": inputs, "return_run_details": true });
    let response = api(token).post(&path).json(&body).await?;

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

/// Keeps each token's cached responses apart, since one path answers differently for each installation...
fn fingerprint(token: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    token.hash(&mut hasher);
    hasher.finish()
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
