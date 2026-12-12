import { Head, Link } from '@inertiajs/react';
import type { CSSProperties } from 'react';

import DesignSwitcher, { designUrl } from '@/components/DesignSwitcher';
import { STAGES, STATUS_ORDER, age, countByStatus, sortApps, statusOf, stepName, syncLabel } from '@/lib/fleet';
import type { Stage } from '@/lib/fleet';
import type { AppStatus, DashboardProps, FleetApp, Run } from '@/types/fleet';

interface InFlightApp extends FleetApp {
    run: Run;
}

const META: Record<AppStatus, { label: string; legend: string; color: string }> = {
    failed: { label: 'Failed', legend: 'failed', color: '#FF8A7A' },
    approval: { label: 'Waiting', legend: 'waiting for approval', color: '#F2C14E' },
    running: { label: 'Running', legend: 'running', color: '#6CB2FF' },
    queued: { label: 'Queued', legend: 'queued', color: '#A7B0BD' },
    live: { label: 'Idle', legend: 'live', color: '#5BD6A0' },
};

const MONO = "'JetBrains Mono', monospace";

const CSS = `
.board a:focus-visible{outline:2px solid #6CB2FF;outline-offset:2px}
`;

const navLink: CSSProperties = {
    padding: '10px 14px',
    borderRadius: 6,
    color: '#9AA4B2',
    textDecoration: 'none',
    fontWeight: 500,
};

const navLinkCurrent: CSSProperties = { ...navLink, background: '#1E252E', color: '#E6EAF0' };

function isInFlight(app: FleetApp): app is InFlightApp {
    return app.run !== null;
}

export default function Board({ organization, now, syncedAt, apps, design, designs }: DashboardProps) {
    const inFlight = sortApps(apps).filter(isInFlight);
    const live = apps.filter((app) => !isInFlight(app)).sort((a, b) => a.name.localeCompare(b.name));
    const counts = countByStatus(apps);

    return (
        <>
            <Head title="Dai deployments, stage board" />
            <style>{CSS}</style>

            <div
                className="board"
                style={{
                    minHeight: '100vh',
                    background: '#0E1116',
                    color: '#E6EAF0',
                    fontFamily: "'Inter', system-ui, sans-serif",
                    fontSize: 13,
                    lineHeight: 1.4,
                }}
            >
                <header
                    style={{
                        display: 'flex',
                        flexWrap: 'wrap',
                        alignItems: 'center',
                        gap: '12px 20px',
                        padding: '12px 24px',
                        borderBottom: '1px solid #232A33',
                        background: '#11151B',
                    }}
                >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                        <svg width="26" height="26" viewBox="0 0 26 26" fill="none" aria-hidden="true">
                            <path
                                d="M2 13c3-5 7-7.5 11-7.5S21 8 24 13c-3 5-7 7.5-11 7.5S5 18 2 13z"
                                stroke="#F2C14E"
                                strokeWidth="1.8"
                            />
                            <circle cx="13" cy="13" r="3.6" fill="#F2C14E" />
                        </svg>
                        <span style={{ fontSize: 16, fontWeight: 600, letterSpacing: '.01em' }}>Dai</span>
                        <span style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{organization}</span>
                    </div>
                    <nav aria-label="Views" style={{ display: 'flex', gap: 4 }}>
                        <Link href={designUrl('table')} style={navLink}>
                            Table
                        </Link>
                        <Link href={designUrl('board')} aria-current="page" style={navLinkCurrent}>
                            Board
                        </Link>
                    </nav>
                    <div style={{ flex: '1 1 40px' }} />
                    <div
                        style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 8,
                            padding: '8px 12px',
                            border: '1px solid #2B333E',
                            borderRadius: 999,
                        }}
                    >
                        <span style={{ width: 8, height: 8, borderRadius: '50%', background: '#5BD6A0' }} />
                        <span>Agent active, watching {inFlight.length} runs</span>
                    </div>
                    <span style={{ color: '#9AA4B2', fontSize: 12 }}>{syncLabel(syncedAt, now)}</span>
                </header>

                <main style={{ padding: 24, display: 'flex', flexDirection: 'column', gap: 20 }}>
                    <div
                        style={{
                            display: 'flex',
                            flexWrap: 'wrap',
                            alignItems: 'flex-end',
                            justifyContent: 'space-between',
                            gap: '12px 24px',
                        }}
                    >
                        <div>
                            <h1 style={{ margin: 0, fontSize: 22, fontWeight: 600 }}>Deployments by stage</h1>
                            <p style={{ margin: '4px 0 0', color: '#9AA4B2' }}>
                                Apps move left to right. Each card shows the job and step the run is on and what the
                                agent is doing.
                            </p>
                        </div>
                        <div
                            style={{
                                display: 'flex',
                                flexWrap: 'wrap',
                                gap: '8px 16px',
                                fontSize: 12,
                                color: '#C9D1DB',
                            }}
                        >
                            {STATUS_ORDER.map((status) => (
                                <span key={status} style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                                    <span
                                        style={{
                                            width: 8,
                                            height: 8,
                                            borderRadius: '50%',
                                            background: META[status].color,
                                        }}
                                    />
                                    {counts[status]} {META[status].legend}
                                </span>
                            ))}
                        </div>
                    </div>

                    <div
                        style={{
                            display: 'grid',
                            gridTemplateColumns: 'repeat(auto-fit, minmax(210px, 1fr))',
                            gap: 12,
                            alignItems: 'start',
                        }}
                    >
                        {STAGES.map((stage, index) => (
                            <StageColumn
                                key={stage.label}
                                stage={stage}
                                apps={inFlight.filter((app) => app.run.stage === index)}
                                now={now}
                            />
                        ))}
                    </div>

                    <LiveApps apps={live} />
                </main>
            </div>

            <DesignSwitcher designs={designs} current={design} />
        </>
    );
}

function StageColumn({ stage, apps, now }: { stage: Stage; apps: InFlightApp[]; now: string }) {
    return (
        <section
            style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 10,
                minWidth: 0,
                padding: 10,
                border: '1px solid #1E252E',
                borderRadius: 10,
                background: '#11151B',
            }}
        >
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2, padding: '2px 2px 4px' }}>
                <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 8 }}>
                    <h2 style={{ margin: 0, fontSize: 13, fontWeight: 600 }}>{stage.label}</h2>
                    <span style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{apps.length}</span>
                </div>
                <span style={{ fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>Workflow runs</span>
            </div>
            {apps.map((app) => (
                <RunCard key={app.id} app={app} stage={stage} now={now} />
            ))}
        </section>
    );
}

function RunCard({ app, stage, now }: { app: InFlightApp; stage: Stage; now: string }) {
    const { run } = app;
    const { label, color } = META[statusOf(app)];
    const progress = run.step ? `step ${run.step} of ${stage.steps.length}` : 'queued';

    return (
        <article
            style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                padding: 12,
                border: '1px solid #232A33',
                borderTop: `2px solid ${color}`,
                borderRadius: 8,
                background: '#151A21',
            }}
        >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <h3 style={{ margin: 0, fontSize: 14, fontWeight: 600 }}>{app.name}</h3>
                <span style={{ fontSize: 12, fontWeight: 500, color }}>{label}</span>
            </div>
            <div style={{ fontFamily: MONO, fontSize: 12 }}>
                {run.fromVersion} <span style={{ color }}>→ {run.toVersion}</span>
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                <span style={{ fontFamily: MONO, fontSize: 12 }}>{stepName(run)}</span>
                <div style={{ display: 'flex', gap: 3 }} aria-hidden="true">
                    {!app.github &&
                        stage.steps.map((step, index) => (
                            <span
                                key={step}
                                style={{
                                    flex: 1,
                                    height: 5,
                                    borderRadius: 2,
                                    background:
                                        index + 1 < run.step ? '#5B6675' : index + 1 === run.step ? color : '#232A33',
                                }}
                            />
                        ))}
                </div>
                <span style={{ fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>
                    {app.github ? (run.job ?? 'Job pending') : progress} · #{run.number} · {age(run.startedAt, now)}
                </span>
            </div>
            <p style={{ margin: 0, fontSize: 12, color: '#C9D1DB' }}>{run.note}</p>
        </article>
    );
}

function LiveApps({ apps }: { apps: FleetApp[] }) {
    return (
        <section style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            <div style={{ display: 'flex', alignItems: 'baseline', gap: 10 }}>
                <h2 style={{ margin: 0, fontSize: 13, fontWeight: 600 }}>Idle, nothing in flight</h2>
                <span style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{apps.length}</span>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))', gap: 8 }}>
                {apps.map((app) => (
                    <div
                        key={app.id}
                        style={{
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 8,
                            minWidth: 0,
                            padding: '10px 12px',
                            border: '1px solid #1E252E',
                            borderRadius: 8,
                            background: '#11151B',
                        }}
                    >
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8, fontWeight: 500 }}>
                            <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#5BD6A0' }} />
                            {app.name}
                        </span>
                        <span style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{app.version}</span>
                    </div>
                ))}
            </div>
        </section>
    );
}
