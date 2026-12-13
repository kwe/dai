import { router } from '@inertiajs/react';
import { useState } from 'react';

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
