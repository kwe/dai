use laravel::auth::Auth;
use laravel::prelude::*;

use crate::actions::runs::{self, Rerun};
use crate::models::{App, Run, RunStatus, User};

/// Reruns only the app's active failed run, so a stale tab can't restart a run that something newer has replaced...
pub async fn store(auth: Auth<User>, run: Run) -> laravel::Result<Redirect> {
    let user = auth.user().await?;
    let Some(app) = App::query()
        .filter(App::id.eq(run.app_id) & App::runnable_by(user.as_ref()))
        .with(App::active_run)
        .first()
        .await?
    else {
        return Ok(Redirect::back().with("status", "You need push access to the repository to rerun its jobs."));
    };

    let is_active = app.active_run.as_ref().is_some_and(|active| active.id == run.id);

    if !is_active || run.status != RunStatus::Failed {
        return Ok(Redirect::back().with(
            "status",
            format!(
                "Run #{} on {} is no longer the failed run in flight, so nothing was rerun.",
                run.number, app.name
            ),
        ));
    }

    if run.managed_by.as_deref() == Some("dependabot") {
        return Ok(Redirect::back().with(
            "status",
            format!(
                "Dependabot runs run #{} on {} itself, so retry it from Dependabot's page on GitHub.",
                run.number, app.name
            ),
        ));
    }

    let number = run.number;
    let message = match runs::retry(&app, run).await {
        Ok(Rerun::Queued) => format!("Rerunning the failed jobs of run #{number} on {}.", app.name),
        Ok(Rerun::Refused(reason)) => format!(
            "GitHub won't rerun run #{number} on {}: {reason}. Start a new run instead.",
            app.name
        ),
        Ok(Rerun::Limited(reason)) => format!(
            "GitHub is rate limiting Dai, so run #{number} on {} wasn't rerun: {reason}.",
            app.name
        ),
        Err(error) => {
            tracing::warn!(app = %app.repo, %error, "Couldn't confirm a rerun of failed jobs");

            format!(
                "Couldn't confirm whether GitHub is rerunning run #{number} on {}. Check the run on GitHub before trying again.",
                app.name
            )
        }
    };

    Ok(Redirect::back().with("status", message))
}
