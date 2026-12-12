use laravel::db::seeder;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp};

use crate::models::{App, Run, RunKind, RunStatus, RunTarget, stage};

const NAMES: [&str; 50] = [
    "Zeus",
    "Hera",
    "Poseidon",
    "Demeter",
    "Athena",
    "Apollo",
    "Artemis",
    "Ares",
    "Aphrodite",
    "Hephaestus",
    "Hermes",
    "Dionysus",
    "Hades",
    "Persephone",
    "Hestia",
    "Eros",
    "Nike",
    "Iris",
    "Hecate",
    "Helios",
    "Selene",
    "Eos",
    "Atlas",
    "Prometheus",
    "Epimetheus",
    "Cronus",
    "Rhea",
    "Gaia",
    "Uranus",
    "Hyperion",
    "Themis",
    "Mnemosyne",
    "Oceanus",
    "Tethys",
    "Pan",
    "Morpheus",
    "Hypnos",
    "Thanatos",
    "Nemesis",
    "Tyche",
    "Achilles",
    "Odysseus",
    "Heracles",
    "Perseus",
    "Theseus",
    "Jason",
    "Orpheus",
    "Medusa",
    "Pegasus",
    "Icarus",
];

const BASE_IMAGE: &str = "Base image bump, node 22.11 to 22.12";
const NIGHTLY_SCAN: &str = "Dependency bump flagged by the nightly scan";
const RELEASE_PR: &str = "Release PR merged by the team";

struct InFlight {
    name: &'static str,
    stage: i16,
    status: RunStatus,
    step: i16,
    from: &'static str,
    to: &'static str,
    reason: &'static str,
    note: &'static str,
    minutes_ago: i64,
}

#[rustfmt::skip]
const IN_FLIGHT: [InFlight; 21] = [
    InFlight { name: "Hermes", stage: 0, status: RunStatus::Running, step: 3, from: "4.12.0", to: "4.12.1", reason: BASE_IMAGE, note: "Applying the patch, unit tests next", minutes_ago: 2 },
    InFlight { name: "Iris", stage: 0, status: RunStatus::Running, step: 4, from: "2.8.3", to: "2.8.4", reason: NIGHTLY_SCAN, note: "Unit tests running on the patched branch", minutes_ago: 5 },
    InFlight { name: "Tyche", stage: 0, status: RunStatus::Queued, step: 0, from: "1.19.0", to: "1.19.1", reason: BASE_IMAGE, note: "Queued behind Hermes on the same runner group", minutes_ago: 6 },
    InFlight { name: "Pan", stage: 0, status: RunStatus::Queued, step: 0, from: "0.9.7", to: "0.9.8", reason: NIGHTLY_SCAN, note: "Waiting for a free runner", minutes_ago: 8 },
    InFlight { name: "Athena", stage: 1, status: RunStatus::Running, step: 4, from: "7.3.1", to: "7.4.0", reason: RELEASE_PR, note: "Watching the build, will start CI when the image lands", minutes_ago: 3 },
    InFlight { name: "Apollo", stage: 1, status: RunStatus::Running, step: 5, from: "3.21.4", to: "3.21.5", reason: BASE_IMAGE, note: "Image pushing, CI is next", minutes_ago: 4 },
    InFlight { name: "Hephaestus", stage: 1, status: RunStatus::Failed, step: 4, from: "5.0.2", to: "5.0.3", reason: NIGHTLY_SCAN, note: "Build failed twice on the same layer. Retries paused, issue opened for the team", minutes_ago: 11 },
    InFlight { name: "Nike", stage: 1, status: RunStatus::Queued, step: 0, from: "2.2.0", to: "2.2.1", reason: BASE_IMAGE, note: "Waiting for a free runner", minutes_ago: 7 },
    InFlight { name: "Artemis", stage: 2, status: RunStatus::Running, step: 4, from: "6.1.9", to: "6.1.10", reason: NIGHTLY_SCAN, note: "Integration tests running, nothing to do yet", minutes_ago: 6 },
    InFlight { name: "Orpheus", stage: 2, status: RunStatus::Running, step: 3, from: "1.4.2", to: "1.5.0", reason: RELEASE_PR, note: "Migrations applying to the test database", minutes_ago: 2 },
    InFlight { name: "Ares", stage: 2, status: RunStatus::Failed, step: 4, from: "9.0.4", to: "9.0.5", reason: NIGHTLY_SCAN, note: "Two integration tests fail after the bump. Re-running once before reverting", minutes_ago: 9 },
    InFlight { name: "Eos", stage: 2, status: RunStatus::Queued, step: 0, from: "3.3.3", to: "3.3.4", reason: BASE_IMAGE, note: "Queued behind Artemis, shared test database", minutes_ago: 5 },
    InFlight { name: "Poseidon", stage: 3, status: RunStatus::Running, step: 3, from: "8.7.0", to: "8.7.1", reason: BASE_IMAGE, note: "Waiting for the staging rollout to settle", minutes_ago: 3 },
    InFlight { name: "Medusa", stage: 3, status: RunStatus::Failed, step: 4, from: "2.4.0", to: "2.4.1", reason: NIGHTLY_SCAN, note: "Smoke test failed on /health. Staging rolled back to 2.4.0", minutes_ago: 14 },
    InFlight { name: "Hypnos", stage: 3, status: RunStatus::Queued, step: 0, from: "1.0.8", to: "1.0.9", reason: BASE_IMAGE, note: "Staging slot busy with Poseidon", minutes_ago: 4 },
    InFlight { name: "Zeus", stage: 4, status: RunStatus::Approval, step: 1, from: "12.4.0", to: "12.5.0", reason: RELEASE_PR, note: "Asked platform on-call to approve. Next nudge at 1h", minutes_ago: 42 },
    InFlight { name: "Hera", stage: 4, status: RunStatus::Approval, step: 1, from: "5.9.2", to: "5.9.3", reason: BASE_IMAGE, note: "Staging green. Waiting for one reviewer", minutes_ago: 18 },
    InFlight { name: "Demeter", stage: 4, status: RunStatus::Approval, step: 1, from: "3.0.6", to: "3.0.7", reason: NIGHTLY_SCAN, note: "Staging green. Waiting for one reviewer", minutes_ago: 25 },
    InFlight { name: "Perseus", stage: 4, status: RunStatus::Approval, step: 1, from: "0.14.0", to: "0.15.0", reason: RELEASE_PR, note: "Held for the change window that opens at 20:00", minutes_ago: 60 },
    InFlight { name: "Dionysus", stage: 5, status: RunStatus::Running, step: 2, from: "4.4.1", to: "4.4.2", reason: BASE_IMAGE, note: "Canary at 10%, error rate steady", minutes_ago: 4 },
    InFlight { name: "Heracles", stage: 5, status: RunStatus::Running, step: 4, from: "10.2.3", to: "10.3.0", reason: RELEASE_PR, note: "Full rollout in progress, health checks passing", minutes_ago: 7 },
];

/// The demo fleet from the Argus designs: fifty apps, twenty-one of them with a run in flight.
#[seeder]
pub async fn fleet() -> laravel::Result<()> {
    let now = laravel::now();

    for (i, name) in NAMES.into_iter().enumerate() {
        let flight = IN_FLIGHT.iter().find(|run| run.name == name);
        let version = flight.map_or_else(|| live_version(i), |run| run.from.to_owned());

        let app = create!(App {
            name,
            repo: format!("olympus/{}", name.to_lowercase()),
            sha: short_sha(i),
            version: &version,
            deployed_at: now.minus(deployed_days_ago(i).days()),
        })
        .await?;

        let number = 4790 + i as i64 * 3;
        create!(Run {
            app: &app,
            number: number - 1,
            kind: RunKind::Patch,
            status: RunStatus::Succeeded,
            target: RunTarget::Production,
            git_ref: "main",
            stage: stage::PRODUCTION,
            step: 5,
            from_version: &version,
            to_version: &version,
            reason: NIGHTLY_SCAN,
            note: "Deployed and verified healthy",
            auto_retry: true,
            auto_merge: false,
            requires_approval: true,
            started_at: app.deployed_at,
            finished_at: app.deployed_at,
        })
        .await?;

        if let Some(run) = flight {
            create!(Run {
                app: &app,
                number,
                kind: if run.reason == RELEASE_PR {
                    RunKind::Deploy
                } else {
                    RunKind::Patch
                },
                status: run.status,
                target: RunTarget::Production,
                git_ref: "main",
                stage: run.stage,
                step: run.step,
                from_version: run.from,
                to_version: run.to,
                reason: run.reason,
                note: run.note,
                auto_retry: true,
                auto_merge: false,
                requires_approval: true,
                started_at: now.minus(run.minutes_ago.minutes()),
                finished_at: None::<Timestamp>,
            })
            .await?;
        }
    }

    Ok(())
}

fn live_version(i: usize) -> String {
    format!("{}.{}.{}", (i * 7) % 9 + 1, (i * 5) % 23, (i * 3) % 10)
}

fn short_sha(i: usize) -> String {
    let hash = ((i as u64 + 7) * 2_654_435_761) as u32;
    format!("{hash:x}").chars().take(7).collect()
}

fn deployed_days_ago(i: usize) -> i64 {
    [2, 3, 5, 7, 14][i % 5]
}
