export type RunStatus = 'queued' | 'running' | 'approval' | 'failed';
export type AppStatus = RunStatus | 'live';
export type RunKind = 'patch' | 'deploy' | 'redeploy';
export type RunTarget = 'pull_request' | 'staging' | 'production';
export type DesignId = 'table' | 'board' | 'orbit' | 'overview';

export type StepState = 'passed' | 'failed' | 'running' | 'pending' | 'skipped';

/** A step of the GitHub job a run is on, as GitHub reported it. */
export interface RunStep {
    name: string;
    state: StepState;
}

/** An open Dependabot alert behind a security update. */
export interface AlertSummary {
    number: number;
    severity: string;
    summary: string;
    fixedIn: string | null;
    url: string;
}

/** Why Dependabot couldn't finish a security update, and the open alerts it was for. */
export interface DependabotUpdate {
    package: string;
    runAttempt: number;
    /** Dependabot's error type, like security_update_not_possible. */
    error: string | null;
    latestResolvableVersion: string | null;
    lowestFixedVersion: string | null;
    /** Null when the GitHub App may not read Dependabot alerts. */
    alerts: AlertSummary[] | null;
}

export interface Run {
    id: number;
    number: number;
    kind: RunKind;
    status: RunStatus;
    stage: number;
    /** Stages before this one are skipped for this kind of run. */
    firstStage: number;
    requiresApproval: boolean;
    step: number;
    fromVersion: string;
    toVersion: string;
    reason: string;
    note: string;
    startedAt: string;
    /** The run on GitHub, for apps synced from a GitHub App. */
    url: string | null;
    /** The GitHub job and step the run is on, when it is a real workflow run. */
    job: string | null;
    stepName: string | null;
    /** Why GitHub won't rerun this run's failed jobs, once it has said so. */
    rerunRefusal: string | null;
    /** A GitHub service that runs this workflow itself, like Dependabot; Dai can't rerun those. */
    managedBy: 'dependabot' | null;
    /** The workflow file the run comes from, like deploy.yml or Dependabot's dependabot-updates. */
    workflow: string | null;
    /** The steps of the job the run is on; empty for demo runs and runs that haven't started a job. */
    steps: RunStep[];
    /** Set for a failed Dependabot security update. */
    dependabot: DependabotUpdate | null;
}

export interface FleetApp {
    id: number;
    name: string;
    repo: string;
    defaultBranch: string;
    sha: string;
    version: string;
    deployedAt: string;
    lastRunNumber: number;
    run: Run | null;
}

export interface Design {
    id: DesignId;
    name: string;
    description: string;
}

export interface DashboardProps {
    organization: string;
    now: string;
    /** Null until the first sync with GitHub finishes. */
    syncedAt: string | null;
    apps: FleetApp[];
    design: DesignId;
    designs: Design[];
}

export interface SignedInUser {
    name: string;
    avatarUrl: string | null;
}

/** Props every page receives from the server. */
export interface SharedProps {
    [key: string]: unknown;
    name: string;
    status: string | null;
    /** Whether the apps come from a GitHub App rather than the demo fleet. */
    live: boolean;
    user: SignedInUser | null;
}
