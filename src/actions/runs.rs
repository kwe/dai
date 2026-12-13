use laravel::model::{create, update};
use laravel::time::Timestamp;

use serde_json::json;

use crate::github;
use crate::models::{App, Run, RunKind, RunStatus, RunTarget};

pub struct RunOptions {
    pub kind: RunKind,
    pub target: RunTarget,
    pub git_ref: Option<String>,
    pub auto_retry: bool,
    pub auto_merge: bool,
    pub requires_approval: bool,
}

/// Starts a run. In live mode that dispatches the app's workflow, which the sync then follows; when GitHub doesn't name the new run, the sync picks it up instead...
pub async fn start(app: &App, options: &RunOptions) -> laravel::Result<Option<Run>> {
    let git_ref = options.git_ref.clone().unwrap_or_else(|| app.branch().to_owned());
    let dispatched = match app.installation_id {
        Some(installation_id) if github::is_live() => match dispatch(installation_id, app, options, &git_ref).await? {
            Some(dispatched) => Some(dispatched),
            None => return Ok(None),
        },
        _ => None,
    };

    if let Some(dispatched) = &dispatched
        && let Some(synced) = Run::first_where(Run::github_run_id.eq(dispatched.id)).await?
    {
        return Ok(Some(synced));
    }

    let number = match &dispatched {
        Some(dispatched) => dispatched.number,
        None => app.runs().max::<i64>(Run::number).await?.unwrap_or_default() + 1,
    };

    let run = create!(Run {
        app,
        number,
        kind: options.kind,
        status: RunStatus::Queued,
        target: options.target(),
        to_version: options.to_version(app, &git_ref),
        git_ref,
        stage: Run::first_stage(options.kind, options.requires_approval),
        step: 0,
        from_version: &app.version,
        reason: "Started by hand from Argus",
        note: "Started by you just now. Waiting for a runner",
        auto_retry: options.auto_retry,
        auto_merge: options.auto_merge,
        requires_approval: options.requires_approval,
        started_at: laravel::now(),
        finished_at: None::<Timestamp>,
        github_run_id: dispatched.as_ref().map(|dispatched| dispatched.id),
        url: dispatched.map(|dispatched| dispatched.url),
    })
    .await?;

    Ok(Some(run))
}

pub async fn cancel(app: &App, mut run: Run) -> laravel::Result<Run> {
    if let (Some(installation_id), Some(run_id), true) = (app.installation_id, run.github_run_id, github::is_live()) {
        let token = github::installation_token(installation_id).await?;
        github::cancel(&token, &app.repo, run_id).await?;
    }

    update!(run {
        status: RunStatus::Cancelled,
        finished_at: laravel::now(),
    })
    .await?;

    Ok(run)
}

pub enum Rerun {
    Queued,
    Refused(String),
    Limited(String),
}

/// Reruns a failed run's failed jobs. On GitHub the rerun keeps the run's id, so the sync follows it from here; a refusal is kept for this attempt so the dashboard offers a new run instead...
pub async fn retry(app: &App, mut run: Run) -> laravel::Result<Rerun> {
    if let (Some(installation_id), Some(run_id), true) = (app.installation_id, run.github_run_id, github::is_live()) {
        let token = github::installation_token(installation_id).await?;

        match github::rerun_failed_jobs(&token, &app.repo, run_id).await? {
            github::Rerun::Accepted => {}
            github::Rerun::Limited(reason) => return Ok(Rerun::Limited(reason)),
            github::Rerun::Refused(reason) => {
                update!(run { rerun_refusal: &reason }).await?;

                return Ok(Rerun::Refused(reason));
            }
        }
    }

    update!(run {
        status: RunStatus::Queued,
        step: 0,
        step_name: None::<String>,
        note: "Rerunning the failed jobs. Waiting for a runner",
        started_at: laravel::now(),
        finished_at: None::<Timestamp>,
        rerun_refusal: None::<String>,
    })
    .await?;

    Ok(Rerun::Queued)
}

/// Takes a failed run off the dashboard once something has replaced it; there's nothing left to stop on GitHub...
pub async fn retire(mut run: Run) -> laravel::Result<Run> {
    update!(run {
        status: RunStatus::Cancelled,
        finished_at: laravel::now(),
    })
    .await?;

    Ok(run)
}

struct Dispatched {
    id: i64,
    number: i64,
    url: String,
}

async fn dispatch(
    installation_id: i64,
    app: &App,
    options: &RunOptions,
    git_ref: &str,
) -> laravel::Result<Option<Dispatched>> {
    let config = github::config();
    let workflow = match options.kind {
        RunKind::Patch => &config.patch_workflow,
        RunKind::Deploy | RunKind::Redeploy => &config.deploy_workflow,
    };
    // Workflow inputs arrive as strings in a workflow, so send them that way...
    let inputs = json!({
        "kind": options.kind,
        "target": options.target(),
        "auto_merge": options.auto_merge.to_string(),
        "requires_approval": options.requires_approval.to_string(),
    });

    let token = github::installation_token(installation_id).await?;
    let Some(dispatched) = github::dispatch(&token, &app.repo, workflow, git_ref, inputs).await? else {
        return Ok(None);
    };
    let run = github::run(&token, &app.repo, dispatched.workflow_run_id).await?;

    Ok(Some(Dispatched {
        id: dispatched.workflow_run_id,
        number: run.map_or(0, |run| run.run_number),
        url: dispatched.html_url,
    }))
}

impl RunOptions {
    /// Only a patch can stop at its pull request; anything else goes at least as far as staging...
    fn target(&self) -> RunTarget {
        match (self.kind, self.target) {
            (RunKind::Redeploy, _) => RunTarget::Production,
            (RunKind::Deploy, RunTarget::PullRequest) => RunTarget::Staging,
            (_, target) => target,
        }
    }

    fn to_version(&self, app: &App, git_ref: &str) -> String {
        match self.kind {
            RunKind::Patch => next_patch(&app.version),
            RunKind::Deploy if git_ref == app.branch() => format!("{git_ref}@{}", github::short_sha(&app.sha)),
            RunKind::Deploy => git_ref.to_owned(),
            RunKind::Redeploy => app.version.clone(),
        }
    }
}

fn next_patch(version: &str) -> String {
    match version.rsplit_once('.') {
        Some((head, patch)) => match patch.parse::<u64>() {
            Ok(patch) => format!("{head}.{}", patch + 1),
            Err(_) => version.to_owned(),
        },
        None => version.to_owned(),
    }
}
