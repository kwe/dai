use serde_json::Value;

use crate::github::{self, Job, WorkflowRun};
use crate::models::{AlertSummary, DependabotUpdate};

/// Reads why a failed Dependabot security update failed, from its job log, and the open alerts behind it. The log is read once per attempt; alerts are read on every sync, since they get dismissed, fixed and opened, and the permission to read them may be granted later...
pub async fn update(
    token: &str,
    repo: &str,
    run: &WorkflowRun,
    jobs: &[Job],
    known: Option<&DependabotUpdate>,
) -> Option<DependabotUpdate> {
    let package = security_update_package(run.display_title.as_deref()?)?;
    let known =
        known.filter(|known| known.log_read && known.run_attempt == run.run_attempt && known.package == package);

    let (log_read, error, latest_resolvable_version, lowest_fixed_version) = match known {
        Some(known) => (
            true,
            known.error.clone(),
            known.latest_resolvable_version.clone(),
            known.lowest_fixed_version.clone(),
        ),
        None => match failed_job_log(token, repo, jobs).await {
            Ok(log) => match log.as_deref().and_then(update_error) {
                Some(error) => (
                    true,
                    Some(error.kind),
                    error.latest_resolvable_version,
                    error.lowest_fixed_version,
                ),
                None => (true, None, None, None),
            },
            Err(error) => {
                tracing::warn!(%repo, %error, "Couldn't read a Dependabot job log");
                (false, None, None, None)
            }
        },
    };
    let alerts = open_alerts(token, repo, &package).await;

    Some(DependabotUpdate {
        package,
        run_attempt: run.run_attempt,
        log_read,
        error,
        latest_resolvable_version,
        lowest_fixed_version,
        alerts,
    })
}

/// What to say about the run in place of the failing step, when Dependabot said why.
pub fn note(update: &DependabotUpdate) -> Option<String> {
    let package = &update.package;

    match (
        update.error.as_deref()?,
        &update.latest_resolvable_version,
        &update.lowest_fixed_version,
    ) {
        ("security_update_not_possible", Some(latest), Some(fixed)) => Some(format!(
            "Dependabot can't update {package} past {latest}; the fix is in {fixed}"
        )),
        ("security_update_not_possible", _, _) => Some(format!(
            "Dependabot can't update {package} to a version without the vulnerability"
        )),
        (error, _, _) => Some(format!(
            "Dependabot couldn't update {package}: {}",
            error.replace('_', " ")
        )),
    }
}

async fn failed_job_log(token: &str, repo: &str, jobs: &[Job]) -> laravel::Result<Option<String>> {
    match jobs.iter().find(|job| job.conclusion.as_deref() == Some("failure")) {
        Some(job) => github::job_log(token, repo, job.id).await,
        None => Ok(None),
    }
}

async fn open_alerts(token: &str, repo: &str, package: &str) -> Option<Vec<AlertSummary>> {
    let alerts = github::dependabot_alerts(token, repo, package)
        .await
        .inspect_err(|error| tracing::warn!(%repo, %error, "Couldn't read Dependabot alerts"))
        .ok()
        .flatten()?;

    Some(
        alerts
            .into_iter()
            .map(|alert| AlertSummary {
                number: alert.number,
                severity: alert.security_advisory.severity,
                summary: alert.security_advisory.summary,
                fixed_in: alert
                    .security_vulnerability
                    .first_patched_version
                    .map(|version| version.identifier),
                url: alert.html_url,
            })
            .collect(),
    )
}

/// Dependabot titles a security update "cargo in /. for rsa - Update #123"; a version update has no "for".
fn security_update_package(title: &str) -> Option<String> {
    let (_, rest) = title.split_once(" for ")?;
    let (package, _) = rest.rsplit_once(" - Update #")?;

    Some(package.to_owned()).filter(|package| !package.is_empty())
}

#[derive(Debug, PartialEq)]
struct UpdateError {
    kind: String,
    latest_resolvable_version: Option<String>,
    lowest_fixed_version: Option<String>,
}

/// Dependabot ends a failed job's log with a table of errors: a type beside a JSON object of details.
fn update_error(log: &str) -> Option<UpdateError> {
    let mut lines = log.lines().map(log_text);
    lines.find(|line| line.starts_with("| Type"))?;

    let mut kind: Option<String> = None;
    let mut details = String::new();

    for line in lines {
        if line.starts_with('+') {
            if kind.is_some() {
                break;
            }
            continue;
        }

        let Some((left, right)) = line.strip_prefix('|').and_then(|row| row.split_once('|')) else {
            break;
        };
        let left = left.trim();

        if !left.is_empty() {
            if kind.is_some() {
                break;
            }
            kind = Some(left.to_owned());
        }

        details.push_str(right.trim_end().trim_end_matches('|'));
    }

    let details: Value = serde_json::from_str(&details).unwrap_or_default();
    let version = |key: &str| details[key].as_str().map(str::to_owned);

    Some(UpdateError {
        kind: kind?,
        latest_resolvable_version: version("latest-resolvable-version"),
        lowest_fixed_version: version("lowest-non-vulnerable-version"),
    })
}

/// A log line without GitHub's timestamp or colour codes.
fn log_text(line: &str) -> String {
    let line = match line.split_once(' ') {
        Some((stamp, rest)) if stamp.len() > 20 && stamp.ends_with('Z') && stamp.contains('T') => rest,
        _ => line,
    };

    let mut text = String::with_capacity(line.len());
    let mut chars = line.chars();

    while let Some(char) = chars.next() {
        if char == '\u{1b}' {
            chars.by_ref().find(|char| char.is_ascii_alphabetic());
        } else {
            text.push(char);
        }
    }

    text
}
