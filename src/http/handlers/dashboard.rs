use laravel::auth::Auth;
use laravel::cache;
use laravel::inertia::{self, Page};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::github;
use crate::models::{App, DependabotUpdate, Run, RunKind, RunStatus, RunStep, User};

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

pub async fn show(session: Session, auth: Auth<User>) -> laravel::Result<Page> {
    let design = session.get(DESIGN_SESSION_KEY).unwrap_or_default();

    render(design, auth.user().await?.as_ref()).await
}

pub async fn render(design: Design, user: Option<&User>) -> laravel::Result<Page> {
    let live = github::is_live();
    let apps = App::query()
        .filter(App::visible_to(user))
        .with(App::active_run)
        .with_max(App::runs, Run::number)
        .order_by(App::name)
        .get()
        .await?;

    Ok(inertia::render(
        design.component(),
        DashboardProps {
            organization: organization(live, &apps),
            now: laravel::now().into(),
            synced_at: synced_at(live).await?,
            apps: apps.iter().map(FleetApp::from).collect(),
            design,
            designs: DesignOption::all(),
        },
    ))
}

fn organization(live: bool, apps: &[App]) -> String {
    if !live {
        return "olympus-corp".to_owned();
    }

    let mut owners: Vec<&str> = apps
        .iter()
        .filter_map(|app| app.repo.split_once('/'))
        .map(|(owner, _)| owner)
        .collect();
    owners.sort_unstable();
    owners.dedup();

    if owners.is_empty() {
        "github".to_owned()
    } else {
        owners.join(", ")
    }
}

async fn synced_at(live: bool) -> laravel::Result<Option<Timestamp>> {
    if !live {
        return Ok(Some(laravel::now().minus(12.seconds()).into()));
    }

    cache::get(github::SYNCED_AT_KEY).await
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
    organization: String,
    now: Timestamp,
    synced_at: Option<Timestamp>,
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
    default_branch: String,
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
    url: Option<String>,
    job: Option<String>,
    step_name: Option<String>,
    /// Why GitHub won't rerun this run's failed jobs, once it has said so.
    rerun_refusal: Option<String>,
    managed_by: Option<String>,
    workflow: Option<String>,
    steps: Vec<RunStep>,
    dependabot: Option<DependabotUpdate>,
}

impl From<&App> for FleetApp {
    fn from(app: &App) -> Self {
        FleetApp {
            id: app.id,
            name: app.name.clone(),
            repo: app.repo.clone(),
            default_branch: app.branch().to_owned(),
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
            url: run.url.clone(),
            job: run.job.clone(),
            step_name: run.step_name.clone(),
            rerun_refusal: run.rerun_refusal.clone(),
            managed_by: run.managed_by.clone(),
            workflow: run.workflow.clone(),
            steps: run.steps.as_ref().map(|steps| steps.to_vec()).unwrap_or_default(),
            dependabot: run.dependabot.as_deref().cloned(),
        }
    }
}
