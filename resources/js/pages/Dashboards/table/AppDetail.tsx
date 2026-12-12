import { RepositoryDetail } from './Environments';
import { STAGES, actionsUrl } from '@/lib/fleet';

import { jobList, MONO, primaryButton, secondaryButton, sectionHeading, StatusPill } from './shared';
import type { AppView } from './shared';

const PASSED = '#5BD6A0';
const PENDING = '#8A94A3';

interface Props {
    now: string;
    view: AppView;
    onStartRun: () => void;
    onRedeploy: () => void;
}

export default function AppDetail({ now, view, onStartRun, onRedeploy }: Props) {
    const { app, meta, live } = view;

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
                    {!app.sha
                        ? 'No verified production deployment'
                        : live
                          ? `${view.versionFrom} in production`
                          : `${view.versionFrom} → ${view.versionTo}`}
                </div>
                <div style={{ color: '#C9D1DB' }}>{view.reason}</div>
            </div>

            {app.github ? (
                <section>
                    <h3 style={sectionHeading}>GitHub Actions</h3>
                    {app.run && (
                        <p>
                            #{app.run.number} · {app.run.job ?? 'Job pending'} {app.run.stepName}
                        </p>
                    )}
                    <p>{view.note}</p>
                </section>
            ) : (
                <>
                    <PipelineJobs view={view} />
                    {!live && <JobSteps view={view} />}
                    {activityLog(view).map((line, i) => (
                        <div key={i}>{line.text}</div>
                    ))}
                </>
            )}

            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                {live && app.canRun && app.sha && (
                    <button type="button" onClick={onRedeploy} style={primaryButton}>
                        Redeploy current version
                    </button>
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
                    {view.status === 'approval'
                        ? 'Review on GitHub'
                        : view.status === 'failed'
                          ? 'Inspect or retry on GitHub'
                          : live
                            ? 'View Actions on GitHub'
                            : 'View or cancel on GitHub'}
                </a>
                <button
                    type="button"
                    disabled={!app.canRun}
                    onClick={onStartRun}
                    style={{
                        ...secondaryButton,
                        flex: '1 1 100%',
                        border: '1px solid #6CB2FF',
                        color: '#A5D0FF',
                        fontWeight: 600,
                    }}
                >
                    {app.canRun ? 'Start a new run' : 'Read-only access'}
                </button>
            </div>
            <RepositoryDetail app={app} now={now} />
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

    return [
        { text: `Picked up: ${view.reason.charAt(0).toLowerCase()}${view.reason.slice(1)}`, current: false },
        { text: `Dispatched ${view.stage.workflow} as run #${view.runNumber}`, current: false },
        { text: view.note, current: true },
    ];
}
