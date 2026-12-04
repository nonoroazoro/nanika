import type { ScrollMetricProvider } from "./ScrollMetricProvider";

/**
 * Context bridge allowing a primary virtualized list to drive its enclosing ScrollArea thumb.
 */
export interface ScrollMetricRegistry
{
    /** Register the owning metric provider and return a cleanup callback. */
    register: (provider: ScrollMetricProvider) => () => void;

    /** Notify the enclosing ScrollArea that list structure or scroll anchoring changed. */
    notify: () => void;
}
