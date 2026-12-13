import type { CSSProperties } from 'react';

import { age, managerOf, STAGES, statusOf, stepOf, stepsOf, workflowName } from '@/lib/fleet';
import type { Stage } from '@/lib/fleet';
import type { AppStatus, FleetApp, RunStep } from '@/types/fleet';

export const MONO = "'JetBrains Mono', monospace";

export interface StatusMeta {
    label: string;
    word: string;
    color: string;
}

export const STATUS_META: Record<AppStatus, StatusMeta> = {
    failed: { label: 'Failed', word: 'failed', color: '#FF8A7A' },
    approval: { label: 'Approval', word: 'waiting', color: '#F2C14E' },
    running: { label: 'Running', word: 'running', color: '#6CB2FF' },
    queued: { label: 'Queued', word: 'queued', color: '#A7B0BD' },
    live: { label: 'Live', word: 'passed', color: '#5BD6A0' },
};

export const sectionHeading: CSSProperties = {
    margin: 0,
    fontSize: 11,
    fontWeight: 600,
    letterSpacing: '.06em',
    textTransform: 'uppercase',
    color: '#9AA4B2',
};

export const primaryButton: CSSProperties = {
    minHeight: 44,
    padding: '0 14px',
    border: 0,
    borderRadius: 6,
    background: '#6CB2FF',
    color: '#0B1420',
    fontSize: 13,
    fontWeight: 600,
};

export const secondaryButton: CSSProperties = {
    minHeight: 44,
    padding: '0 12px',
    border: '1px solid #2B333E',
    borderRadius: 6,
    background: 'transparent',
    color: '#E6EAF0',
    fontSize: 13,
    fontWeight: 500,
};

export const jobList: CSSProperties = {
    display: 'flex',
    flexDirection: 'column',
    border: '1px solid #232A33',
    borderRadius: 6,
    background: '#11151B',
};

/** One app flattened to what the mockup's rows, detail and start panel all read. */
export interface AppView {
    app: FleetApp;
    status: AppStatus;
    meta: StatusMeta;
    live: boolean;
    /** Index of the stage in flight; live apps have passed every stage. */
    stageIndex: number;
    /** The stage in flight, or Production for live apps. */
    stage: Stage;
    /** Who runs the workflow when GitHub manages it, like Dependabot; such a run has no place in the pipeline. */
    manager: string | null;
    workflow: string;
    /** The steps of the job in flight, counted by step. */
    steps: string[];
    /** GitHub's own steps for a managed run, with where each got to. */
    githubSteps: RunStep[];
    step: number;
    stepName: string | null;
    /** The GitHub job in flight, or the stage's usual job. */
    jobName: string;
    /** Whether the run goes through this stage at all; a redeploy, for one, never builds. */
    runsStage: (index: number) => boolean;
    versionFrom: string;
    versionTo: string;
    reason: string;
    note: string;
    runNumber: number;
    age: string;
}

const APPROVAL_STAGE = STAGES.findIndex((stage) => stage.job === 'approve-prod');

export function viewOf(app: FleetApp, now: string): AppView {
    const { run } = app;
    const status = statusOf(app);
    const lastStage = STAGES.length - 1;
    const stageIndex = run ? Math.min(Math.max(run.stage, 0), lastStage) : STAGES.length;
    const stage = STAGES[Math.min(stageIndex, lastStage)];
    const step = run ? stepOf(run) : 0;
    const steps = run ? stepsOf(run) : stage.steps;
    const manager = run ? managerOf(run) : null;

    return {
        app,
        status,
        meta: STATUS_META[status],
        live: run === null,
        stageIndex,
        stage,
        manager,
        workflow: run ? workflowName(run) : stage.workflow,
        steps,
        githubSteps: manager ? (run?.steps ?? []) : [],
        step,
        jobName: run?.job ?? stage.job,
        stepName: run?.stepName ?? (step > 0 ? (steps[step - 1] ?? null) : null),
        runsStage: (index) => !run || (index >= run.firstStage && (index !== APPROVAL_STAGE || run.requiresApproval)),
        versionFrom: run?.fromVersion ?? app.version,
        versionTo: run?.toVersion ?? '',
        reason: run?.reason ?? 'In production, no run in flight',
        note: run?.note ?? 'Idle. Watching for patches and new releases',
        runNumber: run?.number ?? app.lastRunNumber,
        age: age(run?.startedAt ?? app.deployedAt, now),
    };
}

export function StatusPill({ meta }: { meta: StatusMeta }) {
    return (
        <div
            style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 6,
                padding: '3px 8px',
                border: `1px solid ${meta.color}`,
                borderRadius: 999,
                fontSize: 12,
                fontWeight: 500,
                color: meta.color,
            }}
        >
            <span style={{ width: 6, height: 6, borderRadius: '50%', background: meta.color }} />
            {meta.label}
        </div>
    );
}
