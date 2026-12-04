import type { NavigationRailLayout } from "./NavigationRailLayout";
import type { NavigationRailMark } from "./NavigationRailMark";

export const NAVIGATION_RAIL_STEP = 8;
const MARK_HEIGHT = 2;
const EDGE_FADE_DISTANCE = 28;
// Reach full edge fade by half a tick so even the first exiting / last entering mark
// crosses the ±4px handoff boundary at exact zero opacity without popping.
const EDGE_PRESENCE_SPAN = 0.5;

/**
 * Map a continuous reading position onto a bounded, uniform-spacing conveyor rail.
 * Every rendered mark is a consecutive real question spaced exactly 8px apart so
 * scrolling from one question to its neighbor always advances cleanly to the adjacent
 * tick without bucket snaps, gap breathing, or boundary ambiguity.
 * @param count Number of questions in provider order
 * @param current Animated question position, or -1 before selection
 * @param capacity Maximum visible marks, at least 24
 */
export function navigationRail(count: number, current: number, capacity = 48): NavigationRailLayout
{
    if (count <= 0)
    {
        return { height: 0, marks: [] };
    }
    const visible = Math.min(count, Math.max(1, Math.floor(capacity)));
    const trackHeight = (visible - 1) * NAVIGATION_RAIL_STEP;
    const height = trackHeight + MARK_HEIGHT;
    if (count <= visible)
    {
        const marks: NavigationRailMark[] = Array.from({ length: count }, (_, index) => ({
            index,
            offset: index * NAVIGATION_RAIL_STEP,
            activation: current < 0 ? 0 : _activation(index - current),
            edge: 1
        }));
        return { height, marks };
    }
    const focus = current < 0 ? 0 : Math.max(0, Math.min(count - 1, current));
    const maxOffset = count - visible;
    const windowOffset = _windowOffset(focus, count, visible);
    const start = Math.max(0, Math.min(maxOffset, Math.round(windowOffset)));
    const topPresence = _smoothstep(windowOffset / EDGE_PRESENCE_SPAN);
    const bottomPresence = _smoothstep((maxOffset - windowOffset) / EDGE_PRESENCE_SPAN);
    const halfStep = NAVIGATION_RAIL_STEP / 2;
    const marks: NavigationRailMark[] = Array.from({ length: visible }, (_, slot) =>
    {
        const index = start + slot;
        const offset = (index - windowOffset) * NAVIGATION_RAIL_STEP;
        const topFactor = _smoothstep((offset + halfStep) / EDGE_FADE_DISTANCE);
        const bottomFactor = _smoothstep((trackHeight + halfStep - offset) / EDGE_FADE_DISTANCE);
        const topMask = 1 - (topPresence * (1 - topFactor));
        const bottomMask = 1 - (bottomPresence * (1 - bottomFactor));
        return {
            index,
            offset,
            activation: current < 0 ? 0 : _activation(index - current),
            edge: topMask * bottomMask
        };
    });
    return { height, marks };
}

/**
 * Compute the continuous top-edge question coordinate of the visible window using a
 * C1 trapezoidal velocity profile: exact 1:1 cushions at both boundaries, smooth
 * quadratic ramp into steady cruise, and cruise slope strictly below 1 so the blue
 * position advances monotonically for every question.
 * @param focus Clamped reading position in [0, count - 1]
 * @param count Total question count (> visible)
 * @param visible Visible mark capacity
 */
function _windowOffset(focus: number, count: number, visible: number): number
{
    const maxOffset = count - visible;
    const pad = Math.min(5, Math.floor((visible - 1) / 6));
    const travel = (count - 1) - (2 * pad);
    const maxSafeBlend = Math.max(0, (visible - 1) - (2 * pad) - 1);
    const blend = Math.min(6, travel / 2, maxSafeBlend);
    const denominator = travel - blend;
    if (denominator <= 0)
    {
        return maxOffset * (focus / Math.max(1, count - 1));
    }
    const slope = maxOffset / denominator;
    const relative = focus - pad;
    if (relative <= 0)
    {
        return 0;
    }
    if (blend > 0 && relative < blend)
    {
        return (slope / (2 * blend)) * relative * relative;
    }
    if (relative <= travel - blend)
    {
        return ((slope * blend) / 2) + (slope * (relative - blend));
    }
    if (blend > 0 && relative < travel)
    {
        const remaining = travel - relative;
        return maxOffset - ((slope / (2 * blend)) * remaining * remaining);
    }
    return maxOffset;
}

function _activation(distance: number): number
{
    // Linear weighting keeps the optical blue centroid strictly at (p - v(p)) * step,
    // preventing sub-tick backward drift while the conveyor glides beneath it.
    return Math.max(0, 1 - Math.abs(distance));
}

function _smoothstep(value: number): number
{
    const clamped = Math.max(0, Math.min(1, value));
    return clamped * clamped * (3 - (2 * clamped));
}
