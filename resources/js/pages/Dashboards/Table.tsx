import { Head, Link } from '@inertiajs/react';
import { useEffect, useMemo, useState } from 'react';
import type { CSSProperties } from 'react';

import DesignSwitcher, { designUrl } from '@/components/DesignSwitcher';
import { countByStatus, sortApps, STAGES, syncLabel } from '@/lib/fleet';
import type { AppStatus, DashboardProps, StepState } from '@/types/fleet';

import AppDetail from './table/AppDetail';
import { MONO, primaryButton, secondaryButton, STATUS_META, StatusPill, viewOf } from './table/shared';
import type { AppView } from './table/shared';
import StartRunPanel, { DEFAULT_RUN_OPTIONS } from './table/StartRunPanel';
import type { RunOptions } from './table/StartRunPanel';

type Filter = 'all' | AppStatus;
type PanelMode = 'detail' | 'start' | 'multi';

const PAGE_CSS = `
body{margin:0;background:#0E1116}
.fleet-table a{color:#6CB2FF}.fleet-table a:hover{color:#A5D0FF}
.fleet-table button,.fleet-table input{font-family:inherit}
.fleet-table button{cursor:pointer;line-height:normal}
.fleet-table button:focus-visible,.fleet-table a:focus-visible,.fleet-table input:focus-visible{outline:2px solid #6CB2FF;outline-offset:2px}
.fleet-table .t{border-collapse:separate;border-spacing:0;overflow:clip}
.fleet-table .t th{padding:10px 12px;border-bottom:1px solid #232A33;background:#151A21;text-align:left;font-size:11px;font-weight:600;letter-spacing:.06em;text-transform:uppercase;color:#9AA4B2}
.fleet-table .t td{padding:9px 12px;border-bottom:1px solid #1E252E;vertical-align:top}
.fleet-table .t tbody tr:last-child td{border-bottom:0}
`;

const FILTERS: { id: Filter; label: string; color: string }[] = [
    { id: 'all', label: 'All apps', color: '#E6EAF0' },
    { id: 'failed', label: 'Failed, needs a look', color: STATUS_META.failed.color },
    { id: 'approval', label: 'Waiting for approval', color: STATUS_META.approval.color },
    { id: 'running', label: 'Running', color: STATUS_META.running.color },
    { id: 'queued', label: 'Queued', color: STATUS_META.queued.color },
    { id: 'live', label: 'Live, nothing in flight', color: STATUS_META.live.color },
];

const navLink: CSSProperties = {
    padding: '10px 14px',
    borderRadius: 6,
    color: '#9AA4B2',
    textDecoration: 'none',
    fontWeight: 500,
};

export default function Table({ organization, now, syncedAt, apps, design, designs }: DashboardProps) {
    const views = useMemo(() => sortApps(apps).map((app) => viewOf(app, now)), [apps, now]);
    const counts = useMemo(() => countByStatus(apps), [apps]);

    const [filter, setFilter] = useState<Filter>('all');
    const [query, setQuery] = useState('');
    const [mode, setMode] = useState<PanelMode>('detail');
    const [selectedId, setSelectedId] = useState<number | undefined>(
        () => (views.find((view) => view.app.name === 'Hephaestus') ?? views[0])?.app.id,
    );
    const [checked, setChecked] = useState<ReadonlySet<number>>(new Set());
    const [runOptions, setRunOptions] = useState<RunOptions>(DEFAULT_RUN_OPTIONS);

    // Other designs link here with ?panel=start (and &app=<id>); read it after mount so the server render matches.
    useEffect(() => {
        const url = new URL(window.location.href);
        if (url.searchParams.get('panel') !== 'start') return;

        const requested = views.find((view) => String(view.app.id) === url.searchParams.get('app'));
        const target = requested ?? views.find((view) => view.status === 'live');
        if (target) setSelectedId(target.app.id);
        setMode('start');

        // Drop the flags so redirects back here after starting a run don't reopen the panel...
        url.searchParams.delete('panel');
        url.searchParams.delete('app');
        window.history.replaceState(window.history.state, '', url);
    }, []);

    const needle = query.trim().toLowerCase();
    const rows = views.filter(
        (view) =>
            (filter === 'all' || view.status === filter) && (!needle || view.app.name.toLowerCase().includes(needle)),
    );
    const selected = views.find((view) => view.app.id === selectedId) ?? views[0];
    const checkedViews = views.filter((view) => checked.has(view.app.id));

    const toggleChecked = (id: number) => {
        const next = new Set(checked);
        if (!next.delete(id)) next.add(id);
        setChecked(next);
    };

    const openMulti = () => {
        setRunOptions({ ...runOptions, kind: 'patch' });
        setMode('multi');
    };

    const onStarted = (appId: number) => {
        setMode('detail');
        setChecked(new Set());
        setSelectedId(appId);
    };

    return (
        <>
            <div
                className="fleet-table"
                style={{
                    minHeight: '100vh',
                    background: '#0E1116',
                    color: '#E6EAF0',
                    fontFamily: "'Inter', system-ui, sans-serif",
                    fontSize: 13,
                    lineHeight: 1.4,
                }}
            >
                <Head title="Argus deployments, table view" />
                <style>{PAGE_CSS}</style>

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
                        <span style={{ fontSize: 16, fontWeight: 600, letterSpacing: '.01em' }}>Argus</span>
                        <span style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{organization}</span>
                    </div>
                    <nav aria-label="Views" style={{ display: 'flex', gap: 4 }}>
                        <Link
                            href={designUrl('table')}
                            aria-current="page"
                            style={{ ...navLink, background: '#1E252E', color: '#E6EAF0' }}
                        >
                            Table
                        </Link>
                        <Link href={designUrl('board')} style={navLink}>
                            Board
                        </Link>
                    </nav>
                    <div style={{ flex: '1 1 200px', display: 'flex', justifyContent: 'flex-end' }}>
                        <label
                            style={{
                                display: 'flex',
                                alignItems: 'center',
                                gap: 8,
                                width: '100%',
                                maxWidth: 280,
                                height: 40,
                                boxSizing: 'border-box',
                                padding: '0 12px',
                                border: '1px solid #2B333E',
                                borderRadius: 6,
                                background: '#0E1116',
                                color: '#9AA4B2',
                            }}
                        >
                            <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden="true">
                                <circle cx="6" cy="6" r="4.5" stroke="currentColor" strokeWidth="1.5" />
                                <path
                                    d="M9.5 9.5L13 13"
                                    stroke="currentColor"
                                    strokeWidth="1.5"
                                    strokeLinecap="round"
                                />
                            </svg>
                            <input
                                type="search"
                                aria-label="Filter apps by name"
                                placeholder="Filter apps"
                                value={query}
                                onChange={(event) => setQuery(event.target.value)}
                                style={{
                                    flex: 1,
                                    minWidth: 0,
                                    border: 0,
                                    background: 'transparent',
                                    color: '#E6EAF0',
                                    fontSize: 13,
                                    outlineOffset: 6,
                                }}
                            />
                        </label>
                    </div>
                    <button
                        type="button"
                        onClick={() => setMode('start')}
                        style={{ ...primaryButton, minHeight: 40, padding: '0 16px' }}
                    >
                        New run
                    </button>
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
                        <span>Agent active, watching {apps.length - counts.live} runs</span>
                    </div>
                    <span style={{ color: '#9AA4B2', fontSize: 12 }}>{syncLabel(syncedAt, now)}</span>
                </header>

                <main style={{ padding: 24, display: 'flex', flexDirection: 'column', gap: 18 }}>
                    <div>
                        <h1 style={{ margin: 0, fontSize: 22, fontWeight: 600 }}>Deployments</h1>
                        <p style={{ margin: '4px 0 0', color: '#9AA4B2' }}>
                            Every app, the workflow step it is on right now, and what the agent is doing about it.
                        </p>
                    </div>

                    <FilterTiles
                        current={filter}
                        count={(id) => (id === 'all' ? apps.length : counts[id])}
                        onPick={setFilter}
                    />

                    {checkedViews.length > 0 && mode !== 'multi' && (
                        <div
                            style={{
                                display: 'flex',
                                flexWrap: 'wrap',
                                alignItems: 'center',
                                gap: '10px 14px',
                                padding: '8px 8px 8px 14px',
                                border: '1px solid #6CB2FF',
                                borderRadius: 8,
                                background: '#151A21',
                            }}
                        >
                            <span style={{ fontWeight: 600 }}>
                                {checkedViews.length} {checkedViews.length === 1 ? 'app' : 'apps'} selected
                            </span>
                            <span style={{ flex: '1 1 20px' }} />
                            <button
                                type="button"
                                onClick={() => setChecked(new Set())}
                                style={{ ...secondaryButton, minHeight: 40, padding: '0 14px' }}
                            >
                                Clear
                            </button>
                            <button
                                type="button"
                                onClick={openMulti}
                                style={{ ...primaryButton, minHeight: 40, padding: '0 16px' }}
                            >
                                Patch selected
                            </button>
                        </div>
                    )}

                    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'flex-start', gap: 16 }}>
                        <AppsTable
                            rows={rows}
                            selectedId={selected?.app.id}
                            checked={checked}
                            onSelect={setSelectedId}
                            onToggle={toggleChecked}
                        />

                        <aside
                            aria-label="Selected app"
                            style={{
                                flex: '1 1 360px',
                                minWidth: 0,
                                position: 'sticky',
                                top: 16,
                                maxHeight: 'calc(100vh - 32px)',
                                overflowY: 'auto',
                                boxSizing: 'border-box',
                                border: '1px solid #232A33',
                                borderRadius: 8,
                                background: '#151A21',
                                padding: 18,
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 18,
                            }}
                        >
                            {!selected ? (
                                <p style={{ margin: 0, color: '#9AA4B2' }}>No apps yet.</p>
                            ) : mode === 'detail' ? (
                                <AppDetail
                                    view={selected}
                                    onStartRun={() => setMode('start')}
                                    onRedeploy={() => {
                                        setRunOptions({ ...runOptions, kind: 'redeploy' });
                                        setMode('start');
                                    }}
                                />
                            ) : (
                                <StartRunPanel
                                    multi={mode === 'multi'}
                                    targets={mode === 'multi' ? checkedViews : [selected]}
                                    options={runOptions}
                                    onOptionsChange={setRunOptions}
                                    onClose={() => setMode('detail')}
                                    onStarted={onStarted}
                                />
                            )}
                        </aside>
                    </div>
                </main>
            </div>

            <DesignSwitcher designs={designs} current={design} />
        </>
    );
}

interface FilterTilesProps {
    current: Filter;
    count: (id: Filter) => number;
    onPick: (id: Filter) => void;
}

function FilterTiles({ current, count, onPick }: FilterTilesProps) {
    return (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10 }}>
            {FILTERS.map(({ id, label, color }) => {
                const on = id === current;

                return (
                    <button
                        key={id}
                        type="button"
                        onClick={() => onPick(id)}
                        aria-pressed={on}
                        style={{
                            display: 'flex',
                            flexDirection: 'column',
                            alignItems: 'flex-start',
                            gap: 2,
                            minWidth: 150,
                            padding: '10px 14px',
                            borderRadius: 8,
                            border: `1px solid ${on ? color : '#232A33'}`,
                            background: on ? '#1A212B' : '#151A21',
                            color: '#C9D1DB',
                            textAlign: 'left',
                        }}
                    >
                        <span style={{ fontSize: 22, fontWeight: 600, lineHeight: 1.1, color }}>{count(id)}</span>
                        <span style={{ fontSize: 12 }}>{label}</span>
                    </button>
                );
            })}
        </div>
    );
}

interface AppsTableProps {
    rows: AppView[];
    selectedId: number | undefined;
    checked: ReadonlySet<number>;
    onSelect: (id: number) => void;
    onToggle: (id: number) => void;
}

function AppsTable({ rows, selectedId, checked, onSelect, onToggle }: AppsTableProps) {
    return (
        <div
            style={{
                flex: '999 1 640px',
                minWidth: 0,
                border: '1px solid #232A33',
                borderRadius: 8,
                overflowX: 'auto',
                background: '#11151B',
            }}
        >
            <table className="t" style={{ width: '100%', minWidth: 1000 }}>
                <thead>
                    <tr>
                        <th scope="col" style={{ width: '4%' }}>
                            <br />
                        </th>
                        <th scope="col" style={{ width: '13%' }}>
                            App
                        </th>
                        <th scope="col" style={{ width: '10%' }}>
                            Status
                        </th>
                        <th scope="col" style={{ width: '13%' }}>
                            Stage
                        </th>
                        <th scope="col" style={{ width: '18%' }}>
                            Job and step
                        </th>
                        <th scope="col" style={{ width: '25%' }}>
                            Agent
                        </th>
                        <th scope="col" style={{ width: '11%' }}>
                            Version
                        </th>
                        <th scope="col" style={{ width: '6%' }}>
                            Age
                        </th>
                    </tr>
                </thead>
                <tbody>
                    {rows.map((view) => (
                        <AppRow
                            key={view.app.id}
                            view={view}
                            selected={view.app.id === selectedId}
                            checked={checked.has(view.app.id)}
                            onSelect={() => onSelect(view.app.id)}
                            onToggle={() => onToggle(view.app.id)}
                        />
                    ))}
                </tbody>
            </table>
            {rows.length === 0 && (
                <p style={{ margin: 0, padding: 24, color: '#9AA4B2' }}>No apps match this filter.</p>
            )}
        </div>
    );
}

interface AppRowProps {
    view: AppView;
    selected: boolean;
    checked: boolean;
    onSelect: () => void;
    onToggle: () => void;
}

function AppRow({ view, selected, checked, onSelect, onToggle }: AppRowProps) {
    const { app, meta, live, stage } = view;
    const progress = view.step > 0 ? `step ${view.step} of ${view.steps.length}` : 'queued';

    return (
        <tr style={{ background: selected ? '#1A212B' : 'transparent' }}>
            <td style={{ paddingRight: 0 }}>
                <input
                    type="checkbox"
                    aria-label={`Select ${app.name}`}
                    checked={checked}
                    onChange={onToggle}
                    style={{ width: 16, height: 16, margin: '10px 0 0', accentColor: '#6CB2FF' }}
                />
            </td>
            <th
                scope="row"
                style={{
                    padding: '5px 12px',
                    borderBottom: '1px solid #1E252E',
                    background: 'transparent',
                    textTransform: 'none',
                    letterSpacing: 0,
                    verticalAlign: 'top',
                }}
            >
                <button
                    type="button"
                    onClick={onSelect}
                    aria-pressed={selected}
                    style={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'flex-start',
                        gap: 1,
                        width: '100%',
                        minHeight: 44,
                        padding: '4px 0',
                        border: 0,
                        background: 'transparent',
                        textAlign: 'left',
                        color: '#E6EAF0',
                    }}
                >
                    <span style={{ fontSize: 14, fontWeight: 600 }}>{app.name}</span>
                    <span style={{ fontFamily: MONO, fontSize: 11, fontWeight: 400, color: '#9AA4B2' }}>
                        {app.repo}
                    </span>
                </button>
            </th>
            <td>
                <StatusPill meta={meta} />
            </td>
            <td>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingTop: 5 }}>
                    <StageBar view={view} />
                    <span style={{ fontSize: 12, color: '#C9D1DB' }}>{view.manager ?? stage.label}</span>
                </div>
            </td>
            <td>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                    <span style={{ fontFamily: MONO, fontSize: 12, color: '#E6EAF0' }}>
                        {live ? 'deploy-prod › verify health' : `${view.jobName} › ${view.stepName ?? 'not started'}`}
                    </span>
                    <span style={{ fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>
                        {live ? stage.workflow : view.workflow} · {live ? 'passed' : progress} · #{view.runNumber}
                    </span>
                </div>
            </td>
            <td style={{ color: '#C9D1DB' }}>{view.note}</td>
            <td>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 2, fontFamily: MONO, fontSize: 12 }}>
                    <span>{view.versionFrom}</span>
                    <span style={{ color: live ? '#9AA4B2' : meta.color }}>
                        {live ? 'in production' : `→ ${view.versionTo}`}
                    </span>
                </div>
            </td>
            <td style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>{view.age}</td>
        </tr>
    );
}

function StageBar({ view }: { view: AppView }) {
    if (view.manager) return <StepBar view={view} />;

    const segmentColor = (index: number): string => {
        if (view.live) return '#2F6B55';
        if (index < view.stageIndex) return '#5B6675';
        return index === view.stageIndex ? view.meta.color : '#232A33';
    };

    return (
        <div
            style={{ display: 'flex', gap: 3 }}
            role="img"
            aria-label={
                view.live
                    ? 'All six stages passed'
                    : `Stage ${view.stageIndex + 1} of ${STAGES.length}, ${view.stage.label}`
            }
        >
            {STAGES.map((stage, index) => (
                <span
                    key={stage.job}
                    style={{ flex: 1, height: 6, borderRadius: 2, background: segmentColor(index) }}
                />
            ))}
        </div>
    );
}

/** A managed run has no pipeline stages, so its bar shows GitHub's steps for the job instead. */
function StepBar({ view }: { view: AppView }) {
    const segmentColor = (state: StepState): string => {
        if (state === 'failed' || state === 'running') return view.meta.color;
        return state === 'passed' ? '#5B6675' : '#232A33';
    };

    return (
        <div
            style={{ display: 'flex', gap: 3 }}
            role="img"
            aria-label={`${view.manager} job, step ${view.step} of ${view.steps.length}`}
        >
            {view.githubSteps.map((step, index) => (
                <span
                    key={`${index}-${step.name}`}
                    style={{ flex: 1, height: 6, borderRadius: 2, background: segmentColor(step.state) }}
                />
            ))}
        </div>
    );
}
