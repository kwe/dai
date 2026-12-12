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
}

export interface FleetApp {
    id: number;
    name: string;
    repo: string;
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
    syncedAt: string;
    apps: FleetApp[];
    design: DesignId;
    designs: Design[];
}
