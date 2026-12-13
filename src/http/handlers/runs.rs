use laravel::auth::Auth;
use laravel::prelude::*;

use crate::actions::runs::{self, RunOptions};
use crate::models::{App, RunKind, RunStatus, RunTarget, User};

#[laravel::input]
#[validate(anyone)]
pub struct StartRuns {
    #[validate(bail, required, max_items(100), each(exists(App::id)))]
    pub app_ids: Vec<i64>,
    pub replace_in_flight: bool,
    pub kind: RunKind,
    pub target: RunTarget,
    #[validate(max_length(255))]
    pub git_ref: Option<String>,
    pub auto_retry: bool,
    pub auto_merge: bool,
    pub requires_approval: bool,
}

/// Starting a run for one app may replace its in-flight run, as the start panel warns; a batch skips busy apps but replaces failed runs...
pub async fn store(auth: Auth<User>, Valid(input): Valid<StartRuns>) -> laravel::Result<Redirect> {
    let user = auth.user().await?;
    let apps = App::query()
        .filter(App::id.is_in(&input.app_ids) & App::runnable_by(user.as_ref()))
        .with(App::active_run)
        .get()
        .await?;
    let replace_in_flight = input.replace_in_flight && input.app_ids.len() == 1;
    let options = RunOptions::from(input);

    let mut refused = Vec::new();

    for app in &apps {
        let started = async {
            match app.active_run.as_ref() {
                // A failed run has ended on GitHub; it stays the app's failure until GitHub accepts its replacement...
                Some(run) if run.status == RunStatus::Failed => {
                    let started = runs::start(app, &options).await?;
                    runs::retire(run.clone()).await?;

                    return Ok(started);
                }
                Some(run) if replace_in_flight => {
                    runs::cancel(app, run.clone()).await?;
                }
                Some(_) => return Ok(None),
                None => {}
            }

            runs::start(app, &options).await
        };

        if let Err(error) = started.await {
            tracing::warn!(app = %app.repo, %error, "GitHub refused to start or cancel a run");
            refused.push(app.name.as_str());
        }
    }

    if refused.is_empty() {
        return Ok(Redirect::back());
    }

    Ok(Redirect::back().with(
        "status",
        format!(
            "GitHub didn't start a run for {}. Check that the workflow exists and has a workflow_dispatch trigger.",
            refused.join(", ")
        ),
    ))
}

impl From<StartRuns> for RunOptions {
    fn from(input: StartRuns) -> Self {
        RunOptions {
            kind: input.kind,
            target: input.target,
            git_ref: input.git_ref,
            auto_retry: input.auto_retry,
            auto_merge: input.auto_merge,
            requires_approval: input.requires_approval,
        }
    }
}
