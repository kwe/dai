use laravel::model::{create, update};
use laravel::time::Timestamp;

use crate::models::{App, Run, RunKind, RunStatus, RunTarget, stage};

pub struct RunOptions {
    pub kind: RunKind,
    pub target: RunTarget,
    pub git_ref: Option<String>,
    pub auto_retry: bool,
    pub auto_merge: bool,
    pub requires_approval: bool,
}

pub async fn start(app: &App, options: &RunOptions) -> laravel::Result<Run> {
    let latest: Option<i64> = app.runs().max(Run::number).await?;
    let number = latest.unwrap_or_default() + 1;
    let git_ref = options.git_ref.clone().unwrap_or_else(|| "main".to_owned());

    create!(Run {
        app,
        number,
        kind: options.kind,
        status: RunStatus::Queued,
        target: options.target(),
        to_version: options.to_version(app, &git_ref),
        git_ref,
        stage: options.first_stage(),
        step: 0,
        from_version: &app.version,
        reason: "Started by hand from Argus",
        note: "Started by you just now. Waiting for a runner",
        auto_retry: options.auto_retry,
        auto_merge: options.auto_merge,
        requires_approval: options.requires_approval,
        started_at: laravel::now(),
        finished_at: None::<Timestamp>,
    })
    .await
}

pub async fn cancel(mut run: Run) -> laravel::Result<Run> {
    update!(run {
        status: RunStatus::Cancelled,
        finished_at: laravel::now(),
    })
    .await?;

    Ok(run)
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

    fn first_stage(&self) -> i16 {
        match self.kind {
            RunKind::Patch => stage::PATCH,
            RunKind::Deploy => stage::BUILD,
            RunKind::Redeploy if self.requires_approval => stage::APPROVAL,
            RunKind::Redeploy => stage::PRODUCTION,
        }
    }

    fn to_version(&self, app: &App, git_ref: &str) -> String {
        match self.kind {
            RunKind::Patch => next_patch(&app.version),
            RunKind::Deploy if git_ref == "main" => format!("main@{}", app.sha),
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
