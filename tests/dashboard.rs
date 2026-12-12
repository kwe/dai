use app::models::{App, Run, RunStatus};
use app::seeders;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_dashboard_shows_the_table_design_by_default(app: Application) -> laravel::Result<()> {
    let hermes = create!(App::factory() { name: "Hermes" }).await?;
    let run = create!(Run::factory() { app: &hermes, status: RunStatus::Failed }).await?;
    create!(App::factory() { name: "Iris" }).await?;

    app.get("/")
        .await
        .assert_inertia()
        .component("Dashboards/Table")
        .equals("design", "table")
        .has_count("designs", 4)
        .has_count("apps", 2)
        .first("apps", |app| {
            app.equals("name", "Hermes")
                .equals("run.id", run.id)
                .equals("run.status", "failed")
                .equals("run.firstStage", 0)
                .equals("lastRunNumber", run.number)
                .etc()
        });

    Ok(())
}

#[laravel::test]
async fn live_apps_have_no_run_in_flight(app: Application) -> laravel::Result<()> {
    let athena = App::factory().create().await?;
    create!(Run::factory().finished() { app: &athena }).await?;

    app.get("/").await.assert_inertia().equals("apps.0.run", json!(null));

    Ok(())
}

#[laravel::test]
async fn choosing_a_design_renders_it_and_remembers_it(app: Application) {
    let chosen = app.get("/designs/orbit").await;
    chosen
        .assert_inertia()
        .component("Dashboards/Orbit")
        .equals("design", "orbit");
    chosen.assert_session_has("dashboard.design", "orbit");

    app.get("/")
        .with_session(json!({ "dashboard": { "design": "overview" } }))
        .await
        .assert_inertia()
        .component("Dashboards/Overview");
}

#[laravel::test]
async fn every_design_renders(app: Application) {
    for (design, component) in [
        ("table", "Dashboards/Table"),
        ("board", "Dashboards/Board"),
        ("orbit", "Dashboards/Orbit"),
        ("overview", "Dashboards/Overview"),
    ] {
        app.get(format!("/designs/{design}"))
            .await
            .assert_inertia()
            .component(component);
    }
}

#[laravel::test]
async fn unknown_designs_are_not_found(app: Application) {
    app.get("/designs/spreadsheet").await.assert_not_found();
}

#[laravel::test]
async fn the_demo_fleet_seeds_fifty_apps_with_twenty_one_in_flight(app: Application) -> laravel::Result<()> {
    app.seed(seeders::fleet).await;

    assert_eq!(App::query().count().await?, 50);
    assert_eq!(Run::query().filter(Run::finished_at.is_null()).count().await?, 21);

    Ok(())
}
