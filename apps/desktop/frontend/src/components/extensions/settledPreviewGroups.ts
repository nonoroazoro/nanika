// Retain settled readiness across group remounts with bounded LRU eviction and no image buffer retention.
const MAX_SETTLED_GROUPS = 256;
const settledGroups = new Set<string>();

/** Check whether a preview collection group has already settled. */
export function hasSettledGroup(key: string): boolean
{
    if (!settledGroups.has(key))
    {
        return false;
    }
    settledGroups.delete(key);
    settledGroups.add(key);
    return true;
}

/** Record a preview collection group as settled, evicting the oldest entry past capacity. */
export function markSettledGroup(key: string): void
{
    if (settledGroups.has(key))
    {
        settledGroups.delete(key);
    }
    settledGroups.add(key);
    if (settledGroups.size > MAX_SETTLED_GROUPS)
    {
        const oldest = settledGroups.values().next().value;
        if (oldest !== undefined)
        {
            settledGroups.delete(oldest);
        }
    }
}
