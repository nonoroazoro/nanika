import type { NavigationRailMark } from "./NavigationRailMark";

/**
 * Complete layout snapshot for the bounded conversation navigation rail.
 */
export interface NavigationRailLayout
{
    /** Constant rail track height in pixels for the current question count and capacity. */
    height: number;

    /** Ordered visible marks with strictly consecutive real question indices. */
    marks: NavigationRailMark[];
}
