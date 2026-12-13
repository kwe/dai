import type { AppStatus, FleetApp, Run } from '@/types/fleet';

export interface Stage {
    label: string;
    workflow: string;
    job: string;
    duration: string;
    steps: string[];
}

export const STAGES: Stage[] = [
    {
        label: 'Patch',
        workflow: 'agent-patch.yml',
        job: 'patch',
        duration: '1m 12s',
        steps: ['checkout', 'scan dependencies', 'apply patch', 'unit tests', 'open pull request'],
    },
    {
        label: 'Build',
        workflow: 'build.yml',
        job: 'build',
        duration: '3m 40s',
        steps: ['checkout', 'setup buildx', 'restore cache', 'docker build', 'docker push', 'sign image'],
    },
    {
        label: 'Test',
        workflow: 'ci.yml',
        job: 'integration',
        duration: '6m 05s',
        steps: ['checkout', 'start services', 'run migrations', 'integration tests', 'upload report'],
    },
    {
        label: 'Staging',
        workflow: 'deploy.yml',
        job: 'deploy-staging',
        duration: '2m 18s',
        steps: ['pull image', 'helm upgrade', 'wait for rollout', 'smoke tests'],
    },
    { label: 'Approval', workflow: 'deploy.yml', job: 'approve-prod', duration: '18m', steps: ['wait for reviewer'] },
    {
        label: 'Production',
        workflow: 'deploy.yml',
        job: 'deploy-prod',
        duration: '4m 30s',
        steps: ['pull image', 'canary 10%', 'canary 50%', 'full rollout', 'verify health'],
    },
];

export const STATUS_RANK: Record<AppStatus, number> = { failed: 0, approval: 1, running: 2, queued: 3, live: 4 };

export const STATUS_ORDER: AppStatus[] = ['failed', 'approval', 'running', 'queued', 'live'];

export function statusOf(app: FleetApp): AppStatus {
    return app.run?.status ?? 'live';
}

export function stageOf(app: FleetApp): number {
    return app.run?.stage ?? STAGES.length;
}

/** Failed first, then approval, running, queued, live; further along the pipeline first; then by name. */
export function sortApps(apps: FleetApp[]): FleetApp[] {
    return [...apps].sort(
        (a, b) =>
            STATUS_RANK[statusOf(a)] - STATUS_RANK[statusOf(b)] ||
            stageOf(b) - stageOf(a) ||
            a.name.localeCompare(b.name),
    );
}

export function countByStatus(apps: FleetApp[]): Record<AppStatus, number> {
    const counts: Record<AppStatus, number> = { failed: 0, approval: 0, running: 0, queued: 0, live: 0 };
    apps.forEach((app) => counts[statusOf(app)]++);
    return counts;
}

/** Compact age like the designs use: "now", "4m", "1h", "3d", "2w". */
export function age(from: string, now: string): string {
    const minutes = Math.floor((Date.parse(now) - Date.parse(from)) / 60000);

    if (minutes < 1) return 'now';
    if (minutes < 60) return `${minutes}m`;
    if (minutes < 60 * 24) return `${Math.floor(minutes / 60)}h`;
    if (minutes < 60 * 24 * 7) return `${Math.floor(minutes / (60 * 24))}d`;
    return `${Math.floor(minutes / (60 * 24 * 7))}w`;
}

export function nextPatch(version: string): string {
    const [major, minor, patch] = version.split('.');
    return `${major}.${minor}.${Number(patch) + 1}`;
}

export function nextMinor(version: string): string {
    const [major, minor] = version.split('.');
    return `${major}.${Number(minor) + 1}.0`;
}

/** The GitHub job the run is on, or the stage's usual job for demo runs. */
export function jobName(run: Run): string {
    return run.job ?? STAGES[run.stage].job;
}

/** Who runs a workflow GitHub manages itself, like Dependabot's; such a run has no place in Dai's pipeline. */
export function managerOf(run: Run): string | null {
    return run.managedBy === 'dependabot' ? 'Dependabot' : null;
}

/** The workflow file the run comes from, or the stage's usual one for demo runs. */
export function workflowName(run: Run): string {
    return run.workflow ?? STAGES[run.stage].workflow;
}

/** The steps a run's job goes through: GitHub's own for a managed run, the stage's usual ones otherwise. */
export function stepsOf(run: Run): string[] {
    return managerOf(run) && run.steps.length ? run.steps.map((step) => step.name) : STAGES[run.stage].steps;
}

/** Which of stepsOf(run) the run is on, counted from 1; 0 before it starts. */
export function stepOf(run: Run): number {
    if (!managerOf(run) || !run.steps.length) return run.step;

    // Matches the sync's choice of step name: a running step first, then the one that failed, then the last to pass.
    const running = run.steps.findIndex((step) => step.state === 'running');
    if (running >= 0) return running + 1;

    const failed = run.steps.findIndex((step) => step.state === 'failed');
    if (failed >= 0) return failed + 1;

    return run.steps.findLastIndex((step) => step.state === 'passed') + 1;
}

/** The step the run is on within its stage's job, or "not started" while it waits for a runner. */
export function stepName(run: Run): string {
    if (run.stepName) return run.stepName;
    return run.step ? (STAGES[run.stage].steps[run.step - 1] ?? 'running') : 'not started';
}

/** "12s ago" style distance between the last GitHub sync and the server's clock. */
export function syncedAgo(syncedAt: string, now: string): string {
    const seconds = Math.max(0, Math.round((Date.parse(now) - Date.parse(syncedAt)) / 1000));
    return seconds < 60 ? `${seconds}s ago` : `${age(syncedAt, now)} ago`;
}

/** "Synced with GitHub 12s ago", or a note that the first sync hasn't finished. */
export function syncLabel(syncedAt: string | null, now: string): string {
    return syncedAt === null ? 'Waiting for the first GitHub sync' : `Synced with GitHub ${syncedAgo(syncedAt, now)}`;
}

export function actionsUrl(app: FleetApp): string {
    return app.run?.url ?? `https://github.com/${app.repo}/actions`;
}
