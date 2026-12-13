import { STAGES, actionsUrl } from '@/lib/fleet';
import { RERUN_HELP, dependabotRetry, useRetry } from '@/lib/retry';
import type { AppStatus, DependabotUpdate, StepState } from '@/types/fleet';

import { jobList, MONO, primaryButton, secondaryButton, sectionHeading, StatusPill } from './shared';
import type { AppView } from './shared';

const PRIMARY_ACTION: Record<AppStatus, string> = {
    failed: 'Rerun all failed jobs',
    approval: 'Approve production deploy',
    running: 'Cancel run',
    queued: 'Cancel run',
    live: 'Redeploy current version',
};

const PASSED = '#5BD6A0';
const PENDING = '#8A94A3';

interface Props {
    view: AppView;
    onStartRun: () => void;
    onRedeploy: () => void;
}

export default function AppDetail({ view, onStartRun, onRedeploy }: Props) {
    const { app, meta, live } = view;
    const { retrying, retry } = useRetry();
    const failedRun = view.status === 'failed' ? app.run : null;
    const refusal = failedRun?.rerunRefusal;
    const dependabot = failedRun?.managedBy === 'dependabot';
    const primaryAction = live ? onRedeploy : refusal ? onStartRun : failedRun ? () => retry(failedRun.id) : undefined;

    return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                    <h2 style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>{app.name}</h2>
                    <StatusPill meta={meta} />
                </div>
                <div style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>
                    {app.repo} · {app.sha}
                </div>
                <div style={{ fontFamily: MONO, fontSize: 14 }}>
                    {live ? `${view.versionFrom} in production` : `${view.versionFrom} → ${view.versionTo}`}
                </div>
                <div style={{ color: '#C9D1DB' }}>{view.reason}</div>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <h3 style={sectionHeading}>
                    {view.manager ? 'Job' : 'Pipeline'}, run #{view.runNumber}
                </h3>
                {view.manager ? <ManagedJob view={view} /> : <PipelineJobs view={view} />}
            </div>

            {!live && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <h3 style={sectionHeading}>Steps in {view.jobName}</h3>
                    {view.manager ? <GitHubSteps view={view} /> : <JobSteps view={view} />}
                </div>
            )}

            {failedRun?.dependabot && <DependabotAlert update={failedRun.dependabot} />}

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <h3 style={sectionHeading}>Agent activity</h3>
                <ol
                    style={{
                        margin: 0,
                        padding: '0 0 0 14px',
                        listStyle: 'none',
                        borderLeft: '1px solid #2B333E',
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 10,
                    }}
                >
                    {activityLog(view).map((line, index) => (
                        <li key={index} style={{ color: line.current ? '#E6EAF0' : '#9AA4B2' }}>
                            {line.text}
                        </li>
                    ))}
                </ol>
            </div>

            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                {dependabot ? (
                    <a
                        href={dependabotRetry(app.repo, failedRun).url}
                        target="_blank"
                        rel="noreferrer"
                        style={{
                            ...primaryButton,
                            flex: '1 1 100%',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxSizing: 'border-box',
                            textDecoration: 'none',
                        }}
                    >
                        Retry in Dependabot
                    </a>
                ) : (
                    <button
                        type="button"
                        onClick={primaryAction}
                        disabled={retrying !== null}
                        style={{ ...primaryButton, flex: '1 1 100%' }}
                    >
                        {retrying !== null ? 'Rerunning…' : refusal ? 'Start a new run' : PRIMARY_ACTION[view.status]}
                    </button>
                )}
                {failedRun && (
                    <p style={{ flex: '1 1 100%', margin: 0, fontSize: 12, color: '#9AA4B2' }}>
                        {dependabot
                            ? dependabotRetry(app.repo, failedRun).help
                            : refusal
                              ? `GitHub won't rerun this run: ${refusal}.`
                              : RERUN_HELP}
                    </p>
                )}
                <a
                    href={actionsUrl(app)}
                    target="_blank"
                    rel="noreferrer"
                    style={{
                        flex: '1 1 140px',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        minHeight: 44,
                        boxSizing: 'border-box',
                        padding: '0 12px',
                        border: '1px solid #2B333E',
                        borderRadius: 6,
                        color: '#E6EAF0',
                        textDecoration: 'none',
                        fontWeight: 500,
                    }}
                >
                    Open run on GitHub
                </a>
                <button type="button" style={{ ...secondaryButton, flex: '1 1 140px' }}>
                    Pause agent here
                </button>
                {!view.manager && (
                    <button
                        type="button"
                        onClick={onStartRun}
                        style={{
                            ...secondaryButton,
                            flex: '1 1 100%',
                            border: '1px solid #6CB2FF',
                            color: '#A5D0FF',
                            fontWeight: 600,
                        }}
                    >
                        Start a new run
                    </button>
                )}
            </div>
        </div>
    );
}

function PipelineJobs({ view }: { view: AppView }) {
    return (
        <div style={jobList}>
            {STAGES.map((stage, index) => {
                const skipped = !view.runsStage(index);
                const passed = !skipped && index < view.stageIndex;
                const current = index === view.stageIndex;
                const color = passed ? PASSED : current ? view.meta.color : PENDING;
                const state = skipped ? 'skipped' : passed ? 'passed' : current ? view.meta.word : 'pending';

                return (
                    <div
                        key={stage.job}
                        style={{
                            display: 'flex',
                            alignItems: 'baseline',
                            gap: 10,
                            padding: '8px 12px',
                            borderBottom: `1px solid ${index === STAGES.length - 1 ? 'transparent' : '#1E252E'}`,
                        }}
                    >
                        <span style={{ width: 8, height: 8, borderRadius: '50%', background: color, flex: 'none' }} />
                        <span style={{ flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12 }}>
                            {stage.job} <span style={{ color: '#9AA4B2' }}>{stage.workflow}</span>
                        </span>
                        <span style={{ fontSize: 12, fontWeight: 500, color }}>{state}</span>
                        <span
                            style={{ width: 52, textAlign: 'right', fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}
                        >
                            {passed ? stage.duration : current ? view.age : ''}
                        </span>
                    </div>
                );
            })}
        </div>
    );
}

/** The one GitHub job a managed run is, in place of Dai's pipeline. */
function ManagedJob({ view }: { view: AppView }) {
    return (
        <div style={jobList}>
            <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, padding: '8px 12px' }}>
                <span style={{ width: 8, height: 8, borderRadius: '50%', background: view.meta.color, flex: 'none' }} />
                <span style={{ flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12 }}>
                    {view.jobName} <span style={{ color: '#9AA4B2' }}>{view.workflow}</span>
                </span>
                <span style={{ fontSize: 12, fontWeight: 500, color: view.meta.color }}>{view.meta.word}</span>
                <span style={{ width: 52, textAlign: 'right', fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>
                    {view.age}
                </span>
            </div>
        </div>
    );
}

const SEVERITY_COLOR: Record<string, string> = {
    critical: '#FF8A7A',
    high: '#FF8A7A',
    medium: '#F2C14E',
    low: '#A7B0BD',
};

/** The alert a failed Dependabot security update was for, and how far Dependabot could get. */
function DependabotAlert({ update }: { update: DependabotUpdate }) {
    const versions = [
        update.latestResolvableVersion && ['Can reach', update.latestResolvableVersion],
        update.lowestFixedVersion && ['Fixed in', update.lowestFixedVersion],
    ].filter((pair): pair is string[] => Boolean(pair));

    return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <h3 style={sectionHeading}>
                {update.alerts?.length === 1 ? 'Dependabot alert' : 'Dependabot alerts'} for {update.package}
            </h3>
            {versions.length > 0 && (
                <div style={{ display: 'flex', gap: 16, fontFamily: MONO, fontSize: 12 }}>
                    {versions.map(([label, version]) => (
                        <span key={label}>
                            <span style={{ color: '#9AA4B2' }}>{label}</span> {version}
                        </span>
                    ))}
                </div>
            )}
            {update.alerts === null ? (
                <p style={{ margin: 0, fontSize: 12, color: '#9AA4B2' }}>
                    Dai can't read this repository's Dependabot alerts yet. Give the GitHub App the Dependabot alerts
                    (read-only) permission to see them here.
                </p>
            ) : update.alerts.length === 0 ? (
                <p style={{ margin: 0, fontSize: 12, color: '#9AA4B2' }}>No open alert for {update.package}.</p>
            ) : (
                <div style={jobList}>
                    {update.alerts.map((alert, index) => (
                        <a
                            key={alert.number}
                            href={alert.url}
                            target="_blank"
                            rel="noreferrer"
                            style={{
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 4,
                                padding: '8px 12px',
                                borderBottom: `1px solid ${index === update.alerts!.length - 1 ? 'transparent' : '#1E252E'}`,
                                color: '#E6EAF0',
                                textDecoration: 'none',
                            }}
                        >
                            <span style={{ display: 'flex', gap: 8, alignItems: 'baseline', fontSize: 12 }}>
                                <span
                                    style={{
                                        fontWeight: 600,
                                        color: SEVERITY_COLOR[alert.severity] ?? '#A7B0BD',
                                        textTransform: 'capitalize',
                                    }}
                                >
                                    {alert.severity}
                                </span>
                                <span style={{ fontFamily: MONO, color: '#9AA4B2' }}>#{alert.number}</span>
                                {alert.fixedIn && (
                                    <span style={{ fontFamily: MONO, color: '#9AA4B2' }}>fixed in {alert.fixedIn}</span>
                                )}
                            </span>
                            <span style={{ fontSize: 13 }}>{alert.summary}</span>
                        </a>
                    ))}
                </div>
            )}
        </div>
    );
}

const STEP_COLOR: Record<StepState, string> = {
    passed: PASSED,
    failed: '#FF8A7A',
    running: '#6CB2FF',
    pending: PENDING,
    skipped: PENDING,
};

/** GitHub's own steps for a managed run, each as GitHub left it. */
function GitHubSteps({ view }: { view: AppView }) {
    return (
        <ol style={{ margin: 0, padding: 0, listStyle: 'none', display: 'flex', flexDirection: 'column', gap: 6 }}>
            {view.githubSteps.map((step, index) => (
                <li key={`${index}-${step.name}`} style={{ display: 'flex', alignItems: 'baseline', gap: 10 }}>
                    <span style={{ width: 18, fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>{index + 1}</span>
                    <span
                        style={{
                            flex: 1,
                            fontFamily: MONO,
                            fontSize: 12,
                            color: step.state === 'pending' || step.state === 'skipped' ? '#9AA4B2' : '#E6EAF0',
                        }}
                    >
                        {step.name}
                    </span>
                    <span style={{ fontSize: 12, fontWeight: 500, color: STEP_COLOR[step.state] }}>{step.state}</span>
                </li>
            ))}
        </ol>
    );
}

function JobSteps({ view }: { view: AppView }) {
    return (
        <ol style={{ margin: 0, padding: 0, listStyle: 'none', display: 'flex', flexDirection: 'column', gap: 6 }}>
            {view.stage.steps.map((name, index) => {
                const done = index + 1 < view.step;
                const current = index + 1 === view.step;

                return (
                    <li key={name} style={{ display: 'flex', alignItems: 'baseline', gap: 10 }}>
                        <span style={{ width: 18, fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>{index + 1}</span>
                        <span
                            style={{
                                flex: 1,
                                fontFamily: MONO,
                                fontSize: 12,
                                color: done || current ? '#E6EAF0' : '#9AA4B2',
                            }}
                        >
                            {name}
                        </span>
                        <span
                            style={{
                                fontSize: 12,
                                fontWeight: 500,
                                color: done ? PASSED : current ? view.meta.color : PENDING,
                            }}
                        >
                            {done ? 'passed' : current ? view.meta.word : 'pending'}
                        </span>
                    </li>
                );
            })}
        </ol>
    );
}

interface LogLine {
    text: string;
    current: boolean;
}

function activityLog(view: AppView): LogLine[] {
    if (view.live) {
        return [
            {
                text: `Last deploy verified healthy ${view.age === 'now' ? 'just now' : `${view.age} ago`}`,
                current: false,
            },
            { text: view.note, current: true },
        ];
    }

    if (view.manager) {
        return [
            { text: `${view.manager} started ${view.reason}`, current: false },
            { text: view.note, current: true },
        ];
    }

    return [
        { text: `Picked up: ${view.reason.charAt(0).toLowerCase()}${view.reason.slice(1)}`, current: false },
        { text: `Dispatched ${view.stage.workflow} as run #${view.runNumber}`, current: false },
        { text: view.note, current: true },
    ];
}
