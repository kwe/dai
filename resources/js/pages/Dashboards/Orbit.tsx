import { Head, Link } from '@inertiajs/react';
import { useMemo, useState } from 'react';
import type { CSSProperties } from 'react';

import DesignSwitcher, { designUrl } from '@/components/DesignSwitcher';
import {
    STAGES,
    STATUS_ORDER,
    actionsUrl,
    age,
    countByStatus,
    sortApps,
    statusOf,
    jobName,
    managerOf,
    stepName,
    stepOf,
    stepsOf,
    syncedAgo,
    workflowName,
} from '@/lib/fleet';
import { RERUN_HELP, dependabotRetry, useRetry } from '@/lib/retry';
import type { AppStatus, DashboardProps, FleetApp } from '@/types/fleet';

const META: Record<AppStatus, { label: string; stat: string; color: string; action: string }> = {
    failed: { label: 'Failed', stat: 'failed', color: '#FF7A6B', action: 'Rerun all failed jobs' },
    approval: { label: 'Needs approval', stat: 'need approval', color: '#FFC53D', action: 'Approve production deploy' },
    running: { label: 'Running', stat: 'running', color: '#7CC4FF', action: 'Cancel run' },
    queued: { label: 'Queued', stat: 'queued', color: '#A6ADB8', action: 'Cancel run' },
    live: { label: 'Live', stat: 'live', color: '#C6F24E', action: 'Start a run' },
};

// Ring radius and the angle of its first dot, per stage, as percentages / degrees of the square map.
const RADIUS = [46, 40, 34, 28, 22, 16];
const START = [30, 55, 40, 0, 45, 0];
const GOLDEN_ANGLE = 137.5;

const MONO = "'JetBrains Mono', monospace";
const LAST_STAGE = STAGES.length - 1;

const CSS = `
.orbit button{font-family:inherit;cursor:pointer}
.orbit button:focus-visible,.orbit a:focus-visible{outline:2px solid #C6F24E;outline-offset:2px}
@keyframes orbit-halo{0%{box-shadow:0 0 0 0 rgba(124,196,255,.55)}100%{box-shadow:0 0 0 14px rgba(124,196,255,0)}}
.orbit-dot{transition:transform .15s ease}
.orbit button:hover .orbit-dot{transform:scale(1.35)}
.orbit-running{animation:orbit-halo 1.8s ease-out infinite}
@media (prefers-reduced-motion: reduce){.orbit-running{animation:none}.orbit-dot{transition:none}}
`;

interface Point {
    x: string;
    y: string;
}

interface Dot extends Point {
    app: FleetApp;
}

interface Star extends Point {
    app: FleetApp;
    opacity: string;
}

function pointAt(radius: number, degrees: number): Point {
    const angle = (degrees * Math.PI) / 180;

    return { x: `${(50 + radius * Math.cos(angle)).toFixed(2)}%`, y: `${(50 + radius * Math.sin(angle)).toFixed(2)}%` };
}

function placeDots(apps: FleetApp[]): Dot[] {
    return STAGES.flatMap((_, stage) => {
        const onRing = apps.filter((app) => app.run?.stage === stage);

        return onRing.map((app, k) => ({ app, ...pointAt(RADIUS[stage], START[stage] + (k * 360) / onRing.length) }));
    });
}

function placeStars(live: FleetApp[]): Star[] {
    return live.map((app, k) => ({
        app,
        ...pointAt(9.5 * Math.sqrt((k + 0.5) / live.length), k * GOLDEN_ANGLE),
        opacity: (0.55 + (k % 4) * 0.15).toFixed(2),
    }));
}

function headlineCount(count: number): string {
    return count === 50 ? 'Fifty' : String(count);
}

export default function Orbit({ organization, now, syncedAt, apps, design, designs }: DashboardProps) {
    const sorted = useMemo(() => sortApps(apps), [apps]);
    const [selectedId, setSelectedId] = useState<number | undefined>(
        () => (sorted.find((app) => app.name === 'Hephaestus') ?? sorted[0])?.id,
    );
    const selected = sorted.find((app) => app.id === selectedId) ?? sorted[0];
    const counts = countByStatus(apps);
    const needs = sorted.filter((app) => app.run?.status === 'failed' || app.run?.status === 'approval');

    return (
        <>
            <Head title="Argus, orbit view" />
            <style>{CSS}</style>

            <div
                className="orbit"
                style={{
                    minHeight: '100vh',
                    background: '#07080B',
                    color: '#F2F3F5',
                    fontFamily: "'Space Grotesk', system-ui, sans-serif",
                    fontSize: 14,
                    lineHeight: 1.4,
                }}
            >
                <header
                    style={{
                        display: 'flex',
                        flexWrap: 'wrap',
                        alignItems: 'center',
                        gap: '12px 20px',
                        padding: '18px 32px',
                    }}
                >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                        <svg width="28" height="28" viewBox="0 0 28 28" fill="none" aria-hidden="true">
                            <circle cx="14" cy="14" r="12.5" stroke="#C6F24E" strokeWidth="1.5" />
                            <circle cx="14" cy="14" r="7" stroke="#C6F24E" strokeWidth="1.5" />
                            <circle cx="14" cy="14" r="2.5" fill="#C6F24E" />
                        </svg>
                        <span style={{ fontSize: 18, fontWeight: 700, letterSpacing: '.02em' }}>Argus</span>
                        <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>{organization}</span>
                    </div>
                    <span style={{ flex: '1 1 20px' }} />
                    <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                        {syncedAt ? `synced ${syncedAgo(syncedAt, now)}` : 'first sync pending'}
                    </span>
                    <Link
                        href={`${designUrl('table')}?panel=start`}
                        style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            minHeight: 44,
                            padding: '0 20px',
                            borderRadius: 999,
                            background: '#C6F24E',
                            color: '#0B0D08',
                            fontSize: 14,
                            fontWeight: 700,
                            textDecoration: 'none',
                        }}
                    >
                        New run
                    </Link>
                </header>

                <main style={{ padding: '8px 32px 40px', display: 'flex', flexDirection: 'column', gap: 24 }}>
                    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'flex-end', gap: '16px 48px' }}>
                        <h1
                            style={{
                                margin: 0,
                                flex: '1 1 320px',
                                fontSize: 44,
                                lineHeight: 1.05,
                                fontWeight: 700,
                                letterSpacing: '-0.02em',
                            }}
                        >
                            {headlineCount(apps.length)} apps,
                            <br />
                            one sky.
                        </h1>
                        {STATUS_ORDER.map((status) => (
                            <div key={status} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                                <span
                                    style={{
                                        fontSize: 56,
                                        lineHeight: 1,
                                        fontWeight: 700,
                                        letterSpacing: '-0.03em',
                                        color: META[status].color,
                                    }}
                                >
                                    {counts[status]}
                                </span>
                                <span style={{ fontSize: 13, color: '#9BA1AC' }}>{META[status].stat}</span>
                            </div>
                        ))}
                    </div>

                    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'flex-start', gap: 20 }}>
                        <FleetMap apps={sorted} selected={selected} onSelect={setSelectedId} />

                        <div
                            style={{
                                flex: '2 1 380px',
                                minWidth: 0,
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 20,
                            }}
                        >
                            {selected && <SelectedApp app={selected} now={now} />}
                            <WaitingOnYou apps={needs} selected={selected} now={now} onSelect={setSelectedId} />
                        </div>
                    </div>
                </main>
            </div>

            <DesignSwitcher designs={designs} current={design} />
        </>
    );
}

interface SelectionProps {
    apps: FleetApp[];
    selected: FleetApp | undefined;
    onSelect: (id: number) => void;
}

function FleetMap({ apps, selected, onSelect }: SelectionProps) {
    const dots = useMemo(() => placeDots(apps), [apps]);
    const stars = useMemo(() => placeStars(apps.filter((app) => app.run === null)), [apps]);

    return (
        <section
            aria-label="Fleet map"
            style={{
                flex: '3 1 560px',
                minWidth: 0,
                padding: 24,
                border: '1px solid #1C1F27',
                borderRadius: 28,
                background: '#0C0E13',
                display: 'flex',
                flexDirection: 'column',
                gap: 12,
            }}
        >
            <div style={{ position: 'relative', width: '100%', aspectRatio: '1 / 1' }}>
                {STAGES.map((stage, index) => (
                    <div
                        key={stage.label}
                        style={{
                            position: 'absolute',
                            left: `${50 - RADIUS[index]}%`,
                            top: `${50 - RADIUS[index]}%`,
                            width: `${RADIUS[index] * 2}%`,
                            height: `${RADIUS[index] * 2}%`,
                            boxSizing: 'border-box',
                            border: `1px solid ${selected?.run?.stage === index ? '#4A5060' : '#1F232C'}`,
                            borderRadius: '50%',
                        }}
                    />
                ))}
                <div
                    style={{
                        position: 'absolute',
                        left: '39%',
                        top: '39%',
                        width: '22%',
                        height: '22%',
                        borderRadius: '50%',
                        background: '#11160C',
                    }}
                />
                {STAGES.map((stage, index) => (
                    <span
                        key={stage.label}
                        style={{
                            position: 'absolute',
                            left: '50%',
                            top: `${50 - RADIUS[index]}%`,
                            transform: 'translate(-50%, -50%)',
                            padding: '0 8px',
                            background: '#0C0E13',
                            fontFamily: MONO,
                            fontSize: 10,
                            letterSpacing: '.08em',
                            textTransform: 'uppercase',
                            color: selected?.run?.stage === index ? '#F2F3F5' : '#9BA1AC',
                        }}
                    >
                        {stage.label}
                    </span>
                ))}
                {stars.map(({ app, x, y, opacity }) => (
                    <span
                        key={app.id}
                        aria-hidden="true"
                        title={`${app.name} ${app.version}`}
                        style={{
                            position: 'absolute',
                            left: x,
                            top: y,
                            width: 6,
                            height: 6,
                            margin: '-3px 0 0 -3px',
                            borderRadius: '50%',
                            background: '#C6F24E',
                            opacity,
                        }}
                    />
                ))}
                {dots.map(({ app, x, y }) => {
                    const status = statusOf(app);
                    const on = app.id === selected?.id;

                    return (
                        <button
                            key={app.id}
                            type="button"
                            onClick={() => onSelect(app.id)}
                            aria-pressed={on}
                            aria-label={`${app.name}, ${META[status].label.toLowerCase()} at ${STAGES[app.run?.stage ?? LAST_STAGE].label}`}
                            style={{
                                position: 'absolute',
                                left: x,
                                top: y,
                                width: 44,
                                height: 44,
                                margin: '-22px 0 0 -22px',
                                padding: 0,
                                border: 0,
                                background: 'transparent',
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'center',
                            }}
                        >
                            <span
                                className={status === 'running' ? 'orbit-dot orbit-running' : 'orbit-dot'}
                                style={{
                                    width: 14,
                                    height: 14,
                                    borderRadius: '50%',
                                    background: META[status].color,
                                    outline: `2px solid ${on ? '#F2F3F5' : 'transparent'}`,
                                    outlineOffset: 3,
                                }}
                            />
                            <span
                                style={{
                                    position: 'absolute',
                                    top: 33,
                                    left: '50%',
                                    transform: 'translateX(-50%)',
                                    whiteSpace: 'nowrap',
                                    fontSize: 12,
                                    fontWeight: 500,
                                    color: on ? '#F2F3F5' : '#C9CDD4',
                                }}
                            >
                                {app.name}
                            </span>
                        </button>
                    );
                })}
            </div>
            <p style={{ margin: 0, color: '#9BA1AC' }}>
                Runs start on the outer ring and move inward. The centre holds the {stars.length} apps that are live
                with nothing in flight.
            </p>
            {stars.length > 0 && (
                <details style={{ color: '#9BA1AC' }}>
                    <summary style={{ minHeight: 44, display: 'flex', alignItems: 'center', cursor: 'pointer' }}>
                        Show the {stars.length} live apps
                    </summary>
                    <ul
                        style={{
                            margin: '8px 0 0',
                            padding: 0,
                            listStyle: 'none',
                            display: 'grid',
                            gridTemplateColumns: 'repeat(auto-fill, minmax(min(160px, 100%), 1fr))',
                            gap: 6,
                        }}
                    >
                        {stars.map(({ app }) => (
                            <li key={app.id}>
                                <button
                                    type="button"
                                    onClick={() => onSelect(app.id)}
                                    aria-pressed={app.id === selected?.id}
                                    style={{
                                        display: 'flex',
                                        justifyContent: 'space-between',
                                        gap: 8,
                                        width: '100%',
                                        minHeight: 44,
                                        padding: '0 12px',
                                        border: '1px solid #1C1F27',
                                        borderRadius: 14,
                                        alignItems: 'center',
                                        background: app.id === selected?.id ? '#1A1D25' : 'transparent',
                                        color: '#F2F3F5',
                                        fontSize: 14,
                                    }}
                                >
                                    <span>{app.name}</span>
                                    <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                                        {app.version}
                                    </span>
                                </button>
                            </li>
                        ))}
                    </ul>
                </details>
            )}
        </section>
    );
}

const primaryAction: CSSProperties = {
    flex: '1 1 150px',
    minHeight: 44,
    padding: '0 18px',
    border: 0,
    borderRadius: 999,
    background: '#F2F3F5',
    color: '#07080B',
    fontSize: 14,
    fontWeight: 700,
};

function SelectedApp({ app, now }: { app: FleetApp; now: string }) {
    const { run } = app;
    const { label, color, action } = META[statusOf(app)];
    // A live app has finished its pipeline, so it reads as resting on the last stage's final step.
    const stageIndex = run?.stage ?? LAST_STAGE;
    const stage = STAGES[stageIndex];
    const step = run ? stepOf(run) : 0;
    const steps = run ? stepsOf(run) : stage.steps;
    const manager = run ? managerOf(run) : null;
    const { retrying, retry } = useRetry();
    // A managed run's steps can pass after one fails (GitHub's cleanup steps), so its bar follows each step's state.
    const segmentColor = (index: number): string => {
        const state = manager ? run?.steps[index]?.state : undefined;
        if (state)
            return state === 'passed' ? '#5B6270' : state === 'failed' || state === 'running' ? color : '#23262F';
        return index + 1 < step ? '#5B6270' : index + 1 === step ? color : '#23262F';
    };

    return (
        <section
            aria-label="Selected app"
            style={{
                padding: 28,
                borderRadius: 28,
                background: '#12141A',
                display: 'flex',
                flexDirection: 'column',
                gap: 18,
            }}
        >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                <span
                    style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 8,
                        fontSize: 13,
                        fontWeight: 600,
                        color,
                    }}
                >
                    <span style={{ width: 8, height: 8, borderRadius: '50%', background: color }} />
                    {label}
                </span>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                    #{run?.number ?? app.lastRunNumber} · {age(run?.startedAt ?? app.deployedAt, now)} ago
                </span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <h2 style={{ margin: 0, fontSize: 44, lineHeight: 1, fontWeight: 700, letterSpacing: '-0.02em' }}>
                    {app.name}
                </h2>
                <span style={{ fontFamily: MONO, fontSize: 14, color: '#C9CDD4' }}>
                    {run ? `${run.fromVersion} → ${run.toVersion}` : app.version}
                </span>
            </div>
            <div
                style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 10,
                    padding: 16,
                    borderRadius: 18,
                    background: '#07080B',
                }}
            >
                <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 12 }}>
                    <span style={{ fontFamily: MONO, fontSize: 14 }}>
                        {run
                            ? `${jobName(run)} › ${stepName(run)}`
                            : `${stage.job} › ${stage.steps[stage.steps.length - 1]}`}
                    </span>
                    <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                        {step ? `step ${step} of ${steps.length}` : run ? 'queued' : 'live'}
                    </span>
                </div>
                <div style={{ display: 'flex', gap: 4 }} aria-hidden="true">
                    {steps.map((name, index) => (
                        <span
                            key={`${index}-${name}`}
                            style={{
                                flex: 1,
                                height: 8,
                                borderRadius: 999,
                                background: segmentColor(index),
                            }}
                        />
                    ))}
                </div>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                    {run && manager
                        ? `${workflowName(run)} · run by ${manager}, outside the pipeline`
                        : `${run ? workflowName(run) : stage.workflow} · stage ${stageIndex + 1} of ${STAGES.length}, ${stage.label}`}
                </span>
            </div>
            <p style={{ margin: 0, fontSize: 16, lineHeight: 1.45, color: '#E4E6EA' }}>
                <span style={{ color: '#C6F24E' }}>Agent:</span>{' '}
                {run?.note ?? 'Idle. Watching for patches and new releases'}
            </p>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                {run?.status === 'failed' && run.managedBy === 'dependabot' ? (
                    <a
                        href={dependabotRetry(app.repo, run.reason).url}
                        target="_blank"
                        rel="noreferrer"
                        title={dependabotRetry(app.repo, run.reason).help}
                        style={{
                            ...primaryAction,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxSizing: 'border-box',
                            textDecoration: 'none',
                        }}
                    >
                        Retry in Dependabot
                    </a>
                ) : run && !run.rerunRefusal ? (
                    <button
                        type="button"
                        onClick={run.status === 'failed' ? () => retry(run.id) : undefined}
                        title={run.status === 'failed' ? RERUN_HELP : undefined}
                        disabled={retrying !== null}
                        style={primaryAction}
                    >
                        {retrying !== null ? 'Rerunning…' : action}
                    </button>
                ) : (
                    <Link
                        href={`${designUrl('table')}?panel=start&app=${app.id}`}
                        title={run?.rerunRefusal ? `GitHub won't rerun this run: ${run.rerunRefusal}.` : undefined}
                        style={{
                            ...primaryAction,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxSizing: 'border-box',
                            textDecoration: 'none',
                        }}
                    >
                        {run ? 'Start a new run' : action}
                    </Link>
                )}
                <a
                    href={actionsUrl(app)}
                    target="_blank"
                    rel="noreferrer"
                    style={{
                        flex: '1 1 150px',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        minHeight: 44,
                        boxSizing: 'border-box',
                        padding: '0 18px',
                        border: '1px solid #2E323C',
                        borderRadius: 999,
                        color: '#F2F3F5',
                        textDecoration: 'none',
                        fontWeight: 600,
                    }}
                >
                    Open run on GitHub
                </a>
            </div>
        </section>
    );
}

function WaitingOnYou({ apps, selected, now, onSelect }: SelectionProps & { now: string }) {
    return (
        <section
            style={{
                padding: '24px 28px',
                border: '1px solid #1C1F27',
                borderRadius: 28,
                display: 'flex',
                flexDirection: 'column',
                gap: 4,
            }}
        >
            <h2 style={{ margin: '0 0 8px', fontSize: 18, fontWeight: 600 }}>Waiting on you</h2>
            {apps.map((app) => {
                const { run } = app;
                if (!run) return null;
                const on = app.id === selected?.id;

                return (
                    <button
                        key={app.id}
                        type="button"
                        onClick={() => onSelect(app.id)}
                        aria-pressed={on}
                        style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 12,
                            width: '100%',
                            minHeight: 48,
                            padding: '6px 12px',
                            margin: '0 -12px',
                            boxSizing: 'content-box',
                            border: 0,
                            borderRadius: 14,
                            background: on ? '#1A1D25' : 'transparent',
                            color: '#F2F3F5',
                            textAlign: 'left',
                            fontSize: 14,
                        }}
                    >
                        <span
                            style={{
                                flex: 'none',
                                width: 10,
                                height: 10,
                                borderRadius: '50%',
                                background: META[run.status].color,
                            }}
                        />
                        <span style={{ flex: '0 0 96px', fontWeight: 600 }}>{app.name}</span>
                        <span style={{ flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12, color: '#C9CDD4' }}>
                            {jobName(run)} › {stepName(run)}
                        </span>
                        <span style={{ flex: 'none', fontFamily: MONO, fontSize: 12, color: '#9BA1AC' }}>
                            {age(run.startedAt, now)}
                        </span>
                    </button>
                );
            })}
        </section>
    );
}
