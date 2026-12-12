use app::models::{App, Run, RunStatus, User};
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
            ("GITHUB_WEBHOOK_SECRET", "webhook-test"),
            ("DAI_HEALTH_SECRET", "health-test"),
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

fn workflow() -> serde_json::Value {
    use base64::{Engine, engine::general_purpose::STANDARD};
    json!({"encoding": "base64","content": STANDARD.encode(
        "on:\n  workflow_dispatch:\n    inputs:\n      kind: {}\n      target: {}\n      auto_merge: {}\n      requires_approval: {}\n      deployment_sha: {}"
    )})
}

fn github_with_runs(runs: serde_json::Value) -> client::HttpFake {
    client::fake()
        .with("/contents/.github/dai.yml?*", 404)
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
            "/repos/kwe/dai/commits/*",
            json!({"sha":"ec48c90aa1b2c3d4e5f60718293a4b5c6d7e8f90"}),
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
            "finished_at": null,
        }),
    )
    .await;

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
        .with("/contents/.github/dai.yml?*", 404)
        .with("/contents/.github/workflows/*", workflow())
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
async fn missing_approval_input_preserves_the_existing_run(app: Application) -> laravel::Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let user = watcher().await?;
    let dai = create!(App::factory().on_github() { github_id: 101, repo: "kwe/dai" }).await?;
    let running = create!(Run::factory() { app: &dai, github_run_id: 9001 }).await?;
    let github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({ "token": "ghs_test" }),
        )
        .with("/contents/.github/dai.yml?*", 404)
        .with(
            "/contents/.github/workflows/*",
            json!({"encoding":"base64","content": STANDARD.encode(
              "on: {workflow_dispatch: {inputs: {kind: {}, target: {}, auto_merge: {}}}}"
            )}),
        )
        .prevent_stray_requests();

    app.post("/runs")
        .acting_as(&user)
        .json(json!({
            "app_ids":[dai.id],"replace_in_flight":true,"replace_run_id":running.id,
            "kind":"deploy","target":"staging","git_ref":"main","auto_retry":false,
            "auto_merge":false,"requires_approval":true
        }))
        .await
        .assert_redirect();
    github.assert_sent(|request| request.url().contains("/contents/"));
    github.assert_not_sent(|request| request.url().ends_with("/dispatches") || request.url().ends_with("/cancel"));
    app.assert_database_has("runs", json!({"id":running.id,"status":"running"}))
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
        .with("/contents/.github/dai.yml?*", 404)
        .with("/contents/.github/workflows/*", workflow())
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
        "Could not confirm dispatch for dai. Check GitHub runs, workflow inputs and production revision before retrying.",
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
        .with("/repos/kwe/dai/deployments?*",json!([{"id":2,"sha":dai.sha,"created_at":"2026-12-11T09:00:00Z"}]))
        .with("/repos/kwe/dai/deployments/2/statuses?*",json!([{"state":"success"}]))
        .with("/repos/kwe/dai/actions/runs/9001/cancel", client::response().status(202))
        .with("/contents/.github/dai.yml?*",404)
        .with("/contents/.github/workflows/*", workflow())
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
            "replace_run_id": running.id,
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
    github.assert_sent(|r| r.url().ends_with("/dispatches") && r.data()["inputs"]["deployment_sha"] == dai.sha);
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
        .equals("apps.1.name", "docs")
        .equals("apps.0.canRun", true)
        .equals("apps.1.canRun", false);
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
            ("GITHUB_WEBHOOK_SECRET", "webhook-test"),
            ("DAI_HEALTH_SECRET", "health-test"),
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
async fn a_new_release_does_not_change_production(_app: Application) -> laravel::Result<()> {
    let _github = client::fake()
        .with("/repos/kwe/dai/releases/latest", json!({"tag_name":"v2"}))
        .with("/repos/kwe/dai/commits/*", json!({"sha":"new"}))
        .prevent_stray_requests();
    assert_eq!(app::github::matching_release("token", "kwe/dai", "old").await?, None);
    Ok(())
}

#[laravel::test(app = live)]
async fn rollback_only_follows_a_previous_success(_app: Application) -> laravel::Result<()> {
    let _github = client::fake()
        .with(
            "/repos/kwe/dai/deployments?*",
            json!([
                {"id":9,"sha":"newer","created_at":"2026-12-12T10:00:00Z"},
                {"id":8,"sha":"current","created_at":"2026-12-12T09:00:00Z"},
                {"id":7,"sha":"bad","created_at":"2026-12-12T08:00:00Z"},
                {"id":6,"sha":"good","created_at":"2026-12-12T07:00:00Z"}
            ]),
        )
        .with("/deployments/7/statuses?*", json!([{"state":"failure"}]))
        .with(
            "/deployments/6/statuses?*",
            json!([{"state":"inactive"},{"state":"success"}]),
        )
        .prevent_stray_requests();
    let previous = app::github::previous_deployment("token", "kwe/dai", "production", "current").await?;
    assert_eq!(previous.as_deref(), Some("good"));
    Ok(())
}

#[laravel::test(app = live)]
async fn failed_canary_blocks_remaining_targets_and_records_the_actor(app: Application) -> laravel::Result<()> {
    use laravel::model::update;
    let user=create!(User::factory(){repository_ids:Json(vec![101_i64,102]),writable_repository_ids:Json(vec![101_i64,102])}).await?;
    let first = create!(App::factory().on_github(){github_id:101,repo:"kwe/dai"}).await?;
    let second = create!(App::factory().on_github(){github_id:102,repo:"kwe/second"}).await?;
    let github = client::fake()
        .with(
            "api.github.com/app/installations/7/access_tokens",
            json!({"token":"test"}),
        )
        .with("/contents/.github/dai.yml?*", 404)
        .with("/contents/.github/workflows/*", workflow())
        .with(
            "/repos/kwe/dai/actions/workflows/deploy.yml/dispatches",
            json!({"workflow_run_id":9100,"html_url":"https://github.com/kwe/dai/actions/runs/9100"}),
        )
        .with("/repos/kwe/dai/actions/runs/9100", workflow_run(9100, "queued", None))
        .prevent_stray_requests();
    app.post("/runs")
        .acting_as(&user)
        .json(json!({
          "app_ids":[first.id,second.id],"kind":"deploy","target":"production","replace_in_flight":false,
          "auto_retry":false,"auto_merge":false,"requires_approval":true,"canary":1,"concurrency":2
        }))
        .await
        .assert_redirect();
    github.assert_nothing_sent();
    app::actions::rollouts::advance().await?;
    let mut run = Run::first_where(Run::github_run_id.eq(9100)).await?.unwrap();
    assert_eq!(run.app_id, first.id);
    app::actions::rollouts::advance().await?;
    update!(run {
        status: RunStatus::Failed
    })
    .await?;
    app::actions::rollouts::advance().await?;
    github.assert_not_sent(|r| r.url().contains("kwe/second"));
    app.assert_database_has("rollouts", json!({"state":"stopped","operator_id":user.id}))
        .await;
    app.assert_database_has(
        "dispatches",
        json!({"repo":"kwe/dai","actor":format!("{} (#{})",user.name,user.id),"state":"accepted","run_id":9100}),
    )
    .await;
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("audit.0.repo", "kwe/dai")
        .equals("batches.0.state", "stopped");
    Ok(())
}

fn signature(key: &str, body: &str) -> String {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(body.as_bytes());
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

#[laravel::test(app = live)]
async fn verifies_and_deduplicates_deliveries(app: Application) {
    let queue = laravel::queue::fake();
    let payload = r#"{"repository":{"id":101,"name":"dai"},"installation":{"id":7}}"#;
    app.post("/api/github/webhook")
        .header("content-type", "application/json")
        .body(payload)
        .await
        .assert_status(401);
    for _ in 0..2 {
        app.post("/api/github/webhook")
            .header("content-type", "application/json")
            .header("x-github-event", "workflow_run")
            .header("x-github-delivery", "test-delivery")
            .header("x-hub-signature-256", signature("webhook-test", payload))
            .body(payload)
            .await
            .assert_ok();
    }
    queue.assert_pushed_times::<app::github::RefreshRepository>(1);
}

#[laravel::test(app = live)]
async fn health_requires_its_own_secret_and_fresh_data(app: Application) -> laravel::Result<()> {
    let user = watcher().await?;
    create!(App::factory().on_github(){github_id:101,repo:"kwe/dai"}).await?;
    let now = laravel::now().timestamp().as_second();
    for (secret, time, expected) in [
        ("webhook-test", now, 401),
        ("health-test", now - 600, 422),
        ("health-test", now, 200),
    ] {
        let payload=json!({"repo":"kwe/dai","observed":time,"check":true,"alarms":[{"name":"cpu","state":"ALARM"}],"metrics":[{"name":"CPU","value":42.1,"unit":"Percent"}]}).to_string();
        app.post("/api/health/readings")
            .header("content-type", "application/json")
            .header("x-hub-signature-256", signature(secret, &payload))
            .body(payload)
            .await
            .assert_status(expected);
    }
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("apps.0.health.alarms.0.state", "ALARM");
    Ok(())
}
