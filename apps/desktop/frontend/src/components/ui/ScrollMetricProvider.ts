import type { ScrollMetric } from "./ScrollMetric";

/**
 * Contract exposed by a virtualized list to its enclosing ScrollArea.
 */
export interface ScrollMetricProvider
{
    /** Compute the current immutable scroll metric snapshot, or null when unmounted. */
    read: () => ScrollMetric | null;

    /** Convert an immutable metric offset back into a measured scrollTop pixel offset. */
    scrollTopFor: (targetMetric: number) => number;
}
