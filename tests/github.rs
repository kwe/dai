use app::models::{App, Run, RunStatus, RunStep, StepState, User};
use laravel::auth::social::{self, Provider};
use laravel::db::Json;
use laravel::http::Method;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

fn live() -> Application {
    app::testing::configure()
        .with_envs([
            ("GITHUB_APP_ID", "12345"),
            (
                "GITHUB_APP_PRIVATE_KEY_PATH",
                concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/github-app.pem"),
            ),
            ("GITHUB_CLIENT_ID", "Iv1.test"),
            ("GITHUB_CLIENT_SECRET", "secret"),
        ])
        .create()
}

async fn watcher() -> laravel::Result<User> {
    create!(User::factory() {
        repository_ids: Json(vec![101_i64, 102]),
        writable_repository_ids: Json(vec![101_i64]),
    })
    .await
}

fn workflow_run(id: i64, status: &str, conclusion: Option<&str>) -> serde_json::Value {
    json!({
        "id": id,
        "name": "Deploy",
        "display_title": "Bump serde to 1.0.230",
        "run_number": 88,
        "event": "push",
        "status": status,
        "conclusion": conclusion,
        "head_branch": "main",
        "head_sha": "4f9e2c1d0b8a7f6e5d4c3b2a1908f7e6d5c4b3a2",
        "path": ".github/workflows/deploy.yml",
        "html_url": format!("https://github.com/kwe/dai/actions/runs/{id}"),
        "run_started_at": "2026-12-12T15:50:00Z",
        "created_at": "2026-12-12T15:49:00Z",
        "actor": { "login": "kwe" },
    })
}

fn github_with_runs(runs: serde_json::Value) -> client::HttpFake {
    client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "api.github.com/app/installations?*",
            json!([{ "id": 7, "account": { "login": "kwe" } }]),
        )
        .with(
            "api.github.com/installation/repositories?*",
            json!({ "repositories": [{
                "id": 101,
                "name": "dai",
                "full_name": "kwe/dai",
                "default_branch": "main",
                "archived": false,
                "pushed_at": "2026-12-12T10:00:00Z",
            }] }),
        )
        .with(
            "/repos/kwe/dai/deployments/2/statuses?*",
            json!([{ "state": "success" }]),
        )
        .with(
            "/repos/kwe/dai/deployments/3/statuses?*",
            json!([{ "state": "failure" }]),
        )
        .with(
            "/repos/kwe/dai/deployments?*",
            json!([
                { "id": 3, "sha": "0000000aa1b2c3d4e5f60718293a4b5c6d7e8f90", "created_at": "2026-12-12T09:00:00Z" },
                { "id": 2, "sha": "ec48c90aa1b2c3d4e5f60718293a4b5c6d7e8f90", "created_at": "2026-12-11T09:00:00Z" },
            ]),
        )
        .with(
            "/repos/kwe/dai/releases/latest",
            json!({ "tag_name": "v1.4.2", "published_at": "2026-12-11T08:00:00Z" }),
        )
        .with(
            "/repos/kwe/dai/actions/runs/9001/jobs?*",
            json!({ "jobs": [
                { "name": "build", "status": "completed", "conclusion": "success", "steps": [] },
                { "name": "deploy-staging", "status": "in_progress", "conclusion": null, "steps": [
                    { "name": "pull image", "status": "completed", "conclusion": "success" },
                    { "name": "helm upgrade", "status": "in_progress", "conclusion": null },
                ] },
            ] }),
        )
        .with("/repos/kwe/dai/actions/runs?*", runs)
        .prevent_stray_requests()
}

#[laravel::test(app = live)]
async fn syncing_mirrors_each_repository_with_its_run_in_flight(app: Application) -> laravel::Result<()> {
    let _github = github_with_runs(json!({ "workflow_runs": [workflow_run(9001, "in_progress", None)] }));

    app::github::sync().await?;

    app.assert_database_has(
        "apps",
        json!({
            "github_id": 101,
            "name": "dai",
            "repo": "kwe/dai",
            "version": "v1.4.2",
            "sha": "ec48c90aa1b2c3d4e5f60718293a4b5c6d7e8f90",
            "installation_id": 7,
        }),
    )
    .await;
    app.assert_database_has(
        "runs",
        json!({
            "github_run_id": 9001,
            "number": 88,
            "kind": "deploy",
            "status": "running",
            "stage": 3,
            "step": 2,
            "job": "deploy-staging",
            "step_name": "helm upgrade",
            "to_version": "4f9e2c1",
            "reason": "Bump serde to 1.0.230",
            "workflow": "deploy.yml",
            "finished_at": null,
        }),
    )
    .await;

    let run = Run::first_where(Run::github_run_id.eq(9001_i64))
        .await?
        .expect("synced run");
    assert_eq!(
        run.steps.map(|steps| steps.to_vec()),
        Some(vec![
            RunStep {
                name: "pull image".into(),
                state: StepState::Passed
            },
            RunStep {
                name: "helm upgrade".into(),
                state: StepState::Running
            },
        ])
    );

    Ok(())
}

#[laravel::test(app = live)]
async fn syncing_finishes_runs_that_ended_and_drops_repositories_that_left(app: Application) -> laravel::Result<()> {
    let gone = App::factory().on_github().create().await?;
    create!(App::factory() { name: "zeus" }).await?;
    let _github = github_with_runs(json!({ "workflow_runs": [workflow_run(9000, "completed", Some("success"))] }))
        .with(
            "/repos/kwe/dai/actions/runs/9000",
            workflow_run(9000, "completed", Some("success")),
        );

    app::github::sync().await?;
    let dai = App::first_where(App::github_id.eq(101)).await?.expect("dai is synced");
    let earlier = create!(Run::factory() { app: &dai, github_run_id: 9000 }).await?;

    app::github::sync().await?;

    app.assert_database_has("runs", json!({ "id": earlier.id, "status": "succeeded" }))
        .await;
    app.assert_database_missing("apps", json!({ "id": gone.id })).await;
    app.assert_database_has("apps", json!({ "name": "zeus", "github_id": null }))
        .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_failed_run_on_the_default_branch_stays_in_flight(app: Application) -> laravel::Result<()> {
    let _github = github_with_runs(json!({ "workflow_runs": [workflow_run(9001, "completed", Some("failure"))] }));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "github_run_id": 9001, "status": "failed", "job": "deploy-staging", "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn guests_sign_in_before_seeing_live_repositories(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/login").await.assert_inertia().component("Login");
}

#[laravel::test(app = live)]
async fn the_dashboard_shows_only_repositories_from_github_when_live(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    create!(App::factory().on_github() { github_id: 101, name: "dai", repo: "kwe/dai" }).await?;
    App::factory().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("organization", "kwe")
        .equals("live", true)
        .has_count("apps", 1)
        .equals("apps.0.name", "dai");

    Ok(())
}

#[laravel::test]
async fn without_a_github_app_the_demo_fleet_is_open_to_anyone(app: Application) -> laravel::Result<()> {
    App::factory().create().await?;
    App::factory().on_github().create().await?;

    app.get("/")
        .await
        .assert_inertia()
        .equals("live", false)
        .equals("organization", "olympus-corp")
        .has_count("apps", 1);
    app.get("/login").await.assert_redirect_to("/");

    Ok(())
}

#[laravel::test(app = live)]
async fn starting_a_run_dispatches_the_workflow_on_github(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai =
        create!(App::factory().on_github() { github_id: 101, name: "dai", repo: "kwe/dai", version: "v1.4.2" }).await?;
    let github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/repos/kwe/dai/actions/workflows/patch.yml/dispatches",
            json!({
                "workflow_run_id": 9100,
                "run_url": "https://api.github.com/repos/kwe/dai/actions/runs/9100",
                "html_url": "https://github.com/kwe/dai/actions/runs/9100",
            }),
        )
        .with("/repos/kwe/dai/actions/runs/9100", workflow_run(9100, "queued", None))
        .prevent_stray_requests();

    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [dai.id],
            "replace_in_flight": true,
            "kind": "patch",
            "target": "production",
            "git_ref": null,
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    github.assert_sent(|request| {
        request.method() == Method::POST
            && request
                .url()
                .ends_with("/repos/kwe/dai/actions/workflows/patch.yml/dispatches")
            && request.has_header("authorization", "Bearer ghs_test")
            && request.data()["ref"] == "main"
            && request.data()["inputs"]["target"] == "production"
    });
    app.assert_database_has(
        "runs",
        json!({ "app_id": dai.id, "github_run_id": 9100, "number": 88, "status": "queued", "url": "https://github.com/kwe/dai/actions/runs/9100" }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn inputs_a_workflow_does_not_declare_are_left_out(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, repo: "kwe/dai" }).await?;
    let github = client::fake()
        .with("api.github.com/app/installations/7/access_tokens", json!({ "token": "ghs_test" }))
        .with(
            "/repos/kwe/dai/actions/workflows/deploy.yml/dispatches",
            client::sequence()
                .push(client::response().status(422).json(json!({ "message": "Unexpected inputs provided: [\"kind\"]" })))
                .push(json!({ "workflow_run_id": 9100, "run_url": "", "html_url": "https://github.com/kwe/dai/actions/runs/9100" })),
        )
        .with("/repos/kwe/dai/actions/runs/9100", workflow_run(9100, "queued", None))
        .prevent_stray_requests();

    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [dai.id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "staging",
            "git_ref": "main",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    github.assert_sent(|request| {
        let inputs = &request.data()["inputs"];
        request.url().ends_with("/dispatches") && inputs.get("kind").is_none() && inputs["target"] == "staging"
    });
    app.assert_database_has("runs", json!({ "app_id": dai.id, "github_run_id": 9100 }))
        .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_refused_dispatch_tells_the_person_why(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, name: "dai", repo: "kwe/dai" }).await?;
    let _github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/dispatches",
            client::response().status(404).json(json!({ "message": "Not Found" })),
        )
        .prevent_stray_requests();

    let response = app
        .post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [dai.id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "staging",
            "git_ref": "main",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await;

    response.assert_redirect();
    response.assert_session_has(
        "status",
        "GitHub didn't start a run for dai. Check that the workflow exists and has a workflow_dispatch trigger.",
    );
    assert_eq!(Run::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = live)]
async fn replacing_a_run_cancels_it_on_github(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, repo: "kwe/dai" }).await?;
    let running = create!(Run::factory() { app: &dai, github_run_id: 9001, status: RunStatus::Running }).await?;
    let github = client::fake()
        .with("api.github.com/app/installations/7/access_tokens", json!({ "token": "ghs_test" }))
        .with("/repos/kwe/dai/actions/runs/9001/cancel", client::response().status(202))
        .with(
            "/dispatches",
            json!({ "workflow_run_id": 9100, "run_url": "", "html_url": "https://github.com/kwe/dai/actions/runs/9100" }),
        )
        .with("/repos/kwe/dai/actions/runs/9100", workflow_run(9100, "queued", None))
        .prevent_stray_requests();

    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [dai.id],
            "replace_in_flight": true,
            "kind": "redeploy",
            "target": "production",
            "git_ref": null,
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    github.assert_sent(|request| {
        request.method() == Method::POST && request.url().ends_with("/actions/runs/9001/cancel")
    });
    app.assert_database_has("runs", json!({ "id": running.id, "status": "cancelled" }))
        .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn people_who_can_see_an_installation_sign_in_with_github(app: Application) -> laravel::Result<()> {
    let _social = social::fake().with(Provider::GITHUB, social::User::fake("460").name("Kevin"));
    let _github = client::fake()
        .with(
            "api.github.com/user/installations/7/repositories*",
            json!({ "repositories": [{ "id": 101, "permissions": { "push": true } }, { "id": 102, "permissions": { "push": false } }] }),
        )
        .with(
            "api.github.com/user/installations*",
            json!({ "total_count": 1, "installations": [{ "id": 7 }] }),
        )
        .prevent_stray_requests();

    app.get("/auth/github/redirect").await.assert_redirect();
    app.get("/auth/github/callback").await.assert_redirect_to("/");

    let kevin = User::first_where(User::provider_id.eq("460"))
        .await?
        .expect("Kevin signed up");
    assert_eq!(kevin.name, "Kevin");
    assert_eq!(kevin.email, "460@users.noreply.github.com");
    assert_eq!(kevin.repositories(), [101, 102]);
    assert_eq!(kevin.writable_repositories(), [101]);

    Ok(())
}

#[laravel::test(app = live)]
async fn people_who_cannot_see_an_installation_are_turned_away(app: Application) -> laravel::Result<()> {
    let _social = social::fake().with(Provider::GITHUB, social::User::fake("999"));
    let _github = client::fake()
        .with(
            "api.github.com/user/installations*",
            json!({ "total_count": 0, "installations": [] }),
        )
        .prevent_stray_requests();

    let response = app.get("/auth/github/callback").await;

    response.assert_redirect_to("/login");
    response.assert_session_has(
        "status",
        "Your GitHub account can't see any repository the app is installed on.",
    );
    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = live)]
async fn people_see_the_repositories_they_can_see_and_run_the_ones_they_can_push_to(
    app: Application,
) -> laravel::Result<()> {
    let user = watcher().await?;
    create!(App::factory().on_github() { name: "dai", github_id: 101 }).await?;
    let read_only = create!(App::factory().on_github() { name: "docs", github_id: 102 }).await?;
    create!(App::factory().on_github() { name: "theirs", github_id: 103 }).await?;
    let github = client::fake().prevent_stray_requests();

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("apps", 2)
        .equals("apps.0.name", "dai")
        .equals("apps.1.name", "docs");
    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [read_only.id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "staging",
            "git_ref": null,
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    github.assert_nothing_sent();
    assert_eq!(Run::query().count().await?, 0);

    Ok(())
}

fn half_configured() -> Application {
    app::testing::configure()
        .with_envs([
            ("GITHUB_APP_ID", "12345"),
            (
                "GITHUB_APP_PRIVATE_KEY_PATH",
                concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/github-app.pem"),
            ),
        ])
        .create()
}

#[laravel::test(app = half_configured)]
async fn guests_cannot_start_runs_on_github_while_sign_in_is_not_configured(app: Application) -> laravel::Result<()> {
    let dai = App::factory().on_github().create().await?;
    let github = client::fake().prevent_stray_requests();

    app.post("/runs")
        .json(json!({
            "app_ids": [dai.id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "staging",
            "git_ref": null,
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    github.assert_nothing_sent();
    assert_eq!(Run::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = live)]
async fn one_failing_repository_does_not_stop_the_sync(app: Application) -> laravel::Result<()> {
    let _github = client::fake()
        .with(
            "api.github.com/installation/repositories?*",
            json!({ "repositories": [
                { "id": 102, "name": "broken", "full_name": "kwe/broken", "default_branch": "main" },
                { "id": 101, "name": "dai", "full_name": "kwe/dai", "default_branch": "main" },
            ] }),
        )
        .with(
            "/repos/kwe/broken/*",
            client::response()
                .status(403)
                .json(json!({ "message": "Resource not accessible by integration" })),
        )
        .with("/repos/kwe/dai/actions/runs?*", json!({ "workflow_runs": [] }))
        .with("/repos/kwe/dai/*", 404)
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with("api.github.com/app/installations?*", json!([{ "id": 7 }]))
        .prevent_stray_requests();

    app::github::sync().await?;

    app.assert_database_has("apps", json!({ "github_id": 101, "version": "unreleased" }))
        .await;
    app.assert_database_missing("apps", json!({ "github_id": 102 })).await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_rerun_on_github_puts_a_finished_run_back_in_flight(app: Application) -> laravel::Result<()> {
    let dai = create!(App::factory().on_github() { github_id: 101, repo: "kwe/dai" }).await?;
    let earlier = create!(Run::factory().finished() { app: &dai, github_run_id: 9001 }).await?;
    let _github = github_with_runs(json!({ "workflow_runs": [workflow_run(9001, "in_progress", None)] }));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "id": earlier.id, "status": "running", "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_cancelled_run_does_not_clear_a_failure(app: Application) -> laravel::Result<()> {
    let mut cancelled = workflow_run(9002, "completed", Some("cancelled"));
    cancelled["display_title"] = json!("Cancelled by hand");
    let _github =
        github_with_runs(json!({ "workflow_runs": [cancelled, workflow_run(9001, "completed", Some("failure"))] }));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "github_run_id": 9001, "status": "failed", "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_patch_waiting_for_a_reviewer_shows_at_the_approval_gate(app: Application) -> laravel::Result<()> {
    let mut waiting = workflow_run(9001, "waiting", None);
    waiting["path"] = json!(".github/workflows/patch.yml");
    let _github = github_with_runs(json!({ "workflow_runs": [waiting] }));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "github_run_id": 9001, "kind": "patch", "status": "approval", "stage": 4, "requires_approval": true }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn retrying_a_failed_run_reruns_its_failed_jobs_on_github(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let jac = create!(App::factory().on_github() { github_id: 101, repo: "kwe/jac-rs" }).await?;
    let failed = create!(Run::factory() { app: &jac, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/repos/kwe/jac-rs/actions/runs/9001/rerun-failed-jobs",
            client::response().status(201),
        )
        .prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    github.assert_sent(|request| {
        request.method() == Method::POST && request.url().ends_with("/actions/runs/9001/rerun-failed-jobs")
    });
    app.assert_database_has(
        "runs",
        json!({ "id": failed.id, "status": "queued", "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_refused_rerun_says_why_and_offers_a_new_run(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let jac = create!(App::factory().on_github() { name: "jac-rs", github_id: 101, repo: "kwe/jac-rs" }).await?;
    let failed =
        create!(Run::factory() { app: &jac, number: 2, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let _github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/repos/kwe/jac-rs/actions/runs/9001/rerun-failed-jobs",
            client::response()
                .status(403)
                .json(json!({ "message": "Resource not accessible by integration" })),
        )
        .prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            "GitHub won't rerun run #2 on jac-rs: Resource not accessible by integration (403 Forbidden). Start a new run instead.",
        );

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.status", "failed")
        .equals(
            "apps.0.run.rerunRefusal",
            "Resource not accessible by integration (403 Forbidden)",
        );

    Ok(())
}

#[laravel::test(app = live)]
async fn people_who_cannot_push_cannot_retry_runs(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let docs = create!(App::factory().on_github() { github_id: 102 }).await?;
    let failed = create!(Run::factory() { app: &docs, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let github = client::fake().prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    github.assert_nothing_sent();
    app.assert_database_has("runs", json!({ "id": failed.id, "status": "failed" }))
        .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_lost_response_asks_the_person_to_check_github_before_retrying(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let jac = create!(App::factory().on_github() { name: "jac-rs", github_id: 101, repo: "kwe/jac-rs" }).await?;
    let failed =
        create!(Run::factory() { app: &jac, number: 42, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let _github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/repos/kwe/jac-rs/actions/runs/9001/rerun-failed-jobs",
            client::failed_connection(),
        )
        .prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            "Couldn't confirm whether GitHub is rerunning run #42 on jac-rs. Check the run on GitHub before trying again.",
        );

    Ok(())
}

#[laravel::test(app = live)]
async fn a_stale_tab_cannot_rerun_a_run_that_was_superseded(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let jac = create!(App::factory().on_github() { github_id: 101, repo: "kwe/jac-rs" }).await?;
    let old = create!(Run::factory() {
        app: &jac,
        github_run_id: 9001,
        status: RunStatus::Failed,
        finished_at: laravel::now(),
    })
    .await?;
    create!(Run::factory() { app: &jac, github_run_id: 9002, status: RunStatus::Running }).await?;
    let github = client::fake().prevent_stray_requests();

    app.post(format!("/runs/{}/retries", old.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    github.assert_nothing_sent();
    app.assert_database_missing("runs", json!({ "id": old.id, "finished_at": null }))
        .await;
    app.assert_database_has("runs", json!({ "id": old.id, "status": "failed" }))
        .await;

    Ok(())
}

fn failed_attempt(attempt: i64) -> serde_json::Value {
    let mut run = workflow_run(9001, "completed", Some("failure"));
    run["run_attempt"] = json!(attempt);

    json!({ "workflow_runs": [run] })
}

async fn refused_run() -> laravel::Result<Run> {
    let dai = create!(App::factory().on_github() { github_id: 101, name: "dai", repo: "kwe/dai" }).await?;

    create!(Run::factory() {
        app: &dai,
        github_run_id: 9001,
        run_attempt: 1,
        status: RunStatus::Failed,
        rerun_refusal: "Resource not accessible by integration (403 Forbidden)",
    })
    .await
}

#[laravel::test(app = live)]
async fn a_refusal_holds_while_the_failed_attempt_is_unchanged(app: Application) -> laravel::Result<()> {
    let refused = refused_run().await?;
    let _github = github_with_runs(failed_attempt(1));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "id": refused.id, "status": "failed", "rerun_refusal": "Resource not accessible by integration (403 Forbidden)" }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_newer_failed_attempt_can_be_rerun_again(app: Application) -> laravel::Result<()> {
    let refused = refused_run().await?;
    let _github = github_with_runs(failed_attempt(2));

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({ "id": refused.id, "status": "failed", "run_attempt": 2, "rerun_refusal": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_rejected_replacement_keeps_the_failure_on_the_dashboard(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let refused = refused_run().await?;
    let rejected = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with("/actions/runs/9001/cancel", client::response().status(409))
        .with(
            "/dispatches",
            client::response().status(404).json(json!({ "message": "Not Found" })),
        )
        .prevent_stray_requests();

    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids": [refused.app_id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "staging",
            "git_ref": "main",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();
    drop(rejected);

    let _github = github_with_runs(failed_attempt(1));
    app::github::sync().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.id", refused.id)
        .equals("apps.0.run.status", "failed")
        .equals(
            "apps.0.run.rerunRefusal",
            "Resource not accessible by integration (403 Forbidden)",
        );

    Ok(())
}

#[laravel::test(app = live)]
async fn a_long_refusal_is_kept_in_full(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, repo: "kwe/dai" }).await?;
    let failed = create!(Run::factory() { app: &dai, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let message = "x".repeat(300);
    let _github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/actions/runs/9001/rerun-failed-jobs",
            client::response().status(403).json(json!({ "message": message })),
        )
        .prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    app.assert_database_has(
        "runs",
        json!({ "id": failed.id, "rerun_refusal": format!("{message} (403 Forbidden)") }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_rate_limit_is_temporary_and_says_when_to_try_again(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, name: "dai", repo: "kwe/dai" }).await?;
    let failed =
        create!(Run::factory() { app: &dai, number: 7, github_run_id: 9001, status: RunStatus::Failed }).await?;
    let _github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with(
            "/actions/runs/9001/rerun-failed-jobs",
            client::response()
                .status(429)
                .header("retry-after", "120")
                .json(json!({ "message": "API rate limit exceeded" })),
        )
        .prevent_stray_requests();

    app.post(format!("/runs/{}/retries", failed.id))
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            "GitHub is rate limiting Dai, so run #7 on dai wasn't rerun: API rate limit exceeded (429 Too Many Requests). Try again in 2 minutes.",
        );

    app.assert_database_has(
        "runs",
        json!({ "id": failed.id, "status": "failed", "rerun_refusal": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = live)]
async fn a_dependabot_run_is_retried_from_dependabot(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let mut run = workflow_run(9001, "completed", Some("failure"));
    run["path"] = json!("dynamic/dependabot/dependabot-updates");
    run["event"] = json!("dynamic");
    run["actor"] = json!({ "login": "dependabot[bot]" });
    let github = github_with_runs(json!({ "workflow_runs": [run] }));

    app::github::sync().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.managedBy", "dependabot")
        .equals("apps.0.run.workflow", "dependabot-updates")
        .equals("apps.0.run.steps.1.name", "helm upgrade")
        .equals("apps.0.run.steps.1.state", "running");

    let synced = Run::first_where(Run::github_run_id.eq(9001_i64))
        .await?
        .expect("synced run");
    app.post(format!("/runs/{}/retries", synced.id))
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            format!(
                "Dependabot runs run #{} on dai itself, so retry it from Dependabot's page on GitHub.",
                synced.number
            ),
        );

    github.assert_not_sent(|request| request.url().ends_with("/rerun-failed-jobs"));

    Ok(())
}

const DEPENDABOT_LOG: &str = "\
2026-12-09T20:31:14.7600000Z Dependabot encountered '1' error(s) during execution, please check the logs for more details.
2026-12-09T20:31:14.7610000Z +-----------------------------------------------------------------------------+
2026-12-09T20:31:14.7610000Z |                                   Errors                                    |
2026-12-09T20:31:14.7610000Z +------------------------------+----------------------------------------------+
2026-12-09T20:31:14.7610000Z | Type                         | Details                                      |
2026-12-09T20:31:14.7610000Z +------------------------------+----------------------------------------------+
2026-12-09T20:31:14.7610000Z | security_update_not_possible | {                                            |
2026-12-09T20:31:14.7610000Z |                              |   \"dependency-name\": \"rsa\",                  |
2026-12-09T20:31:14.7610000Z |                              |   \"latest-resolvable-version\": \"0.9.10\",     |
2026-12-09T20:31:14.7610000Z |                              |   \"lowest-non-vulnerable-version\": \"0.10.0\", |
2026-12-09T20:31:14.7610000Z |                              |   \"conflicting-dependencies\": []             |
2026-12-09T20:31:14.7610000Z |                              | }                                            |
2026-12-09T20:31:14.7610000Z +------------------------------+----------------------------------------------+
2026-12-09T20:31:14.7700000Z Failure running container";

/// A failed Dependabot security update for rsa, whose job log says why; GitHub sends the log by redirect.
fn github_with_failed_security_update(alerts: impl Into<client::FakeHandler>) -> client::HttpFake {
    github_with_failed_security_update_log(log_redirect(), alerts)
}

fn log_redirect() -> client::FakeResponse {
    client::response()
        .status(302)
        .header("location", "https://logs.example.test/job-77.txt?sig=abc")
}

fn one_alert() -> client::FakeResponse {
    client::response().json(json!([{
        "number": 1,
        "html_url": "https://github.com/kwe/dai/security/dependabot/1",
        "security_advisory": {
            "summary": "Marvin Attack: potential key recovery through timing sidechannels",
            "severity": "medium",
        },
        "security_vulnerability": { "first_patched_version": { "identifier": "0.10.0" } },
    }]))
}

fn forbidden() -> client::FakeResponse {
    client::response()
        .status(403)
        .json(json!({ "message": "Resource not accessible by integration" }))
}

fn github_with_failed_security_update_log(
    log: impl Into<client::FakeHandler>,
    alerts: impl Into<client::FakeHandler>,
) -> client::HttpFake {
    let mut run = workflow_run(9002, "completed", Some("failure"));
    run["path"] = json!("dynamic/dependabot/dependabot-updates");
    run["event"] = json!("dynamic");
    run["display_title"] = json!("cargo in /. for rsa - Update #1774531970");
    run["actor"] = json!({ "login": "dependabot[bot]" });

    github_with_runs(json!({ "workflow_runs": [run] }))
        .with(
            "/repos/kwe/dai/actions/runs/9002/jobs?*",
            json!({ "jobs": [{ "id": 77, "name": "Dependabot", "status": "completed", "conclusion": "failure", "steps": [
                { "name": "Set up job", "status": "completed", "conclusion": "success" },
                { "name": "Run Dependabot", "status": "completed", "conclusion": "failure" },
            ] }] }),
        )
        .with("api.github.com/repos/kwe/dai/actions/jobs/77/logs", log)
        .with(
            "logs.example.test/job-77.txt*",
            client::response().body(DEPENDABOT_LOG),
        )
        .with("/repos/kwe/dai/dependabot/alerts?*", alerts)
}

#[laravel::test(app = live)]
async fn a_failed_dependabot_security_update_says_why_and_shows_its_alert(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let github = github_with_failed_security_update(one_alert());

    app::github::sync().await?;

    app.assert_database_has(
        "runs",
        json!({
            "github_run_id": 9002,
            "note": "Dependabot can't update rsa past 0.9.10; the fix is in 0.10.0",
        }),
    )
    .await;
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.dependabot.package", "rsa")
        .equals("apps.0.run.dependabot.latestResolvableVersion", "0.9.10")
        .equals("apps.0.run.dependabot.lowestFixedVersion", "0.10.0")
        .equals("apps.0.run.dependabot.alerts.0.severity", "medium")
        .equals("apps.0.run.dependabot.alerts.0.fixedIn", "0.10.0")
        .equals(
            "apps.0.run.dependabot.alerts.0.url",
            "https://github.com/kwe/dai/security/dependabot/1",
        );
    github
        .assert_sent(|request| request.url().contains("/dependabot/alerts?") && request.url().contains("package=rsa"));
    github.assert_not_sent(|request| {
        request.url().starts_with("https://logs.example.test") && request.header("authorization").is_some()
    });

    Ok(())
}

#[laravel::test(app = live)]
async fn without_the_alerts_permission_the_reason_still_shows(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let _github = github_with_failed_security_update(forbidden());

    app::github::sync().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(
            "apps.0.run.note",
            "Dependabot can't update rsa past 0.9.10; the fix is in 0.10.0",
        )
        .equals("apps.0.run.dependabot.alerts", serde_json::Value::Null);

    Ok(())
}

#[laravel::test(app = live)]
async fn a_dependabot_log_is_read_once_per_attempt(_app: Application) -> laravel::Result<()> {
    let github = github_with_failed_security_update(client::response().json(json!([])));

    app::github::sync().await?;
    app::github::sync().await?;

    let reads = github
        .sent()
        .into_iter()
        .filter(|request| request.url().ends_with("/actions/jobs/77/logs"))
        .count();
    assert_eq!(reads, 1);

    Ok(())
}

#[laravel::test(app = live)]
async fn a_log_that_could_not_be_read_is_read_on_the_next_sync(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let _github = github_with_failed_security_update_log(
        client::sequence()
            .push(client::response().status(500).body("unavailable"))
            .push(log_redirect()),
        one_alert(),
    );

    app::github::sync().await?;
    app::github::sync().await?;

    app.get("/").acting_as(&user).await.assert_inertia().equals(
        "apps.0.run.note",
        "Dependabot can't update rsa past 0.9.10; the fix is in 0.10.0",
    );

    Ok(())
}

#[laravel::test(app = live)]
async fn alerts_show_once_the_app_may_read_them(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let _github = github_with_failed_security_update(client::sequence().push(forbidden()).push(one_alert()));

    app::github::sync().await?;
    app::github::sync().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.dependabot.alerts.0.number", 1);

    Ok(())
}

#[laravel::test(app = live)]
async fn an_alert_that_is_no_longer_open_is_dropped(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    let _github = github_with_failed_security_update(
        client::sequence()
            .push(one_alert())
            .push(client::response().json(json!([]))),
    );

    app::github::sync().await?;
    app::github::sync().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.run.dependabot.alerts", json!([]));

    Ok(())
}
