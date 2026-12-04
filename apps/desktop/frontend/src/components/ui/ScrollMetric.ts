/**
 * Immutable scroll-progress metric supplied by a virtualized list so its owning
 * scrollbar thumb stays stable while unmeasured rows load and resize.
 */
export interface ScrollMetric
{
    /** Total immutable metric span of the scrollable content in estimated pixels. */
    total: number;

    /** Immutable metric position of the viewport's top edge in [0, total]. */
    top: number;

    /** Immutable metric position of the viewport's bottom edge in [0, total]. */
    bottom: number;

    /** Measured viewport height in pixels. */
    viewport: number;

    /** True when the underlying scrollable content overflows the viewport. */
    overflow: boolean;
}
