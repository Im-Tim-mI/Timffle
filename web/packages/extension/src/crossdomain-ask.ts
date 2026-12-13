/**
 * Timffle: the page side of the cross-domain question (crossdomain.ts).
 *
 * Ruffle's navigator asks `window.__timffleCrossDomain(origin)` before every
 * cross-origin request. The background's answer for a host does not change
 * while a refusal is fresh (it keeps a missing policy for 60 s and a policy
 * that names other pages for good), so the page remembers the answer as well:
 * an allowed host is never asked again, a refused host is asked again only
 * after the same 60 s. Without this every asset from a host with no
 * `crossdomain.xml` (the common case for CDNs) cost four message hops before
 * its own request.
 */

/** How long a refusal is kept; the same as the background's policy-failure window. */
export const REFUSAL_TTL_MS = 60000;

interface Answer {
    pending: Promise<boolean>;
    /** When a refusal stops being trusted; `undefined` while the answer is pending or allowed. */
    refusedUntil?: number;
}

/**
 * Wraps `askOnce` (one round trip to the background) in a per-origin cache.
 * `now` is injectable for tests.
 */
export function createCrossDomainAsker(
    askOnce: (origin: string) => Promise<boolean>,
    now: () => number = () => Date.now(),
): (origin: string) => Promise<boolean> {
    const answers = new Map<string, Answer>();
    return (origin: string): Promise<boolean> => {
        const known = answers.get(origin);
        if (
            known &&
            (known.refusedUntil === undefined || known.refusedUntil > now())
        ) {
            return known.pending;
        }
        const answer: Answer = { pending: askOnce(origin) };
        answers.set(origin, answer);
        answer.pending.then(
            (allowed) => {
                if (!allowed) {
                    answer.refusedUntil = now() + REFUSAL_TTL_MS;
                }
            },
            () => {
                answer.refusedUntil = now() + REFUSAL_TTL_MS;
            },
        );
        return answer.pending;
    };
}
