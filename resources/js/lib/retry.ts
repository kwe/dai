import { router } from '@inertiajs/react';
import { useState } from 'react';

import type { Run } from '@/types/fleet';

export const RERUN_HELP =
    'Reruns every failed job in this run on GitHub, and the jobs that depend on them, which can include deploys.';

// Dependabot titles security update jobs "cargo in /. for rsa - Update #123" and version update jobs "cargo in /. - Update #123"...
const SECURITY_UPDATE = / for \S.* - Update #\d+$/;

/** Where to run a failed Dependabot job again: its alert (or the repository's alerts), or its version updates page. */
export function dependabotRetry(repo: string, run: Run): { url: string; help: string } {
    const alerts = run.dependabot?.alerts ?? [];

    if (SECURITY_UPDATE.test(run.reason)) {
        return {
            url: alerts.length === 1 ? alerts[0].url : `https://github.com/${repo}/security/dependabot`,
            help: "Dependabot runs this security update itself, so GitHub won't let Dai rerun it. Open the alert and try the update again there.",
        };
    }

    return {
        url: `https://github.com/${repo}/network/updates`,
        help: "Dependabot runs this job itself, so GitHub won't let Dai rerun it. Use Check for updates on Dependabot's page.",
    };
}

/** Reruns a failed run's failed jobs; the server flashes what GitHub said. */
export function useRetry() {
    const [retrying, setRetrying] = useState<number | null>(null);

    const retry = (runId: number) =>
        router.post(
            `/runs/${runId}/retries`,
            {},
            {
                preserveScroll: true,
                onStart: () => setRetrying(runId),
                onFinish: () => setRetrying(null),
            },
        );

    return { retrying, retry };
}
