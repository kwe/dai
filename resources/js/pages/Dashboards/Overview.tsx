import { Head, Link } from '@inertiajs/react';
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
    syncLabel,
    workflowName,
} from '@/lib/fleet';
import { RERUN_HELP, dependabotRetry, useRetry } from '@/lib/retry';
import type { AppStatus, DashboardProps, FleetApp, Run } from '@/types/fleet';

interface InFlightApp extends FleetApp {
    run: Run;
}

interface StatusStyle {
    label: string;
    color: string;
    fg: string;
    bg: string;
    action: string;
}

const META: Record<AppStatus, StatusStyle> = {
    failed: { label: 'Failed', color: '#E5503C', fg: '#A82A18', bg: '#FDECEA', action: 'Rerun all failed jobs' },
    approval: { label: 'Needs approval', color: '#F0A81E', fg: '#7A5000', bg: '#FFF1D2', action: 'Approve deploy' },
    running: { label: 'Running', color: '#3B74F0', fg: '#1F4DB8', bg: '#E8EFFD', action: '' },
    queued: { label: 'Queued', color: '#A3A9B4', fg: '#4A505C', bg: '#EEF0F3', action: '' },
    live: { label: 'Live', color: '#35B37E', fg: '#0E6B43', bg: '#E3F4EC', action: '' },
};

const MONO = "'JetBrains Mono', monospace";
const MANROPE = "'Manrope', sans-serif";
const FEED_LENGTH = 5;

const CSS = `
.overview button{font-family:inherit;cursor:pointer}
.overview button:focus-visible,.overview a:focus-visible{outline:2px solid #4338CA;outline-offset:2px}
.overview-lift{transition:transform .18s ease, box-shadow .18s ease}
.overview-lift:hover{transform:translateY(-3px);box-shadow:0 14px 30px rgba(21,23,28,.10)}
.overview-tick{transition:transform .15s ease}
.overview-tick:hover{transform:scaleY(1.35)}
@keyframes overview-breathe{0%,100%{opacity:1}50%{opacity:.35}}
.overview-breathe{animation:overview-breathe 1.8s ease-in-out infinite}
@media (prefers-reduced-motion: reduce){.overview-breathe{animation:none}.overview-lift,.overview-tick{transition:none}}
`;

const navPill: CSSProperties = {
    padding: '9px 16px',
    borderRadius: 999,
    color: '#4A505C',
    textDecoration: 'none',
    fontWeight: 500,
};

const navPillCurrent: CSSProperties = { ...navPill, background: '#FFFFFF', color: '#15171C', fontWeight: 600 };

const sectionTitle: CSSProperties = { margin: 0, fontFamily: MANROPE, fontSize: 22, fontWeight: 700 };

function isInFlight(app: FleetApp): app is InFlightApp {
    return app.run !== null;
}

function needsYou(app: InFlightApp): boolean {
    return app.run.status === 'failed' || app.run.status === 'approval';
}

function mostRecentlyStarted(apps: InFlightApp[]): InFlightApp[] {
    return [...apps].sort((a, b) => Date.parse(b.run.startedAt) - Date.parse(a.run.startedAt)).slice(0, FEED_LENGTH);
}

export default function Overview({ now, syncedAt, apps, design, designs }: DashboardProps) {
    const sorted = sortApps(apps);
    const inFlight = sorted.filter(isInFlight);
    const needs = inFlight.filter(needsYou);
    const moving = inFlight.filter((app) => !needsYou(app));
    const live = sorted.filter((app) => !isInFlight(app));

    return (
        <>
            <Head title="Argus, calm overview" />
            <style>{CSS}</style>

            <div
                className="overview"
                style={{
                    minHeight: '100vh',
                    background: '#F2F3F5',
                    color: '#15171C',
                    fontFamily: "'Inter', system-ui, sans-serif",
                    fontSize: 14,
                    lineHeight: 1.45,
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
                            <rect width="28" height="28" rx="9" fill="#15171C" />
                            <path
                                d="M5 14c2.5-4 5.5-6 9-6s6.500 2 9 6c-2.500 4-5.500 6-9 6s-6.500-2-9-6z"
                                stroke="#fff"
                                strokeWidth="1.6"
                            />
                            <circle cx="14" cy="14" r="2.8" fill="#fff" />
                        </svg>
                        <span style={{ fontFamily: MANROPE, fontSize: 18, fontWeight: 800 }}>Argus</span>
                    </div>
                    <nav
                        aria-label="Views"
                        style={{ display: 'flex', gap: 4, padding: 4, borderRadius: 999, background: '#E6E8EC' }}
                    >
                        <Link href={designUrl('overview')} aria-current="page" style={navPillCurrent}>
                            Overview
                        </Link>
                        <Link href={designUrl('table')} style={navPill}>
                            All apps
                        </Link>
                        <Link href={designUrl('board')} style={navPill}>
                            Runs
                        </Link>
                    </nav>
                    <span style={{ flex: '1 1 20px' }} />
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8, color: '#4A505C' }}>
                        <span
                            className="overview-breathe"
                            style={{ width: 8, height: 8, borderRadius: '50%', background: '#35B37E' }}
                        />
                        {syncLabel(syncedAt, now)}
                    </span>
                    <Link
                        href={`${designUrl('table')}?panel=start`}
                        style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            minHeight: 44,
                            padding: '0 20px',
                            borderRadius: 999,
                            background: '#15171C',
                            color: '#FFFFFF',
                            fontSize: 14,
                            fontWeight: 600,
                            textDecoration: 'none',
                        }}
                    >
                        New run
                    </Link>
                </header>

                <main style={{ padding: '8px 32px 40px', display: 'flex', flexDirection: 'column', gap: 20 }}>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 20 }}>
                        <Summary apps={sorted} waiting={needs.length} />
                        <AgentFeed apps={mostRecentlyStarted(inFlight)} runs={inFlight.length} now={now} />
                    </div>

                    <section style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
                        <h2 style={sectionTitle}>Waiting on you</h2>
                        <div
                            style={{
                                display: 'grid',
                                gridTemplateColumns: 'repeat(auto-fill, minmax(min(300px, 100%), 1fr))',
                                gap: 16,
                            }}
                        >
                            {needs.map((app) => (
                                <NeedCard key={app.id} app={app} now={now} />
                            ))}
                        </div>
                    </section>

                    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'flex-start', gap: 20 }}>
                        <InMotion apps={moving} now={now} />
                        <LiveAndQuiet apps={live} />
                    </div>
                </main>
            </div>

            <DesignSwitcher designs={designs} current={design} />
        </>
    );
}

function Summary({ apps, waiting }: { apps: FleetApp[]; waiting: number }) {
    const counts = countByStatus(apps);

    return (
        <section
            style={{
                flex: '2 1 560px',
                minWidth: 0,
                padding: 32,
                borderRadius: 28,
                background: '#FFFFFF',
                display: 'flex',
                flexDirection: 'column',
                gap: 28,
            }}
        >
            <h1
                style={{
                    margin: 0,
                    fontFamily: MANROPE,
                    fontSize: 52,
                    lineHeight: 1.08,
                    fontWeight: 800,
                    letterSpacing: '-0.02em',
                }}
            >
                {apps.length - waiting} apps are on track.
                <br />
                <span style={{ color: '#4338CA' }}>{waiting} are waiting on you.</span>
            </h1>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                <div
                    role="img"
                    aria-label={`All ${apps.length} apps, one bar each, coloured by status`}
                    style={{ display: 'flex', gap: 'clamp(1px, 0.3vw, 4px)', height: 56, alignItems: 'stretch' }}
                >
                    {apps.map((app) => {
                        const { label, color } = META[statusOf(app)];

                        return (
                            <span
                                key={app.id}
                                className="overview-tick"
                                title={`${app.name}, ${label.toLowerCase()}`}
                                style={{
                                    flex: 1,
                                    minWidth: 1,
                                    borderRadius: 'clamp(1px, 0.4vw, 6px)',
                                    background: color,
                                }}
                            />
                        );
                    })}
                </div>
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px 20px', color: '#4A505C' }}>
                    {STATUS_ORDER.map((status) => (
                        <span key={status} style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
                            <span style={{ width: 10, height: 10, borderRadius: 3, background: META[status].color }} />
                            <span style={{ fontWeight: 600, color: '#15171C' }}>{counts[status]}</span>{' '}
                            {META[status].label.toLowerCase()}
                        </span>
                    ))}
                </div>
            </div>
        </section>
    );
}

function AgentFeed({ apps, runs, now }: { apps: InFlightApp[]; runs: number; now: string }) {
    return (
        <section
            style={{
                flex: '1 1 340px',
                minWidth: 0,
                padding: 28,
                borderRadius: 28,
                background: '#15171C',
                color: '#FFFFFF',
                display: 'flex',
                flexDirection: 'column',
                gap: 18,
            }}
        >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                <h2 style={{ margin: 0, fontFamily: MANROPE, fontSize: 20, fontWeight: 700 }}>
                    What the agent is doing
                </h2>
                <span
                    style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 6,
                        padding: '4px 10px',
                        borderRadius: 999,
                        background: '#262A33',
                        fontSize: 12,
                    }}
                >
                    <span
                        className="overview-breathe"
                        style={{ width: 6, height: 6, borderRadius: '50%', background: '#6EE7B7' }}
                    />
                    {runs} runs
                </span>
            </div>
            <ol
                style={{
                    margin: 0,
                    padding: 0,
                    listStyle: 'none',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 14,
                }}
            >
                {apps.map((app) => (
                    <li key={app.id} style={{ display: 'flex', gap: 12, alignItems: 'flex-start' }}>
                        <span
                            style={{
                                flex: 'none',
                                width: 10,
                                height: 10,
                                marginTop: 5,
                                borderRadius: '50%',
                                background: META[app.run.status].color,
                            }}
                        />
                        <span style={{ flex: 1, minWidth: 0 }}>
                            <span style={{ fontWeight: 600 }}>{app.name}</span>{' '}
                            <span style={{ color: '#C5C9D1' }}>{app.run.note}</span>
                        </span>
                        <span style={{ flex: 'none', fontFamily: MONO, fontSize: 12, color: '#A4AAB5' }}>
                            {age(app.run.startedAt, now)}
                        </span>
                    </li>
                ))}
            </ol>
        </section>
    );
}

const needAction: CSSProperties = {
    flex: '1 1 120px',
    minHeight: 44,
    padding: '0 16px',
    border: 0,
    borderRadius: 999,
    background: '#15171C',
    color: '#FFFFFF',
    fontSize: 14,
    fontWeight: 600,
};

function NeedCard({ app, now }: { app: InFlightApp; now: string }) {
    const { run } = app;
    const { label, fg, bg, action } = META[run.status];
    const { retrying, retry } = useRetry();

    return (
        <article
            className="overview-lift"
            style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 14,
                padding: 22,
                borderRadius: 24,
                background: '#FFFFFF',
            }}
        >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                <span
                    style={{
                        padding: '4px 10px',
                        borderRadius: 999,
                        background: bg,
                        color: fg,
                        fontSize: 12,
                        fontWeight: 600,
                    }}
                >
                    {label}
                </span>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#4A505C' }}>{age(run.startedAt, now)} ago</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                <h3
                    style={{
                        margin: 0,
                        fontFamily: MANROPE,
                        fontSize: 26,
                        fontWeight: 800,
                        letterSpacing: '-0.01em',
                    }}
                >
                    {app.name}
                </h3>
                <span style={{ fontFamily: MONO, fontSize: 13, color: '#4A505C' }}>
                    {run.fromVersion} → {run.toVersion}
                </span>
            </div>
            <div
                style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 4,
                    padding: '12px 14px',
                    borderRadius: 14,
                    background: '#F2F3F5',
                }}
            >
                <span style={{ fontFamily: MONO, fontSize: 13 }}>
                    {jobName(run)} › {stepName(run)}
                </span>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#4A505C' }}>
                    {workflowName(run)} · step {stepOf(run)} of {stepsOf(run).length} · #{run.number}
                </span>
            </div>
            <p style={{ margin: 0, flex: 1, color: '#33383F' }}>{run.note}</p>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                {run.status === 'failed' && run.managedBy === 'dependabot' ? (
                    <a
                        href={dependabotRetry(app.repo, run.reason).url}
                        target="_blank"
                        rel="noreferrer"
                        title={dependabotRetry(app.repo, run.reason).help}
                        style={{
                            ...needAction,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxSizing: 'border-box',
                            textDecoration: 'none',
                        }}
                    >
                        Retry in Dependabot
                    </a>
                ) : run.rerunRefusal ? (
                    <Link
                        href={`${designUrl('table')}?panel=start&app=${app.id}`}
                        title={`GitHub won't rerun this run: ${run.rerunRefusal}.`}
                        style={{
                            ...needAction,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxSizing: 'border-box',
                            textDecoration: 'none',
                        }}
                    >
                        Start a new run
                    </Link>
                ) : (
                    <button
                        type="button"
                        onClick={run.status === 'failed' ? () => retry(run.id) : undefined}
                        title={run.status === 'failed' ? RERUN_HELP : undefined}
                        disabled={retrying !== null}
                        style={needAction}
                    >
                        {retrying !== null ? 'Rerunning…' : action}
                    </button>
                )}
                <a
                    href={actionsUrl(app)}
                    target="_blank"
                    rel="noreferrer"
                    style={{
                        flex: '0 1 auto',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        minHeight: 44,
                        boxSizing: 'border-box',
                        padding: '0 16px',
                        border: '1px solid #D5D8DE',
                        borderRadius: 999,
                        color: '#15171C',
                        textDecoration: 'none',
                        fontWeight: 600,
                    }}
                >
                    View run
                </a>
            </div>
        </article>
    );
}

function InMotion({ apps, now }: { apps: InFlightApp[]; now: string }) {
    return (
        <section
            style={{
                flex: '2 1 560px',
                minWidth: 0,
                padding: 28,
                borderRadius: 28,
                background: '#FFFFFF',
                display: 'flex',
                flexDirection: 'column',
                gap: 6,
            }}
        >
            <div
                style={{
                    display: 'flex',
                    alignItems: 'baseline',
                    justifyContent: 'space-between',
                    gap: 12,
                    paddingBottom: 10,
                }}
            >
                <h2 style={sectionTitle}>In motion</h2>
                <span style={{ color: '#4A505C' }}>{STAGES.map((stage) => stage.label).join(' · ')}</span>
            </div>
            {apps.map((app) => (
                <MotionRow key={app.id} app={app} now={now} />
            ))}
        </section>
    );
}

function MotionRow({ app, now }: { app: InFlightApp; now: string }) {
    const { run } = app;
    const stage = STAGES[run.stage];
    const { label, color, fg } = META[run.status];
    const manager = managerOf(run);
    const steps = stepsOf(run);
    const step = stepOf(run);

    return (
        <div
            style={{
                display: 'flex',
                flexWrap: 'wrap',
                alignItems: 'center',
                gap: '8px 20px',
                padding: '12px 0',
                borderTop: '1px solid #ECEEF1',
            }}
        >
            <div style={{ flex: '0 0 132px', display: 'flex', flexDirection: 'column', gap: 1 }}>
                <span style={{ fontFamily: MANROPE, fontSize: 16, fontWeight: 700 }}>{app.name}</span>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#4A505C' }}>→ {run.toVersion}</span>
            </div>
            {manager ? (
                <div
                    role="img"
                    aria-label={`${manager} job, step ${step} of ${steps.length}`}
                    style={{ flex: '1 1 150px', display: 'flex', gap: 4 }}
                >
                    {run.steps.map((each, index) => (
                        <span
                            key={`${index}-${each.name}`}
                            style={{
                                flex: 1,
                                height: 10,
                                borderRadius: 999,
                                background:
                                    each.state === 'passed'
                                        ? '#15171C'
                                        : each.state === 'failed' || each.state === 'running'
                                          ? color
                                          : '#E6E8EC',
                            }}
                        />
                    ))}
                </div>
            ) : (
                <div
                    role="img"
                    aria-label={`Stage ${run.stage + 1} of ${STAGES.length}, ${stage.label}`}
                    style={{ flex: '1 1 150px', display: 'flex', gap: 4 }}
                >
                    {STAGES.map((each, index) => (
                        <span
                            key={each.label}
                            style={{
                                flex: 1,
                                height: 10,
                                borderRadius: 999,
                                background: index < run.stage ? '#15171C' : index === run.stage ? color : '#E6E8EC',
                            }}
                        />
                    ))}
                </div>
            )}
            <div style={{ flex: '2 1 240px', minWidth: 0, display: 'flex', flexDirection: 'column', gap: 1 }}>
                <span style={{ fontFamily: MONO, fontSize: 13 }}>
                    {jobName(run)} › {stepName(run)}
                </span>
                <span style={{ fontSize: 13, color: '#4A505C' }}>{run.note}</span>
            </div>
            <span style={{ flex: '0 0 96px', textAlign: 'right', fontSize: 12, fontWeight: 600, color: fg }}>
                {label} · {age(run.startedAt, now)}
            </span>
        </div>
    );
}

function LiveAndQuiet({ apps }: { apps: FleetApp[] }) {
    return (
        <section
            style={{
                flex: '1 1 340px',
                minWidth: 0,
                padding: 28,
                borderRadius: 28,
                background: '#E3F4EC',
                display: 'flex',
                flexDirection: 'column',
                gap: 16,
            }}
        >
            <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 12 }}>
                <h2 style={{ ...sectionTitle, color: '#0E4A30' }}>Live and quiet</h2>
                <span style={{ fontFamily: MANROPE, fontSize: 22, fontWeight: 800, color: '#0E4A30' }}>
                    {apps.length}
                </span>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(150px, 1fr))', gap: 8 }}>
                {apps.map((app) => (
                    <div
                        key={app.id}
                        style={{
                            display: 'flex',
                            alignItems: 'baseline',
                            justifyContent: 'space-between',
                            gap: 8,
                            padding: '10px 14px',
                            borderRadius: 14,
                            background: '#FFFFFF',
                        }}
                    >
                        <span style={{ fontWeight: 600 }}>{app.name}</span>
                        <span style={{ fontFamily: MONO, fontSize: 12, color: '#4A505C' }}>{app.version}</span>
                    </div>
                ))}
            </div>
        </section>
    );
}
