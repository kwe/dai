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

/// Starts a run; for an app on GitHub that means dispatching its workflow, which the sync then follows.
pub async fn start(app: &App, options: &RunOptions) -> laravel::Result<Run> {
    let git_ref = options.git_ref.clone().unwrap_or_else(|| app.branch().to_owned());
    let dispatched = match app.installation_id {
        Some(installation_id) if app.is_on_github() => Some(dispatch(installation_id, app, options, &git_ref).await?),
        _ => None,
    };
    let number = match &dispatched {
        Some(dispatched) => dispatched.number,
        None => app.runs().max::<i64>(Run::number).await?.unwrap_or_default() + 1,
    };

    create!(Run {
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
    .await
}

pub async fn cancel(app: &App, mut run: Run) -> laravel::Result<Run> {
    if let (Some(installation_id), Some(run_id)) = (app.installation_id, run.github_run_id) {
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

struct Dispatched {
    id: i64,
    number: i64,
    url: String,
}

async fn dispatch(installation_id: i64, app: &App, options: &RunOptions, git_ref: &str) -> laravel::Result<Dispatched> {
    let config = github::config();
    let workflow = match options.kind {
        RunKind::Patch => &config.patch_workflow,
        RunKind::Deploy | RunKind::Redeploy => &config.deploy_workflow,
    };
    let inputs = json!({
        "kind": options.kind,
        "target": options.target(),
        "auto_merge": options.auto_merge,
        "requires_approval": options.requires_approval,
    });

    let token = github::installation_token(installation_id).await?;
    let dispatched = github::dispatch(&token, &app.repo, workflow, git_ref, inputs).await?;
    let run = github::run(&token, &app.repo, dispatched.workflow_run_id).await?;

    Ok(Dispatched {
        id: dispatched.workflow_run_id,
        number: run.map_or(0, |run| run.run_number),
        url: dispatched.html_url,
    })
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
