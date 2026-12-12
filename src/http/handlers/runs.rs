use laravel::auth::Auth;
use laravel::prelude::*;

use crate::actions::rollouts;
use crate::actions::runs::{self, RunOptions};
use crate::models::{App, RunKind, RunStatus, RunTarget, User};

#[laravel::input]
#[validate(anyone)]
pub struct StartRuns {
    #[validate(bail, required, max_items(100), each(exists(App::id)))]
    pub app_ids: Vec<i64>,
    #[validate(min_value(1), max_value(20))]
    pub concurrency: Option<u32>,
    #[validate(min_value(0), max_value(20))]
    pub canary: Option<u32>,
    pub rollback_sha: Option<String>,
    pub replace_in_flight: bool,
    pub replace_run_id: Option<i64>,
    pub kind: RunKind,
    pub target: RunTarget,
    #[validate(max_length(255))]
    pub git_ref: Option<String>,
    pub auto_retry: bool,
    pub auto_merge: bool,
    pub requires_approval: bool,
}

/// The scheduler advances live batches. Only a single run may replace an active workflow.
pub async fn store(auth: Auth<User>, Valid(input): Valid<StartRuns>) -> laravel::Result<Redirect> {
    let user = auth.user().await?;
    let apps = App::query()
        .filter(App::id.is_in(&input.app_ids) & App::runnable_by(user.as_ref()))
        .with(App::active_run)
        .get()
        .await?;
    if input.rollback_sha.is_some()
        && (input.app_ids.len() != 1
            || input.kind != RunKind::Redeploy
            || !input.requires_approval
            || input.auto_merge
            || input.replace_in_flight)
    {
        return Ok(Redirect::back().with("status", "Invalid rollback request."));
    }
    if crate::github::is_live() && (input.app_ids.len() > 1 || input.concurrency.is_some()) {
        let Some(user) = user.as_ref() else {
            return Err(laravel::abort(403));
        };
        let width = input.concurrency.unwrap_or(3) as usize;
        let canary = input.canary.unwrap_or(1) as usize;
        if apps.len() != input.app_ids.len()
            || apps.iter().any(|a| a.active_run.as_ref().is_some())
            || canary > width
            || canary > apps.len()
            || input.replace_in_flight
            || input.rollback_sha.is_some()
        {
            return Ok(Redirect::back().with(
                "status",
                "Check repository access, active runs and canary size. No batch was queued.",
            ));
        }
        let pending = input.app_ids.clone();
        let id = rollouts::enqueue(user, pending, input.into(), width, canary).await?;
        return Ok(Redirect::back().with("status", format!("Batch #{id} queued for the next sync.")));
    }
    let replace_in_flight = input.replace_in_flight && input.app_ids.len() == 1;
    let expected = input.replace_run_id;
    let options = RunOptions::from(input);

    let mut refused = Vec::new();

    let mut warnings = Vec::new();
    for app in &apps {
        let previous = app.active_run.as_ref();
        if let Some(run) = previous
            && run.status != RunStatus::Failed
            && (!replace_in_flight || (app.is_on_github() && expected != Some(run.id)))
        {
            warnings.push(format!("{} is busy. Refresh and confirm the current run.", app.repo));
            continue;
        }
        let result = match user.as_ref() {
            Some(person) if app.is_on_github() => {
                rollouts::audited_start(app, person, &options, None, previous.and_then(|r| r.github_run_id)).await
            }
            _ => runs::start(app, &options).await,
        };
        match result {
            Err(error) => {
                tracing::warn!(app = %app.repo, %error, "Workflow dispatch failed");
                refused.push(app.name.as_str());
            }
            Ok(_) => {
                if let Some(run) = previous
                    && let Err(error) = runs::cancel(app, run.clone()).await
                {
                    tracing::warn!(app = %app.repo, %error, "Previous run may still be active");
                    warnings.push(format!(
                        "{} started. Check the previous run on GitHub before proceeding.",
                        app.repo
                    ));
                }
            }
        }
    }
    if !warnings.is_empty() {
        if !refused.is_empty() {
            warnings.push(format!("Could not start {}.", refused.join(", ")));
        }
        return Ok(Redirect::back().with("status", warnings.join(" ")));
    }

    if refused.is_empty() {
        return Ok(Redirect::back());
    }

    Ok(Redirect::back().with(
        "status",
        format!(
            "Could not confirm dispatch for {}. Check GitHub runs, workflow inputs and production revision before retrying.",
            refused.join(", ")
        ),
    ))
}

impl From<StartRuns> for RunOptions {
    fn from(input: StartRuns) -> Self {
        RunOptions {
            rollback_sha: input.rollback_sha,
            kind: input.kind,
            target: input.target,
            git_ref: input.git_ref,
            auto_retry: input.auto_retry,
            auto_merge: input.auto_merge,
            requires_approval: input.requires_approval,
        }
    }
}
