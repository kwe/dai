export type RunStatus = 'queued' | 'running' | 'approval' | 'failed';
export type AppStatus = RunStatus | 'live';
export type RunKind = 'patch' | 'deploy' | 'redeploy';
export type RunTarget = 'pull_request' | 'staging' | 'production';
export type DesignId = 'table' | 'board' | 'orbit' | 'overview';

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
}

export interface FleetApp {
    health: {
        observed: number;
        check: boolean | null;
        alarms: Array<{ name: string; state: string }>;
        metrics: Array<{ name: string; value: number | null; unit: string }>;
    } | null;
    snapshot: {
        production: string;
        previous: string | null;
        name: string | null;
        requiresApproval: boolean;
        healthUrl: string | null;
        syncedAt: string;
        environments: Record<string, string | null>;
        history: Array<{
            id: number;
            number: number;
            name: string | null;
            url: string;
            status: string | null;
            failure: string | null;
            started: string | null;
            ended: string | null;
            branch: string | null;
            sha: string;
        }>;
    } | null;
    github: boolean;
    canRun: boolean;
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
    batches: Array<{ id: number; state: string; pending: number }>;
    audit: Array<{
        id: number;
        actor: string;
        repo: string;
        created_at: string;
        state: string;
        rollout_id: number | null;
        run_id: number | null;
        replaces: number | null;
        options: Record<string, unknown>;
    }>;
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
