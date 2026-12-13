use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::App;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Patch,
    Deploy,
    Redeploy,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Running,
    Approval,
    Failed,
    Succeeded,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunTarget {
    PullRequest,
    Staging,
    Production,
}

/// Where one step of a GitHub job got to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Passed,
    Failed,
    Running,
    Pending,
    Skipped,
}

/// A step of the GitHub job a run is on, as GitHub reported it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunStep {
    pub name: String,
    pub state: StepState,
}

/// Why Dependabot couldn't finish a security update, and the open alerts it was for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependabotUpdate {
    pub package: String,
    /// The run attempt this was read for; a rerun gets read again.
    pub run_attempt: i64,
    /// Whether the job log was read for this attempt; a read that failed is tried again on the next sync.
    #[serde(default)]
    pub log_read: bool,
    /// Dependabot's error type, like `security_update_not_possible`.
    pub error: Option<String>,
    pub latest_resolvable_version: Option<String>,
    pub lowest_fixed_version: Option<String>,
    /// `None` when the GitHub App may not read Dependabot alerts.
    pub alerts: Option<Vec<AlertSummary>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertSummary {
    pub number: i64,
    pub severity: String,
    pub summary: String,
    pub fixed_in: Option<String>,
    pub url: String,
}

/// The pipeline every app runs through, in order: patch, build, test, staging, approval, production.
pub mod stage {
    pub const PATCH: i16 = 0;
    pub const BUILD: i16 = 1;
    pub const TEST: i16 = 2;
    pub const STAGING: i16 = 3;
    pub const APPROVAL: i16 = 4;
    pub const PRODUCTION: i16 = 5;

    /// How many steps the dashboard draws for each stage, in order...
    pub const STEPS: [i16; 6] = [5, 6, 5, 4, 1, 5];
}

#[model]
pub struct Run {
    pub id: i64,
    pub app_id: i64,
    pub number: i64,
    pub kind: RunKind,
    pub status: RunStatus,
    pub target: RunTarget,
    pub git_ref: String,
    pub stage: i16,
    pub step: i16,
    pub from_version: String,
    pub to_version: String,
    pub reason: String,
    pub note: String,
    pub auto_retry: bool,
    pub auto_merge: bool,
    pub requires_approval: bool,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub github_run_id: Option<i64>,
    pub url: Option<String>,
    pub job: Option<String>,
    pub step_name: Option<String>,
    pub rerun_refusal: Option<String>,
    pub run_attempt: Option<i64>,
    /// A GitHub service that runs this workflow itself, like `dependabot`; Dai can't rerun those.
    pub managed_by: Option<String>,
    /// The workflow file the run comes from, like `deploy.yml` or Dependabot's `dependabot-updates`.
    pub workflow: Option<String>,
    /// The steps of the job the run is on.
    pub steps: Option<Json<Vec<RunStep>>>,
    /// What Dependabot said about a failed security update, for runs it manages.
    pub dependabot: Option<Json<DependabotUpdate>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub app: BelongsTo<App>,
}

impl Run {
    pub fn is_active(&self) -> bool {
        self.finished_at.is_none()
    }

    /// The stage a run of this kind is dispatched at; the stages before it never run...
    pub fn first_stage(kind: RunKind, requires_approval: bool) -> i16 {
        match kind {
            RunKind::Patch => stage::PATCH,
            RunKind::Deploy => stage::BUILD,
            RunKind::Redeploy if requires_approval => stage::APPROVAL,
            RunKind::Redeploy => stage::PRODUCTION,
        }
    }
}

#[factory(Run)]
pub struct RunFactory;

impl RunFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Run> {
        create!(Run {
            app: App::factory(),
            number: fake.number(1000..=9999),
            kind: RunKind::Patch,
            status: RunStatus::Running,
            target: RunTarget::Production,
            git_ref: "main",
            stage: stage::BUILD,
            step: 2,
            from_version: "1.4.2",
            to_version: "1.4.3",
            reason: "Dependency bump flagged by the nightly scan",
            note: "Watching the build",
            auto_retry: true,
            auto_merge: false,
            requires_approval: true,
            started_at: laravel::now(),
            finished_at: None::<Timestamp>,
        })
    }

    pub fn finished(self) -> Self {
        self.state(|run, _| run.status(RunStatus::Succeeded).finished_at(laravel::now()))
    }
}
