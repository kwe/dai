import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import type { CSSProperties, ReactNode } from 'react';

import { nextMinor, nextPatch, STAGES } from '@/lib/fleet';
import type { Stage } from '@/lib/fleet';
import type { RunKind, RunTarget, SharedProps } from '@/types/fleet';

import { jobList, MONO, primaryButton, secondaryButton, sectionHeading } from './shared';
import type { AppView } from './shared';

export interface RunOptions {
    kind: RunKind;
    target: RunTarget;
    /** Index into the "Version to deploy" choices. */
    ref: number;
    autoRetry: boolean;
    autoMerge: boolean;
    requiresApproval: boolean;
}

export const DEFAULT_RUN_OPTIONS: RunOptions = {
    kind: 'patch',
    target: 'production',
    ref: 0,
    autoRetry: true,
    autoMerge: false,
    requiresApproval: true,
};

interface Props {
    /** False: one run for `targets[0]`. True: one run per live app in `targets`. */
    multi: boolean;
    targets: AppView[];
    options: RunOptions;
    onOptionsChange: (options: RunOptions) => void;
    onClose: () => void;
    onStarted: (appId: number) => void;
}

interface DeployRef {
    label: string;
    hint: string;
    version: string;
    gitRef: string;
}

const VERBS: Record<RunKind, string> = { patch: 'Patch', deploy: 'Deploy', redeploy: 'Redeploy' };

const legend: CSSProperties = { ...sectionHeading, padding: 0, marginBottom: 8 };
const fieldset: CSSProperties = { margin: 0, padding: 0, border: 0, minWidth: 0 };

export default function StartRunPanel({ multi, targets, options, onOptionsChange, onClose, onStarted }: Props) {
    const [width, setWidth] = useState(3);
    const [canary, setCanary] = useState(1);
    const [processing, setProcessing] = useState(false);
    const [errors, setErrors] = useState<string[]>([]);

    const { live } = usePage<SharedProps>().props;
    const subject = multi ? null : targets[0];
    const runnable = targets.filter(
        (target) => target.app.canRun && (!multi || target.live) && (options.kind !== 'redeploy' || !!target.app.sha),
    );
    const kind: RunKind = !live && multi && options.kind === 'deploy' ? 'patch' : options.kind;
    const target: RunTarget = kind !== 'patch' && options.target === 'pull_request' ? 'staging' : options.target;
    const refs = subject ? deployRefs(subject, live) : [];
    const chosenRef = kind === 'deploy' ? (refs[options.ref] ?? refs[0]) : undefined;
    const plan = dispatchPlan(kind, target, options.requiresApproval);
    const blocked = subject !== null && !subject.live;

    const set = (changes: Partial<RunOptions>) => onOptionsChange({ ...options, ...changes });

    const versionAfter = (view: AppView): string =>
        kind === 'patch'
            ? live
                ? 'workflow decides'
                : nextPatch(view.versionFrom)
            : (chosenRef?.version ?? view.versionFrom);

    const start = () => {
        const first = runnable[0];
        if (!first) return;
        if (
            blocked &&
            subject &&
            !window.confirm(
                `Start a replacement for ${subject.app.repo} and cancel run #${subject.runNumber} once GitHub accepts it?`,
            )
        )
            return;

        router.post(
            '/runs',
            {
                app_ids: runnable.map((view) => view.app.id),
                ...(live && multi ? { concurrency: width, canary } : {}),
                replace_in_flight: blocked,
                replace_run_id: blocked ? subject?.app.run?.id : null,
                kind,
                target: kind === 'redeploy' ? 'production' : target,
                git_ref: chosenRef?.gitRef ?? null,
                auto_retry: !live && options.autoRetry,
                auto_merge: options.autoMerge,
                requires_approval: options.requiresApproval,
            },
            {
                preserveScroll: true,
                onStart: () => {
                    setProcessing(true);
                    setErrors([]);
                },
                onSuccess: () => onStarted(first.app.id),
                onError: (failures) => setErrors(Object.values(failures)),
                onFinish: () => setProcessing(false),
            },
        );
    };

    const policyConflict =
        (kind === 'redeploy' || target === 'production') &&
        !options.requiresApproval &&
        runnable.some((v) => v.app.snapshot?.requiresApproval);
    const disabled =
        (live && multi && (width < 1 || width > 20 || canary < 0 || canary > Math.min(width, runnable.length))) ||
        policyConflict ||
        processing ||
        runnable.length === 0;
    const skipped = targets.length - runnable.length;

    return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
            <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12 }}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0 }}>
                    <h2 style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>
                        {subject
                            ? `Start a run for ${subject.app.name}`
                            : `${VERBS[kind]} ${targets.length} ${targets.length === 1 ? 'app' : 'apps'}`}
                    </h2>
                    <div style={{ fontFamily: MONO, fontSize: 12, color: '#9AA4B2' }}>
                        {subject
                            ? `${subject.app.repo} · ${subject.versionFrom} in production`
                            : `${runnable.length} will start, ${skipped} skipped`}
                    </div>
                </div>
                <button
                    type="button"
                    aria-label="Close"
                    onClick={onClose}
                    style={{
                        flex: 'none',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        width: 44,
                        height: 44,
                        margin: '-8px -8px 0 0',
                        border: 0,
                        borderRadius: 6,
                        background: 'transparent',
                        color: '#9AA4B2',
                    }}
                >
                    <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden="true">
                        <path d="M2 2l10 10M12 2L2 12" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
                    </svg>
                </button>
            </div>

            {subject && blocked && (
                <div role="status" style={notice('#F2C14E', '#1C1A12')}>
                    Run #{subject.runNumber} is in flight at {subject.jobName}
                    {subject.stepName ? ` › ${subject.stepName}` : ''}. The previous run is cancelled only after
                    dispatch succeeds.
                </div>
            )}

            {!runnable.length && <p role="status">No writable targets available for this operation.</p>}
            {policyConflict && (
                <p role="alert">Enable production approval to satisfy the selected repository policies.</p>
            )}
            {errors.length > 0 && (
                <div role="alert" style={notice('#FF8A7A', '#1F1513')}>
                    {errors.map((error) => (
                        <div key={error}>{error}</div>
                    ))}
                </div>
            )}

            {multi && live && (
                <fieldset style={fieldset}>
                    <legend style={legend}>Rollout groups</legend>
                    <label>
                        Max concurrent runs{' '}
                        <input
                            className="w-14 rounded bg-slate-800 p-1"
                            type="number"
                            min={1}
                            max={20}
                            value={width}
                            onChange={(e) => setWidth(Number(e.target.value))}
                        />
                    </label>
                    <label>
                        Canary size{' '}
                        <input
                            className="w-14 rounded bg-slate-800 p-1"
                            type="number"
                            min={0}
                            max={Math.min(width, runnable.length)}
                            value={canary}
                            onChange={(e) => setCanary(Number(e.target.value))}
                        />
                    </label>
                    <p className="text-sm text-slate-300">
                        First group ·{' '}
                        {runnable
                            .slice(0, canary || width)
                            .map((v) => v.app.repo)
                            .join(', ')}
                        . Later groups wait for every run to succeed. A failure stops the batch.
                    </p>
                </fieldset>
            )}
            <fieldset style={fieldset}>
                <legend style={legend}>What to run</legend>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    <RadioCard
                        name="run-kind"
                        checked={kind === 'patch'}
                        onChange={() => set({ kind: 'patch' })}
                        label="Patch"
                        hint="The agent finds pending updates, applies them and opens a pull request"
                    />
                    {(!multi || live) && (
                        <RadioCard
                            name="run-kind"
                            checked={kind === 'deploy'}
                            onChange={() => set({ kind: 'deploy' })}
                            label={multi ? 'Deploy default branches' : 'Deploy a version'}
                            hint="Build and ship a tag, a branch or a commit"
                        />
                    )}
                    <RadioCard
                        name="run-kind"
                        checked={kind === 'redeploy'}
                        onChange={() => set({ kind: 'redeploy' })}
                        label="Redeploy current"
                        hint="Use the verified production commit again"
                    />
                </div>
            </fieldset>

            {kind === 'deploy' && !multi && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <h3 style={sectionHeading}>Version to deploy</h3>
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                        {refs.map((ref, index) => (
                            <button
                                key={ref.label}
                                type="button"
                                onClick={() => set({ ref: index })}
                                aria-pressed={ref === chosenRef}
                                style={{
                                    display: 'flex',
                                    flexDirection: 'column',
                                    alignItems: 'flex-start',
                                    gap: 2,
                                    minHeight: 44,
                                    padding: '6px 12px',
                                    border: `1px solid ${ref === chosenRef ? '#6CB2FF' : '#232A33'}`,
                                    borderRadius: 6,
                                    background: '#11151B',
                                    color: '#E6EAF0',
                                    textAlign: 'left',
                                }}
                            >
                                <span style={{ fontFamily: MONO, fontSize: 12 }}>{ref.label}</span>
                                <span style={{ fontSize: 11, color: '#9AA4B2' }}>{ref.hint}</span>
                            </button>
                        ))}
                    </div>
                </div>
            )}

            {kind !== 'redeploy' && (
                <fieldset style={fieldset}>
                    <legend style={legend}>How far it goes</legend>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                        {kind === 'patch' && (
                            <RadioCard
                                name="run-far"
                                checked={target === 'pull_request'}
                                onChange={() => set({ target: 'pull_request' })}
                                label="Stop at the pull request"
                                hint="Nothing is built or deployed"
                            />
                        )}
                        <RadioCard
                            name="run-far"
                            checked={target === 'staging'}
                            onChange={() => set({ target: 'staging' })}
                            label="Through staging"
                            hint="Build, test and deploy to staging, then stop"
                        />
                        <RadioCard
                            name="run-far"
                            checked={target === 'production'}
                            onChange={() => set({ target: 'production' })}
                            label="Through to production"
                            hint={
                                options.requiresApproval
                                    ? 'Waits at the approval gate first'
                                    : 'No approval gate, goes straight out'
                            }
                        />
                    </div>
                </fieldset>
            )}

            <fieldset style={fieldset}>
                <legend style={legend}>What the agent may do</legend>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                    {!live && (
                        <Permission
                            checked={options.autoRetry}
                            onChange={() => set({ autoRetry: !options.autoRetry })}
                            label="Retry failed jobs"
                            hint="Up to 3 times, then it stops and tells you"
                        />
                    )}
                    <Permission
                        checked={options.autoMerge}
                        onChange={() => set({ autoMerge: !options.autoMerge })}
                        label="Merge the patch PR when checks pass"
                        hint="Otherwise it waits for a person to merge"
                    />
                    <Permission
                        checked={options.requiresApproval}
                        onChange={() => set({ requiresApproval: !options.requiresApproval })}
                        label="Require approval before production"
                        hint="Uses the production environment gate on GitHub"
                    />
                </div>
            </fieldset>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <h3 style={sectionHeading}>What will be dispatched</h3>
                <div style={{ fontFamily: MONO, fontSize: 12, color: '#C9D1DB' }}>
                    {subject
                        ? `${subject.app.repo} · ref ${chosenRef?.gitRef ?? subject.app.defaultBranch} · started by you`
                        : `On ${runnable.length} repos · default branches · started by you`}
                </div>
                {!live && <DispatchPlan plan={plan} />}
                {subject ? (
                    <div style={{ fontFamily: MONO, fontSize: 14 }}>
                        {subject.versionFrom} → {versionAfter(subject)}
                        {kind === 'redeploy' ? ' (production commit)' : ''}
                    </div>
                ) : (
                    <ul
                        style={{
                            margin: 0,
                            padding: 0,
                            listStyle: 'none',
                            display: 'flex',
                            flexDirection: 'column',
                            gap: 6,
                        }}
                    >
                        {targets.map((view) => (
                            <li key={view.app.id} style={{ display: 'flex', alignItems: 'baseline', gap: 10 }}>
                                <span style={{ width: 96, fontWeight: 500 }}>{view.app.name}</span>
                                <span
                                    style={{ flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12, color: '#C9D1DB' }}
                                >
                                    {view.versionFrom} → {versionAfter(view)}
                                </span>
                                <span style={{ fontSize: 12, color: view.live ? '#5BD6A0' : '#F2C14E' }}>
                                    {runnable.includes(view) ? 'will start' : 'skipped'}
                                </span>
                            </li>
                        ))}
                    </ul>
                )}
            </div>

            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
                <button
                    type="button"
                    onClick={start}
                    disabled={disabled}
                    style={{
                        ...primaryButton,
                        flex: '2 1 180px',
                        opacity: disabled ? 0.55 : 1,
                        cursor: disabled ? 'not-allowed' : undefined,
                    }}
                >
                    {live && multi ? 'Queue batch' : goLabel(multi, runnable.length, blocked)}
                </button>
                <button type="button" onClick={onClose} style={{ ...secondaryButton, flex: '1 1 100px' }}>
                    Cancel
                </button>
            </div>
        </div>
    );
}

/** Live repositories offer only refs that exist on GitHub; the demo fleet also offers a made-up next tag. */
function deployRefs(view: AppView, live: boolean): DeployRef[] {
    const branch = view.app.defaultBranch;
    const sha = view.app.sha.slice(0, 7);
    const head: DeployRef = {
        label: sha ? `${branch} @ ${sha}` : branch,
        hint: `head of ${branch}`,
        version: sha ? `${branch}@${sha}` : branch,
        gitRef: branch,
    };
    const current: DeployRef = {
        label: view.versionFrom,
        hint: 'in production now',
        version: view.versionFrom,
        gitRef: view.versionFrom,
    };

    if (live) return [{ label: branch, hint: 'Latest branch head', version: branch, gitRef: branch }];
    const latest = nextMinor(view.versionFrom);
    return [{ label: latest, hint: 'latest tag', version: latest, gitRef: latest }, head, current];
}

function dispatchPlan(kind: RunKind, target: RunTarget, requiresApproval: boolean): Stage[] {
    const [patch, build, test, staging, approval, production] = STAGES;
    const plan: Stage[] = [];

    if (kind === 'patch') plan.push(patch);
    if (kind !== 'redeploy' && target !== 'pull_request') plan.push(build, test, staging);
    if (kind === 'redeploy' || target === 'production') {
        if (requiresApproval) plan.push(approval);
        plan.push(production);
    }

    return plan;
}

function goLabel(multi: boolean, runnable: number, blocked: boolean): string {
    if (!multi) return blocked ? 'Start replacement' : 'Start run';
    if (runnable === 0) return 'Nothing to start';
    return `Start ${runnable} ${runnable === 1 ? 'run' : 'runs'}`;
}

function notice(color: string, background: string): CSSProperties {
    return { padding: '10px 12px', border: `1px solid ${color}`, borderRadius: 6, background, color };
}

function DispatchPlan({ plan }: { plan: Stage[] }) {
    return (
        <div style={jobList}>
            {plan.map((stage, index) => {
                const gate = stage.job === 'approve-prod';

                return (
                    <div
                        key={stage.job}
                        style={{
                            display: 'flex',
                            alignItems: 'baseline',
                            gap: 10,
                            padding: '8px 12px',
                            borderBottom: `1px solid ${index === plan.length - 1 ? 'transparent' : '#1E252E'}`,
                        }}
                    >
                        <span style={{ width: 16, fontFamily: MONO, fontSize: 11, color: '#9AA4B2' }}>{index + 1}</span>
                        <span style={{ flex: 1, minWidth: 0, fontFamily: MONO, fontSize: 12 }}>
                            {stage.job} <span style={{ color: '#9AA4B2' }}>{stage.workflow}</span>
                        </span>
                        <span style={{ fontSize: 12, color: index === 0 ? '#6CB2FF' : gate ? '#F2C14E' : '#9AA4B2' }}>
                            {index === 0 ? 'starts now' : gate ? 'waits for a reviewer' : 'on success'}
                        </span>
                    </div>
                );
            })}
        </div>
    );
}

interface ChoiceProps {
    checked: boolean;
    onChange: () => void;
    label: string;
    hint: string;
}

function RadioCard({ name, checked, onChange, label, hint }: ChoiceProps & { name: string }) {
    return (
        <label
            style={{
                display: 'flex',
                alignItems: 'flex-start',
                gap: 10,
                minHeight: 44,
                boxSizing: 'border-box',
                padding: '9px 12px',
                border: `1px solid ${checked ? '#6CB2FF' : '#232A33'}`,
                borderRadius: 6,
                background: '#11151B',
                cursor: 'pointer',
            }}
        >
            <input
                type="radio"
                name={name}
                checked={checked}
                onChange={onChange}
                style={{ margin: '3px 0 0', accentColor: '#6CB2FF' }}
            />
            <ChoiceText label={label} hint={hint} />
        </label>
    );
}

function Permission({ checked, onChange, label, hint }: ChoiceProps) {
    return (
        <label
            style={{
                display: 'flex',
                alignItems: 'flex-start',
                gap: 10,
                minHeight: 44,
                boxSizing: 'border-box',
                padding: '6px 0',
                cursor: 'pointer',
            }}
        >
            <input
                type="checkbox"
                checked={checked}
                onChange={onChange}
                style={{ width: 16, height: 16, margin: '2px 0 0', accentColor: '#6CB2FF' }}
            />
            <ChoiceText label={label} hint={hint} />
        </label>
    );
}

function ChoiceText({ label, hint }: { label: string; hint: string }): ReactNode {
    return (
        <span style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <span style={{ fontWeight: 500 }}>{label}</span>
            <span style={{ fontSize: 12, color: '#9AA4B2' }}>{hint}</span>
        </span>
    );
}
