use laravel::inertia::{self, Page};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{App, Run, RunKind, RunStatus};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    #[default]
    Table,
    Board,
    Orbit,
    Overview,
}

pub const DESIGN_SESSION_KEY: &str = "dashboard.design";

pub async fn show(session: Session) -> laravel::Result<Page> {
    let design = session.get(DESIGN_SESSION_KEY).unwrap_or_default();

    render(design).await
}

pub async fn render(design: Design) -> laravel::Result<Page> {
    let apps = App::query()
        .with(App::active_run)
        .with_max(App::runs, Run::number)
        .order_by(App::name)
        .get()
        .await?;

    Ok(inertia::render(
        design.component(),
        DashboardProps {
            organization: "olympus-corp",
            now: laravel::now().into(),
            synced_at: laravel::now().minus(12.seconds()).into(),
            apps: apps.iter().map(FleetApp::from).collect(),
            design,
            designs: DesignOption::all(),
        },
    ))
}

impl Design {
    fn component(self) -> &'static str {
        match self {
            Design::Table => "Dashboards/Table",
            Design::Board => "Dashboards/Board",
            Design::Orbit => "Dashboards/Orbit",
            Design::Overview => "Dashboards/Overview",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DashboardProps {
    organization: &'static str,
    now: Timestamp,
    synced_at: Timestamp,
    apps: Vec<FleetApp>,
    design: Design,
    designs: [DesignOption; 4],
}

#[derive(Serialize)]
struct DesignOption {
    id: Design,
    name: &'static str,
    description: &'static str,
}

impl DesignOption {
    fn all() -> [DesignOption; 4] {
        [
            DesignOption {
                id: Design::Table,
                name: "Table",
                description: "Every app in one table, with the agent's notes and a start-run panel",
            },
            DesignOption {
                id: Design::Board,
                name: "Board",
                description: "Apps as cards in a column per pipeline stage",
            },
            DesignOption {
                id: Design::Orbit,
                name: "Orbit",
                description: "A dark map where runs move inward ring by ring",
            },
            DesignOption {
                id: Design::Overview,
                name: "Overview",
                description: "A calm light overview of what is waiting on you",
            },
        ]
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FleetApp {
    id: i64,
    name: String,
    repo: String,
    sha: String,
    version: String,
    deployed_at: Timestamp,
    last_run_number: i64,
    run: Option<FleetRun>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FleetRun {
    id: i64,
    number: i64,
    kind: RunKind,
    status: RunStatus,
    stage: i16,
    first_stage: i16,
    requires_approval: bool,
    step: i16,
    from_version: String,
    to_version: String,
    reason: String,
    note: String,
    started_at: Timestamp,
}

impl From<&App> for FleetApp {
    fn from(app: &App) -> Self {
        FleetApp {
            id: app.id,
            name: app.name.clone(),
            repo: app.repo.clone(),
            sha: app.sha.clone(),
            version: app.version.clone(),
            deployed_at: app.deployed_at,
            last_run_number: app.runs.max(Run::number).unwrap_or_default(),
            run: app.active_run.as_ref().map(FleetRun::from),
        }
    }
}

impl From<&Run> for FleetRun {
    fn from(run: &Run) -> Self {
        FleetRun {
            id: run.id,
            number: run.number,
            kind: run.kind,
            status: run.status,
            stage: run.stage,
            first_stage: Run::first_stage(run.kind, run.requires_approval),
            requires_approval: run.requires_approval,
            step: run.step,
            from_version: run.from_version.clone(),
            to_version: run.to_version.clone(),
            reason: run.reason.clone(),
            note: run.note.clone(),
            started_at: run.started_at,
        }
    }
}
