/**
 * Determine whether a newly entering row above the viewport should be staged offline until scrolling settles.
 */
export function shouldStageRow(params: {
    alreadyStaged: boolean;
    anchorMeasurements: boolean;
    following: boolean;
    isMeasured: boolean;
    margin?: number;
    rowBottom: number;
    scrollActive: boolean;
    viewportTop: number;
    wasMounted: boolean;
}): boolean
{
    const margin = params.margin ?? 160;
    return !params.following
        && params.anchorMeasurements
        && params.scrollActive
        && !params.wasMounted
        && !params.isMeasured
        && !params.alreadyStaged
        && params.rowBottom < params.viewportTop - margin;
}

/**
 * Select staged row keys eligible for layout commit.
 */
export function selectStagedCommitKeys(
    stagedKeys: Iterable<string>,
    measuredKeys: { has(key: string): boolean; },
    forceAll: boolean,
    following: boolean
): string[]
{
    const commitKeys: string[] = [];
    for (const key of stagedKeys)
    {
        if (forceAll || following || measuredKeys.has(key))
        {
            commitKeys.push(key);
        }
    }
    return commitKeys;
}

/**
 * Check whether staged rows are close enough to the viewport that they must flush immediately.
 */
export function shouldFlushStagedForViewport(
    stagedEntries: Iterable<[string, number]>,
    getRowOffset: (key: string) => number | null,
    viewportTop: number,
    following: boolean,
    margin = 160
): boolean
{
    if (following)
    {
        return true;
    }
    for (const [key, slotHeight] of stagedEntries)
    {
        const offset = getRowOffset(key);
        if (offset !== null && offset + slotHeight >= viewportTop - margin)
        {
            return true;
        }
    }
    return false;
}

/**
 * Compute mounted start/end bounds with hysteresis around the visible viewport buffer.
 */
export function computeVisibleWindow(params: {
    buffer: number;
    hasPrevious: boolean;
    hysteresis: number;
    indexAtOffset: (offset: number) => number;
    previousEnd: number;
    previousStart: number;
    top: number;
    totalItems: number;
    viewportHeight: number;
}): { end: number; start: number; }
{
    const {
        totalItems,
        top,
        viewportHeight,
        buffer,
        hysteresis,
        previousStart,
        previousEnd,
        hasPrevious,
        indexAtOffset
    } = params;
    const mountStart = indexAtOffset(Math.max(0, top - buffer));
    const mountEnd = Math.min(totalItems, indexAtOffset(top + viewportHeight + buffer) + 1);
    if (!hasPrevious || previousEnd <= previousStart)
    {
        return { start: mountStart, end: mountEnd };
    }
    const keepStart = indexAtOffset(Math.max(0, top - buffer - hysteresis));
    const keepEnd = Math.min(totalItems, indexAtOffset(top + viewportHeight + buffer + hysteresis) + 1);
    return {
        start: Math.min(mountStart, Math.max(Math.min(previousStart, totalItems), keepStart)),
        end: Math.max(mountEnd, Math.min(Math.min(previousEnd, totalItems), keepEnd))
    };
}
