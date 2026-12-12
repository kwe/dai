use crate::github::{self, WorkflowRun};
use crate::models::stage;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pipeline {
    pub name: Option<String>,
    pub workflows: Workflows,
    pub environments: Vec<String>,
    pub production: Production,
    pub stages: BTreeMap<String, String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Workflows {
    pub deploy: Option<String>,
    pub patch: Option<String>,
    pub rollback: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Production {
    pub requires_approval: bool,
    pub health_url: Option<String>,
}

const STAGES: [&str; 6] = ["patch", "build", "test", "staging", "approval", "production"];

impl Pipeline {
    pub async fn load(token: &str, repo: &str, branch: &str) -> laravel::Result<Self> {
        let Some(file) = github::file(token, repo, ".github/dai.yml", branch).await? else {
            return Ok(Self::default());
        };
        Self::parse(&file)
    }

    fn parse(file: &[u8]) -> laravel::Result<Self> {
        let spec: Self = serde_yaml_ng::from_slice(file)?;
        let workflows = &spec.workflows;
        let invalid = [&workflows.patch, &workflows.deploy, &workflows.rollback]
            .into_iter()
            .flatten()
            .any(|path| {
                !(path.ends_with(".yml") || path.ends_with(".yaml"))
                    || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            });
        if invalid
            || spec.environments.len() > 8
            || spec.environments.iter().any(|s| s.trim().is_empty() || s.len() > 100)
            || spec.stages.keys().any(|k| !STAGES.contains(&k.as_str()))
            || spec
                .production
                .health_url
                .as_ref()
                .is_some_and(|s| !s.starts_with("https://"))
        {
            return Err(laravel::Error::msg("Invalid .github/dai.yml"));
        }
        Ok(spec)
    }

    pub async fn snapshot(
        &self,
        token: &str,
        repo: &str,
        production: &str,
        current: &str,
        runs: &[WorkflowRun],
    ) -> laravel::Result<Value> {
        let mut environments = BTreeMap::new();
        for env in &self.environments {
            if env != production {
                let revision = github::latest_deployment(token, repo, env).await?.map(|d| d.sha);
                environments.insert(env.as_str(), revision);
            }
        }
        environments.insert(production, (!current.is_empty()).then(|| current.to_owned()));
        let previous = if self.workflows.rollback.is_some() && !current.is_empty() {
            github::previous_deployment(token, repo, production, current).await?
        } else {
            None
        };
        let mut history = Vec::new();
        for run in runs.iter().take(10) {
            let mut failure = None;
            if run.conclusion.as_deref().is_some_and(super::failed_conclusion) {
                let jobs = github::jobs(token, repo, run.id).await?;
                failure = jobs
                    .iter()
                    .find(|j| j.conclusion.as_deref().is_some_and(super::failed_conclusion))
                    .map(|j| {
                        match j
                            .steps
                            .iter()
                            .find(|s| s.conclusion.as_deref().is_some_and(super::failed_conclusion))
                        {
                            Some(step) => format!("{} / {}", j.name, step.name),
                            None => j.name.clone(),
                        }
                    });
            }
            history.push(
                json!({"id":run.id,"number":run.run_number,"name":run.name,"url":run.html_url,
                "status":run.conclusion.as_ref().or(run.status.as_ref()),"failure":failure,
                "started":run.run_started_at,"ended":run.updated_at,"sha":run.head_sha,"branch":run.head_branch}),
            );
        }
        Ok(
            json!({"environments":environments,"production":production,"requiresApproval":self.production.requires_approval,
            "previous":previous,"name":self.name,"healthUrl":self.production.health_url,"stages":self.stages,
            "workflows": {"patch": self.workflows.patch, "deploy":self.workflows.deploy}, "history":history,"syncedAt":laravel::now()}),
        )
    }
}

pub fn mapped_stage(snapshot: &Value, job: &str) -> Option<i16> {
    let names = &snapshot["stages"];
    STAGES
        .iter()
        .zip([
            stage::PATCH,
            stage::BUILD,
            stage::TEST,
            stage::STAGING,
            stage::APPROVAL,
            stage::PRODUCTION,
        ])
        .find(|(name, _)| names[**name] == job)
        .map(|(_, index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_workflow_filenames_and_stage_names() {
        assert!(Pipeline::parse(b"workflows: {patch: ../foo.yml}").is_err());
        assert!(Pipeline::parse(b"stages: {typo: promote}").is_err());
        let spec = Pipeline::parse(b"stages: {production: promote}\nproduction: {requires_approval: true}").unwrap();
        assert!(spec.production.requires_approval);
        assert_eq!(
            mapped_stage(&json!({"stages":spec.stages}), "promote"),
            Some(stage::PRODUCTION)
        );
    }
}
