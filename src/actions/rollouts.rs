use crate::actions::runs::{self, RunOptions};
use crate::models::{App, Dispatch, Rollout, Run, RunStatus, User};
use laravel::model::{create, update};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Plan {
    options: RunOptions,
    pending: Vec<i64>,
    running: Vec<i64>,
    width: usize,
    canary: usize,
}

pub async fn enqueue(
    user: &User,
    pending: Vec<i64>,
    options: RunOptions,
    width: usize,
    canary: usize,
) -> laravel::Result<i64> {
    let plan = Plan {
        options,
        pending,
        running: Vec::new(),
        width,
        canary,
    };
    let rollout = create!(Rollout {
        operator_id: user.id as i64,
        state: "waiting",
        plan: serde_json::to_value(plan)?,
    })
    .await?;
    Ok(rollout.id)
}

pub async fn audited_start(
    app: &App,
    user: &User,
    options: &RunOptions,
    rollout_id: Option<i64>,
    replaces: Option<i64>,
) -> laravel::Result<Option<Run>> {
    let mut inputs = serde_json::to_value(options)?;
    inputs["git_ref"] = serde_json::json!(if options.kind == crate::models::RunKind::Redeploy {
        app.branch()
    } else {
        options.git_ref.as_deref().unwrap_or(app.branch())
    });
    if options.kind == crate::models::RunKind::Redeploy {
        inputs["deployment_sha"] = serde_json::json!(options.rollback_sha.as_ref().unwrap_or(&app.sha));
    }
    let mut entry = create!(Dispatch {
        app_id: app.id,
        repo: &app.repo,
        actor: format!("{} (#{})", user.name, user.id),
        state: "requested",
        rollout_id,
        replaces,
        options: inputs,
    })
    .await?;
    let result = runs::start(app, options).await;
    let (state, run_id) = match &result {
        Ok(Some(run)) => ("accepted", run.github_run_id),
        Ok(None) => ("accepted without ID", None),
        Err(_) => ("unconfirmed", None),
    };
    update!(entry {
        state: state,
        run_id: run_id
    })
    .await?;
    result
}

pub async fn advance() -> laravel::Result<()> {
    if !crate::github::is_live() {
        return Ok(());
    }
    let batches = Rollout::query()
        .filter(Rollout::state.eq("waiting"))
        .order_by(Rollout::id)
        .get()
        .await?;
    for mut rollout in batches {
        if let Err(error) = step(&mut rollout).await {
            tracing::warn!(%error,rollout=rollout.id,"Rollout stopped");
            update!(rollout { state: "stopped" }).await?;
        }
    }
    Ok(())
}

async fn step(rollout: &mut Rollout) -> laravel::Result<()> {
    let mut plan: Plan = serde_json::from_value(rollout.plan.clone())?;
    if !plan.running.is_empty() {
        let runs = Run::query().filter(Run::id.is_in(&plan.running)).get().await?;
        if runs.len() != plan.running.len()
            || runs
                .iter()
                .any(|r| matches!(r.status, RunStatus::Failed | RunStatus::Cancelled))
        {
            return update!(rollout { state: "stopped" }).await;
        }
        if runs.iter().any(|r| r.status != RunStatus::Succeeded) {
            return Ok(());
        }
        for run in runs {
            let app = App::find_or_fail(run.app_id).await?;
            let id = app.installation_id.ok_or_else(|| laravel::abort(409))?;
            let token = crate::github::installation_token(id).await?;
            let result =
                crate::github::run(&token, &app.repo, run.github_run_id.ok_or_else(|| laravel::abort(409))?).await?;
            if !result
                .is_some_and(|r| r.status.as_deref() == Some("completed") && r.conclusion.as_deref() == Some("success"))
            {
                return update!(rollout { state: "stopped" }).await;
            }
        }
        plan.running.clear();
    }
    if plan.pending.is_empty() {
        return update!(rollout { state: "completed" }).await;
    }
    let user = User::find_or_fail(rollout.operator_id as u64).await?;
    let count = if plan.canary > 0 {
        std::mem::take(&mut plan.canary)
    } else {
        plan.width
    };
    // Persist before the first side effect. An interrupted wave must never automatically replay.
    update!(rollout { state: "dispatching" }).await?;
    for id in plan.pending.drain(..count.min(plan.pending.len())) {
        let app = App::query()
            .filter(App::id.eq(id) & App::runnable_by(Some(&user)))
            .with(App::active_run)
            .first()
            .await?
            .filter(|app| app.active_run.as_ref().is_none())
            .ok_or_else(|| laravel::Error::msg("Target busy or unavailable"))?;
        let run = audited_start(&app, &user, &plan.options, Some(rollout.id), None)
            .await?
            .filter(|r| r.github_run_id.is_some())
            .ok_or_else(|| laravel::Error::msg("No run ID returned"))?;
        plan.running.push(run.id);
    }
    update!(rollout {
        state: "waiting",
        plan: serde_json::to_value(plan)?
    })
    .await
}
