use laravel::cache;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::github::{self, Job, Repository, WorkflowRun, dependabot};
use laravel::db::Json;

use crate::models::{App, Run, RunKind, RunStatus, RunStep, RunTarget, StepState, stage};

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
    let app = sync_app(installation_id, token, repository).await?;
    sync_run(token, &app).await?;

    Ok(app)
}

async fn sync_app(installation_id: i64, token: &str, repository: &Repository) -> laravel::Result<App> {
    let environment = &github::config().production_environment;
    let deployment = github::latest_deployment(token, &repository.full_name, environment).await?;
    let release = github::latest_release(token, &repository.full_name).await?;

    let existing = App::first_where(App::github_id.eq(repository.id)).await?;
    let known = existing.as_ref().filter(|app| !app.sha.is_empty());

    // When no successful deployment is in reach, what was live last time still is...
    let sha = match (&deployment, known) {
        (Some(deployment), _) => deployment.sha.clone(),
        (None, Some(app)) => app.sha.clone(),
        (None, None) => String::new(),
    };
    let version = match &release {
        Some(release) => release.tag_name.clone(),
        None if !sha.is_empty() => github::short_sha(&sha).to_owned(),
        None => "unreleased".to_owned(),
    };
    let deployed_at = deployment
        .as_ref()
        .map(|deployment| deployment.created_at)
        .or(known.map(|app| app.deployed_at))
        .or_else(|| release.as_ref().and_then(|release| release.published_at))
        .or(repository.pushed_at)
        .unwrap_or_else(|| laravel::now().into());

    match existing {
        Some(mut app) => {
            update!(app {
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

async fn sync_run(token: &str, app: &App) -> laravel::Result<()> {
    let runs = github::recent_runs(token, &app.repo, None).await?;
    let on_default_branch = github::recent_runs(token, &app.repo, Some(app.branch())).await?;
    let in_flight = in_flight(&runs, &on_default_branch);

    if let Some(workflow_run) = in_flight {
        let jobs = github::jobs(token, &app.repo, workflow_run.id).await?;
        save_run(token, app, workflow_run, &jobs).await?;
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

async fn save_run(token: &str, app: &App, workflow_run: &WorkflowRun, jobs: &[Job]) -> laravel::Result<()> {
    let mut progress = Progress::of(workflow_run, jobs);
    let existing = Run::first_where(Run::github_run_id.eq(workflow_run.id)).await?;
    let dependabot = match managed_by(workflow_run) {
        Some("dependabot") if progress.status == RunStatus::Failed => {
            let known = existing.as_ref().and_then(|run| run.dependabot.as_deref());
            dependabot::update(token, &app.repo, workflow_run, jobs, known).await
        }
        _ => None,
    };

    if let Some(note) = dependabot.as_ref().and_then(dependabot::note) {
        progress.note = note;
    }
    let git_ref = workflow_run
        .head_branch
        .clone()
        .unwrap_or_else(|| app.branch().to_owned());
    let reason = workflow_run
        .display_title
        .clone()
        .unwrap_or_else(|| format!("{} on {git_ref}", workflow_run.event));
    let started_at = workflow_run.run_started_at.unwrap_or(workflow_run.created_at);

    match existing {
        Some(run) if run.status == RunStatus::Cancelled && run.finished_at.is_some() => {}
        Some(mut run) => {
            // A rerun keeps its id, so a run that finished earlier is in flight again...
            update!(run {
                finished_at: None::<Timestamp>,
                requires_approval: run.requires_approval || progress.status == RunStatus::Approval,
                // A refusal holds for the attempt GitHub refused; a newer attempt can be rerun again...
                rerun_refusal: if progress.status == RunStatus::Failed
                    && run
                        .run_attempt
                        .is_none_or(|attempt| attempt == workflow_run.run_attempt)
                {
                    run.rerun_refusal.clone()
                } else {
                    None
                },
                run_attempt: workflow_run.run_attempt,
                managed_by: managed_by(workflow_run),
                workflow: workflow_of(workflow_run),
                steps: Json(progress.steps.clone()),
                dependabot: dependabot.clone().map(Json),
                to_version: github::short_sha(&workflow_run.head_sha),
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
                run_attempt: workflow_run.run_attempt,
                managed_by: managed_by(workflow_run),
                workflow: workflow_of(workflow_run),
                steps: Json(progress.steps.clone()),
                dependabot: dependabot.map(Json),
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
            return save_run(token, app, latest, &jobs).await;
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

/// GitHub runs some workflows itself, like Dependabot's update jobs, and won't let an app rerun them...
fn managed_by(run: &WorkflowRun) -> Option<&'static str> {
    let path = run.path.as_deref().unwrap_or_default();

    path.starts_with("dynamic/dependabot/").then_some("dependabot")
}

/// The workflow's file name: `deploy.yml` for `.github/workflows/deploy.yml`, `dependabot-updates` for Dependabot's.
fn workflow_of(run: &WorkflowRun) -> Option<String> {
    let path = run.path.as_deref()?;

    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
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
    steps: Vec<RunStep>,
    note: String,
}

impl Progress {
    fn of(run: &WorkflowRun, jobs: &[Job]) -> Progress {
        let status = status_of(run);
        let job = current_job(jobs);
        let stage = match (status, job.and_then(|job| stage_of(&job.name)), kind_of(run)) {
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
            steps: job
                .map(|job| job.steps.iter().map(run_step).collect())
                .unwrap_or_default(),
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

fn run_step(step: &github::Step) -> RunStep {
    let state = match (step.status.as_str(), step.conclusion.as_deref()) {
        ("in_progress", _) => StepState::Running,
        ("completed", Some("skipped")) => StepState::Skipped,
        ("completed", conclusion) if is_failure(conclusion) || conclusion == Some("cancelled") => StepState::Failed,
        ("completed", _) => StepState::Passed,
        _ => StepState::Pending,
    };

    RunStep {
        name: step.name.clone(),
        state,
    }
}

fn is_failure(conclusion: Option<&str>) -> bool {
    matches!(conclusion, Some("failure" | "timed_out" | "startup_failure"))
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
