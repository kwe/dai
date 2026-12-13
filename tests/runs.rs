use app::models::{App, Run, RunStatus};
use laravel::model::create;
use laravel::testing::prelude::*;

fn start(app_ids: &[i64], kind: &str) -> serde_json::Value {
    json!({
        "app_ids": app_ids,
        "replace_in_flight": app_ids.len() == 1,
        "kind": kind,
        "target": "production",
        "git_ref": null,
        "auto_retry": true,
        "auto_merge": false,
        "requires_approval": true,
    })
}

#[laravel::test]
async fn patching_a_live_app_queues_a_patch_run(app: Application) -> laravel::Result<()> {
    let atlas = create!(App::factory() { version: "2.18.6" }).await?;
    create!(Run::factory().finished() { app: &atlas, number: 4855 }).await?;

    app.post("/runs")
        .json(start(&[atlas.id], "patch"))
        .await
        .assert_redirect();

    app.assert_database_has(
        "runs",
        json!({
            "app_id": atlas.id,
            "number": 4856,
            "kind": "patch",
            "status": "queued",
            "stage": 0,
            "from_version": "2.18.6",
            "to_version": "2.18.7",
            "git_ref": "main",
            "finished_at": null,
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn starting_a_run_for_one_busy_app_cancels_its_run_in_flight(app: Application) -> laravel::Result<()> {
    let hephaestus = App::factory().create().await?;
    let failed = create!(Run::factory() { app: &hephaestus, status: RunStatus::Failed }).await?;

    app.post("/runs")
        .json(start(&[hephaestus.id], "redeploy"))
        .await
        .assert_redirect();

    app.assert_database_has("runs", json!({ "id": failed.id, "status": "cancelled" }))
        .await;
    app.assert_database_has(
        "runs",
        json!({ "app_id": hephaestus.id, "kind": "redeploy", "status": "queued", "stage": 4, "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn patching_several_apps_skips_the_ones_with_a_run_in_flight(app: Application) -> laravel::Result<()> {
    let atlas = App::factory().create().await?;
    let cronus = App::factory().create().await?;
    let zeus = App::factory().create().await?;
    let approval = create!(Run::factory() { app: &zeus, status: RunStatus::Approval }).await?;

    app.post("/runs")
        .json(start(&[atlas.id, cronus.id, zeus.id], "patch"))
        .await
        .assert_redirect();

    assert_eq!(Run::query().filter(Run::status.eq(RunStatus::Queued)).count().await?, 2);
    app.assert_database_has(
        "runs",
        json!({ "id": approval.id, "status": "approval", "finished_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deploying_main_targets_the_head_commit(app: Application) -> laravel::Result<()> {
    let athena = create!(App::factory() { sha: "ec48c90" }).await?;

    app.post("/runs")
        .json(json!({
            "app_ids": [athena.id],
            "replace_in_flight": true,
            "kind": "deploy",
            "target": "pull_request",
            "git_ref": "main",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    app.assert_database_has(
        "runs",
        json!({ "app_id": athena.id, "stage": 1, "target": "staging", "to_version": "main@ec48c90" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn starting_runs_needs_apps_and_a_known_kind(app: Application) {
    app.post("/runs")
        .json(json!({
            "app_ids": [],
            "replace_in_flight": false,
            "kind": "rollback",
            "target": "production",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["app_ids", "kind"]);
}

#[laravel::test]
async fn a_batch_of_one_busy_app_leaves_its_run_alone(app: Application) -> laravel::Result<()> {
    let zeus = App::factory().create().await?;
    let approval = create!(Run::factory() { app: &zeus, status: RunStatus::Approval }).await?;

    app.post("/runs")
        .json(json!({
            "app_ids": [zeus.id],
            "replace_in_flight": false,
            "kind": "patch",
            "target": "production",
            "auto_retry": true,
            "auto_merge": false,
            "requires_approval": true,
        }))
        .await
        .assert_redirect();

    app.assert_database_has(
        "runs",
        json!({ "id": approval.id, "status": "approval", "finished_at": null }),
    )
    .await;
    assert_eq!(Run::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn starting_runs_rejects_apps_that_do_not_exist(app: Application) -> laravel::Result<()> {
    let atlas = App::factory().create().await?;

    app.post("/runs")
        .json(start(&[atlas.id, atlas.id + 1000], "patch"))
        .await
        .assert_unprocessable()
        .assert_invalid(&["app_ids.1"])
        .assert_valid(&["app_ids.0"]);

    assert_eq!(Run::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn retrying_a_failed_run_queues_it_from_the_start(app: Application) -> laravel::Result<()> {
    let hephaestus = App::factory().create().await?;
    let failed = create!(Run::factory() {
        app: &hephaestus,
        status: RunStatus::Failed,
        step: 4,
        step_name: "Docker build",
    })
    .await?;

    app.post(format!("/runs/{}/retries", failed.id))
        .await
        .assert_redirect()
        .assert_session_has(
            "status",
            format!(
                "Rerunning the failed jobs of run #{} on {}.",
                failed.number, hephaestus.name
            ),
        );

    app.get("/")
        .await
        .assert_inertia()
        .equals("apps.0.run.status", "queued")
        .equals("apps.0.run.step", 0)
        .equals("apps.0.run.stepName", serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn only_a_failed_run_can_be_retried(app: Application) -> laravel::Result<()> {
    let atlas = App::factory().create().await?;
    let running = create!(Run::factory() { app: &atlas, status: RunStatus::Running }).await?;

    app.post(format!("/runs/{}/retries", running.id))
        .await
        .assert_redirect();

    app.assert_database_has("runs", json!({ "id": running.id, "status": "running" }))
        .await;

    Ok(())
}
