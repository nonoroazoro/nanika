/**
 * Visual geometry for one rendered tick on the conversation navigation rail.
 */
export interface NavigationRailMark
{
    /** Real zero-based question index in provider order. */
    index: number;

    /** Vertical offset in pixels relative to the top of the rail track. */
    offset: number;

    /** Active blue weight in [0, 1], smoothly peaking at the current reading position. */
    activation: number;

    /** Optical edge presence in [0, 1]; reaches 0 at invisible conveyor handoff boundaries. */
    edge: number;
}
