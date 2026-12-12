import { router } from '@inertiajs/react';
import { useState } from 'react';
import type { FleetApp } from '@/types/fleet';
import { age } from '@/lib/fleet';
import { secondaryButton, sectionHeading } from './shared';

export function Environments({ apps }: { apps: FleetApp[] }) {
    const names = [...new Set(apps.flatMap((a) => Object.keys(a.snapshot?.environments ?? {})))];
    if (!names.length) return null;
    return (
        <details className="rounded-lg border border-slate-700 p-4">
            <summary className="cursor-pointer font-semibold">Compare environments</summary>
            <div className="mt-4 overflow-auto">
                <table className="w-full text-left text-sm">
                    <thead>
                        <tr>
                            <th>Repository</th>
                            {names.map((name) => (
                                <th key={name}>{name}</th>
                            ))}
                        </tr>
                    </thead>
                    <tbody>
                        {apps.map((app) => (
                            <tr key={app.id} className="border-t border-slate-700">
                                <td className="py-2">{app.repo}</td>
                                {names.map((name) => {
                                    const sha = app.snapshot?.environments[name];
                                    const diff = sha && app.sha && sha !== app.sha;
                                    return (
                                        <td key={name} className="font-mono">
                                            {sha ? (
                                                <a
                                                    target="_blank"
                                                    rel="noreferrer"
                                                    className={
                                                        diff ? 'text-amber-300 underline' : 'text-blue-300 underline'
                                                    }
                                                    href={
                                                        'https://github.com/' +
                                                        app.repo +
                                                        (diff ? '/compare/' + app.sha + '...' + sha : '/commit/' + sha)
                                                    }
                                                >
                                                    {sha.slice(0, 7)}
                                                    {diff ? ' · diff' : ''}
                                                </a>
                                            ) : sha === null ? (
                                                'Unknown'
                                            ) : (
                                                '—'
                                            )}
                                        </td>
                                    );
                                })}
                            </tr>
                        ))}
                    </tbody>
                </table>
            </div>
            <p className="mt-3 text-xs text-slate-400">
                Select a differing revision to review commits and file changes against production on GitHub.
            </p>
        </details>
    );
}

export function RepositoryDetail({ app, now }: { app: FleetApp; now: string }) {
    const [sending, setSending] = useState(false);
    const data = app.snapshot;
    if (!data) return null;
    const previous = data.previous;
    function rollback() {
        if (!previous || sending || !window.confirm('Roll back ' + app.repo + ' to ' + previous + ' in production?'))
            return;
        setSending(true);
        router.post(
            '/runs',
            {
                app_ids: [app.id],
                kind: 'redeploy',
                target: 'production',
                rollback_sha: previous,
                auto_retry: false,
                auto_merge: false,
                requires_approval: true,
                replace_in_flight: false,
            },
            { preserveScroll: true, onFinish: () => setSending(false) },
        );
    }
    return (
        <section className="grid gap-3 text-sm">
            <h3 style={sectionHeading}>
                {data.name ?? app.name} · {data.production}
            </h3>
            <p className="text-xs text-slate-400">
                Last repository sync {age(data.syncedAt, now)} ago {data.requiresApproval && '· Approval required'}
            </p>
            {app.health && (
                <section className="rounded-md border border-slate-700 p-3">
                    <h3 style={sectionHeading}>Deployment health</h3>
                    <p className="my-1 text-xs text-slate-400">
                        Observed {new Date(app.health.observed * 1000).toISOString()}
                    </p>
                    {Date.parse(now) / 1000 - app.health.observed > 600 ? (
                        <p className="text-amber-300">Stale readings · health unknown</p>
                    ) : (
                        <>
                            {app.health.check !== null && (
                                <p className={app.health.check ? 'text-green-300' : 'text-red-300'}>
                                    HTTP check · {app.health.check ? 'passed' : 'failed'}
                                </p>
                            )}
                            {app.health.alarms.map((a) => (
                                <p key={a.name} className={a.state === 'ALARM' ? 'text-red-300' : 'text-slate-200'}>
                                    {a.name} · {a.state}
                                </p>
                            ))}
                            {app.health.metrics.map((m) => (
                                <p key={m.name}>
                                    {m.name} · {m.value === null ? 'No data' : m.value.toFixed(2) + ' ' + m.unit}
                                </p>
                            ))}
                        </>
                    )}
                </section>
            )}
            {data.healthUrl && (
                <a className="text-blue-300 underline" target="_blank" rel="noreferrer" href={data.healthUrl}>
                    Open application health check
                </a>
            )}
            {previous && app.canRun && !app.run && (
                <button type="button" disabled={sending} onClick={rollback} style={secondaryButton}>
                    Roll back to {previous.slice(0, 7)}
                </button>
            )}
            <h3 style={sectionHeading}>Recent workflows</h3>
            {data.history.length === 0 && <p>No runs recorded.</p>}
            {data.history.map((run) => {
                const seconds =
                    run.ended &&
                    run.started &&
                    run.status &&
                    !['in_progress', 'queued', 'waiting', 'pending', 'requested'].includes(run.status)
                        ? Math.round((Date.parse(run.ended) - Date.parse(run.started)) / 1000)
                        : null;
                return (
                    <a
                        href={run.url}
                        key={run.id}
                        target="_blank"
                        rel="noreferrer"
                        className="grid gap-1 rounded-md border border-slate-700 p-3 hover:border-blue-400"
                    >
                        <span>
                            {run.name} #{run.number} · {run.status}
                        </span>
                        <span className="text-xs text-slate-400">
                            {run.branch} · {run.sha.slice(0, 7)}{' '}
                            {seconds !== null && seconds >= 0 && '· ~' + seconds + 's'}
                        </span>
                        {run.failure && <span className="text-red-300">Failed at {run.failure}</span>}
                        <span className="text-xs text-blue-300">View jobs and logs ↗</span>
                    </a>
                );
            })}
        </section>
    );
}
