use laravel::cache;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;

use crate::github::pipeline::{self, Pipeline};
use crate::github::{self, Job, Repository, WorkflowRun};
use crate::models::{App, Run, RunKind, RunStatus, RunTarget, stage};

pub const SYNCED_AT_KEY: &str = "github:synced_at";

/// Mirrors every repository the app can see as an app, with the run it has in flight. One failing repository or installation doesn't stop the rest...
pub async fn fleet() -> laravel::Result<()> {
    let mut seen = Vec::new();
    let mut complete = true;

    for installation in github::installations().await? {
        let (token, repositories) = match installation_repositories(installation.id).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(installation = installation.id, %error, "Couldn't list an installation's repositories");
                complete = false;
                continue;
            }
        };

        for repository in repositories.iter().filter(|repository| !repository.archived) {
            match sync_repository(installation.id, &token, repository).await {
                Ok(app) => seen.push(app.id),
                Err(error) => {
                    tracing::warn!(repo = %repository.full_name, %error, "Couldn't sync a repository");

                    if let Some(app) = App::first_where(App::github_id.eq(repository.id)).await? {
                        seen.push(app.id);
                    }
                }
            }
        }
    }

    // Only forget repositories when every installation answered, so an outage doesn't empty the dashboard...
    if complete {
        App::query()
            .filter(App::github_id.is_not_null() & App::id.is_not_in(&seen))
            .delete()
            .await?;
    }

    cache::put(SYNCED_AT_KEY, laravel::now(), 30.days()).await?;

    Ok(())
}

async fn installation_repositories(installation_id: i64) -> laravel::Result<(String, Vec<Repository>)> {
    let token = github::installation_token(installation_id).await?;
    let repositories = github::repositories(&token).await?;

    Ok((token, repositories))
}

async fn sync_repository(installation_id: i64, token: &str, repository: &Repository) -> laravel::Result<App> {
    cache::lock(&format!("github:repo:{}", repository.id), 5.minutes())?
        .get(async || refresh(installation_id, token, repository).await)
        .await?
        .ok_or_else(|| laravel::Error::msg("Repository refresh in progress"))
}

#[derive(Queueable)]
pub struct RefreshRepository {
    pub github_id: i64,
    pub installation_id: i64,
}

#[job]
impl RefreshRepository {
    async fn handle(self) -> laravel::Result<()> {
        if !github::is_live() {
            return Ok(());
        }
        let Some(app) = App::first_where(App::github_id.eq(self.github_id)).await? else {
            return Ok(());
        };
        if app.installation_id != Some(self.installation_id) {
            return Ok(());
        }
        let token = github::installation_token(self.installation_id).await?;
        let Some(repo) = github::get::<Repository>(&token, &format!("/repos/{}", app.repo)).await? else {
            return Ok(());
        };
        if repo.id == self.github_id && !repo.archived {
            sync_repository(self.installation_id, &token, &repo).await?;
        }
        Ok(())
    }
}

async fn refresh(installation_id: i64, token: &str, repository: &Repository) -> laravel::Result<App> {
    let runs = github::recent_runs(token, &repository.full_name, None).await?;
    let app = sync_app(installation_id, token, repository, &runs).await?;
    sync_run(token, &app, &runs).await?;

    Ok(app)
}

async fn sync_app(
    installation_id: i64,
    token: &str,
    repository: &Repository,
    runs: &[WorkflowRun],
) -> laravel::Result<App> {
    let pipeline = Pipeline::load(token, &repository.full_name, &repository.default_branch).await?;
    let environment = &github::config().production_environment;
    let deployment = github::latest_deployment(token, &repository.full_name, environment).await?;

    let existing = App::first_where(App::github_id.eq(repository.id)).await?;
    let known = existing.as_ref().filter(|app| !app.sha.is_empty());

    // When no successful deployment is in reach, what was live last time still is...
    let sha = match (&deployment, known) {
        (Some(deployment), _) => deployment.sha.clone(),
        (None, Some(app)) => app.sha.clone(),
        (None, None) => String::new(),
    };
    let version = match github::matching_release(token, &repository.full_name, &sha).await? {
        Some(tag) => tag,
        None if !sha.is_empty() => github::short_sha(&sha).to_owned(),
        None => "unreleased".to_owned(),
    };
    let deployed_at = deployment
        .as_ref()
        .map(|deployment| deployment.created_at)
        .or(known.map(|app| app.deployed_at))
        .or(repository.pushed_at)
        .unwrap_or_else(|| laravel::now().into());

    let snapshot = pipeline
        .snapshot(token, &repository.full_name, environment, &sha, runs)
        .await?;
    match existing {
        Some(mut app) => {
            update!(app {
                snapshot: snapshot,
                name: &repository.name,
                repo: &repository.full_name,
                sha,
                version,
                deployed_at,
                installation_id: installation_id,
                default_branch: &repository.default_branch,
            })
            .await?;

            Ok(app)
        }
        None => {
            create!(App {
                snapshot: snapshot,
                name: &repository.name,
                repo: &repository.full_name,
                sha,
                version,
                deployed_at,
                github_id: repository.id,
                installation_id: installation_id,
                default_branch: &repository.default_branch,
            })
            .await
        }
    }
}

async fn sync_run(token: &str, app: &App, runs: &[WorkflowRun]) -> laravel::Result<()> {
    let on_default_branch = github::recent_runs(token, &app.repo, Some(app.branch())).await?;
    let in_flight = in_flight(runs, &on_default_branch);

    if let Some(workflow_run) = in_flight {
        let jobs = github::jobs(token, &app.repo, workflow_run.id).await?;
        save_run(app, workflow_run, &jobs).await?;
    }

    let stale = app
        .runs()
        .filter(Run::finished_at.is_null())
        .get()
        .await?
        .into_iter()
        .filter(|run| run.github_run_id != in_flight.map(|run| run.id));

    for run in stale {
        follow(token, app, run).await?;
    }

    Ok(())
}

/// The run still going, or else the latest run on the default branch when it failed and nothing has fixed it yet; a cancelled run fixes nothing...
fn in_flight<'a>(runs: &'a [WorkflowRun], on_default_branch: &'a [WorkflowRun]) -> Option<&'a WorkflowRun> {
    if let Some(run) = runs.iter().find(|run| run.status.as_deref() != Some("completed")) {
        return Some(run);
    }

    on_default_branch
        .iter()
        .find(|run| !matches!(run.conclusion.as_deref(), Some("cancelled" | "skipped")))
        .filter(|run| status_of(run) == RunStatus::Failed)
}

async fn save_run(app: &App, workflow_run: &WorkflowRun, jobs: &[Job]) -> laravel::Result<()> {
    let progress = Progress::of(workflow_run, jobs, app);
    let git_ref = workflow_run
        .head_branch
        .clone()
        .unwrap_or_else(|| app.branch().to_owned());
    let reason = workflow_run
        .display_title
        .clone()
        .unwrap_or_else(|| format!("{} on {git_ref}", workflow_run.event));
    let started_at = workflow_run.run_started_at.unwrap_or(workflow_run.created_at);

    match Run::first_where(Run::github_run_id.eq(workflow_run.id)).await? {
        Some(run) if run.status == RunStatus::Cancelled && run.finished_at.is_some() => {}
        Some(mut run) => {
            // A rerun keeps its id, so a run that finished earlier is in flight again...
            update!(run {
                finished_at: None::<Timestamp>,
                requires_approval: run.requires_approval || progress.status == RunStatus::Approval,
                to_version: if run.kind == RunKind::Redeploy {
                    run.to_version.clone()
                } else {
                    github::short_sha(&workflow_run.head_sha).to_owned()
                },
                number: workflow_run.run_number,
                status: progress.status,
                stage: progress.stage,
                step: progress.step,
                job: progress.job,
                step_name: progress.step_name,
                note: progress.note,
                reason,
                started_at,
                url: &workflow_run.html_url,
            })
            .await?;
        }
        None => {
            let kind = kind_of(workflow_run);

            create!(Run {
                app,
                number: workflow_run.run_number,
                kind,
                status: progress.status,
                target: if kind == RunKind::Patch {
                    RunTarget::PullRequest
                } else {
                    RunTarget::Production
                },
                git_ref,
                stage: progress.stage,
                step: progress.step,
                from_version: &app.version,
                to_version: github::short_sha(&workflow_run.head_sha),
                reason,
                note: progress.note,
                auto_retry: false,
                auto_merge: false,
                requires_approval: progress.status == RunStatus::Approval,
                started_at,
                finished_at: None::<Timestamp>,
                github_run_id: workflow_run.id,
                url: &workflow_run.html_url,
                job: progress.job,
                step_name: progress.step_name,
            })
            .await?;
        }
    }

    Ok(())
}

/// Keeps up with a run tracked besides the one in flight: it may still be going, like one started from the dashboard while a push build runs, or it has ended...
async fn follow(token: &str, app: &App, mut run: Run) -> laravel::Result<()> {
    let latest = match run.github_run_id {
        Some(id) => github::run(token, &app.repo, id).await?,
        None => None,
    };

    let status = match &latest {
        Some(latest) if latest.status.as_deref() != Some("completed") => {
            let jobs = github::jobs(token, &app.repo, latest.id).await?;
            return save_run(app, latest, &jobs).await;
        }
        Some(latest) => status_of(latest),
        None => RunStatus::Cancelled,
    };

    update!(run {
        status,
        finished_at: laravel::now(),
    })
    .await
}

fn status_of(run: &WorkflowRun) -> RunStatus {
    match (run.status.as_deref(), run.conclusion.as_deref()) {
        (Some("in_progress"), _) => RunStatus::Running,
        (Some("waiting" | "action_required"), _) => RunStatus::Approval,
        (Some("completed"), Some("success" | "neutral" | "skipped")) => RunStatus::Succeeded,
        (Some("completed"), Some("cancelled")) => RunStatus::Cancelled,
        (Some("completed"), _) => RunStatus::Failed,
        _ => RunStatus::Queued,
    }
}

fn kind_of(run: &WorkflowRun) -> RunKind {
    let path = run.path.as_deref().unwrap_or_default().to_lowercase();
    let branch = run.head_branch.as_deref().unwrap_or_default();
    let bot = run
        .actor
        .as_ref()
        .is_some_and(|actor| actor.login.starts_with("dependabot") || actor.login.starts_with("renovate"));

    if path.contains("patch") || bot || branch.starts_with("dependabot/") || branch.starts_with("renovate/") {
        RunKind::Patch
    } else if path.contains("redeploy") {
        RunKind::Redeploy
    } else {
        RunKind::Deploy
    }
}

/// Where a run is in the dashboard's pipeline, read from the job it is on.
struct Progress {
    status: RunStatus,
    stage: i16,
    step: i16,
    job: Option<String>,
    step_name: Option<String>,
    note: String,
}

impl Progress {
    fn of(run: &WorkflowRun, jobs: &[Job], app: &App) -> Progress {
        let status = status_of(run);
        let job = current_job(jobs);
        let stage = match (
            status,
            job.and_then(|job| {
                app.snapshot
                    .as_ref()
                    .and_then(|s| pipeline::mapped_stage(s, &job.name))
                    .or_else(|| stage_of(&job.name))
            }),
            kind_of(run),
        ) {
            (RunStatus::Approval, _, _) => stage::APPROVAL,
            (_, Some(stage), _) => stage,
            (_, None, RunKind::Patch) => stage::PATCH,
            (_, None, _) => stage::BUILD,
        };
        let (step, step_name) =
            match job.and_then(|job| current_step(job).map(|(index, step)| (index, step.name.clone()))) {
                Some((index, name)) => (index.min(stage::STEPS[stage as usize]), Some(name)),
                None => (0, None),
            };
        let workflow = run.name.clone().unwrap_or_else(|| "The workflow".to_owned());
        let job_name = job.map(|job| job.name.clone());

        let note = match (status, &job_name, &step_name) {
            (RunStatus::Queued, _, _) => format!("{workflow} is waiting for a runner"),
            (RunStatus::Approval, _, _) => format!("{workflow} is waiting for a reviewer to approve the deployment"),
            (RunStatus::Failed, Some(job), Some(step)) => format!("{job} failed at \"{step}\""),
            (RunStatus::Failed, _, _) => format!("{workflow} failed"),
            (_, Some(job), _) => format!("{workflow} is running {job}"),
            _ => format!("{workflow} is running"),
        };

        Progress {
            status,
            stage,
            step,
            job: job_name,
            step_name,
            note,
        }
    }
}

fn current_job(jobs: &[Job]) -> Option<&Job> {
    jobs.iter()
        .find(|job| job.status == "in_progress")
        .or_else(|| jobs.iter().find(|job| job.status != "completed"))
        .or_else(|| jobs.iter().find(|job| is_failure(job.conclusion.as_deref())))
        .or_else(|| jobs.last())
}

fn current_step(job: &Job) -> Option<(i16, &github::Step)> {
    let index = job
        .steps
        .iter()
        .position(|step| step.status == "in_progress")
        .or_else(|| job.steps.iter().position(|step| is_failure(step.conclusion.as_deref())))
        .or_else(|| job.steps.iter().rposition(|step| step.status == "completed"))?;

    Some((index as i16 + 1, &job.steps[index]))
}

fn is_failure(conclusion: Option<&str>) -> bool {
    conclusion.is_some_and(super::failed_conclusion)
}

/// The pipeline stage a job's name points to, if any.
fn stage_of(job: &str) -> Option<i16> {
    let job = job.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| job.contains(word));

    if has(&["patch", "bump", "update"]) {
        Some(stage::PATCH)
    } else if has(&["approv", "review"]) {
        Some(stage::APPROVAL)
    } else if has(&["prod", "release", "publish"]) {
        Some(stage::PRODUCTION)
    } else if has(&["stag", "preview"]) {
        Some(stage::STAGING)
    } else if has(&["test", "ci", "lint", "check", "spec"]) {
        Some(stage::TEST)
    } else if has(&["build", "image", "docker", "compile"]) {
        Some(stage::BUILD)
    } else {
        None
    }
}
