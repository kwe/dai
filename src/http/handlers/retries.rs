use laravel::auth::Auth;
use laravel::prelude::*;

use crate::actions::runs;
use crate::models::{App, Run, RunStatus, User};

pub async fn store(auth: Auth<User>, run: Run) -> laravel::Result<Redirect> {
    let user = auth.user().await?;
    let Some(app) = App::query()
        .filter(App::id.eq(run.app_id) & App::runnable_by(user.as_ref()))
        .first()
        .await?
    else {
        return Ok(Redirect::back().with("status", "You need push access to the repository to retry its runs."));
    };

    if run.status != RunStatus::Failed {
        return Ok(Redirect::back().with(
            "status",
            format!(
                "Run #{} on {} hasn't failed, so there's nothing to retry.",
                run.number, app.name
            ),
        ));
    }

    let number = run.number;

    match runs::retry(&app, run).await {
        Ok(_) => Ok(Redirect::back().with(
            "status",
            format!("Retrying the failed jobs of run #{number} on {}.", app.name),
        )),
        Err(error) => {
            tracing::warn!(app = %app.repo, %error, "GitHub refused to rerun failed jobs");

            Ok(Redirect::back().with(
                "status",
                format!(
                    "GitHub didn't retry run #{number} on {}. Runs older than 30 days can't be retried; check the run on GitHub.",
                    app.name
                ),
            ))
        }
    }
}
