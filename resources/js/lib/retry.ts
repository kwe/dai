import { router } from '@inertiajs/react';
import { useState } from 'react';

export const RERUN_HELP =
    'Reruns every failed job in this run on GitHub, and the jobs that depend on them, which can include deploys.';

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
