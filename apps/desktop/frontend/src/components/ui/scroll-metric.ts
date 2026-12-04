import { getContext, setContext } from "svelte";

import type { ScrollMetricRegistry } from "./ScrollMetricRegistry";

const SCROLL_METRIC_KEY = Symbol("nanika.scrollMetric");

/**
 * Expose a ScrollArea's metric registry to descendant virtualized lists.
 * @param registry ScrollArea metric registration bridge
 */
export function setScrollMetricRegistry(registry: ScrollMetricRegistry): void
{
    setContext(SCROLL_METRIC_KEY, registry);
}

/**
 * Read the nearest enclosing ScrollArea metric registry, if present.
 */
export function getScrollMetricRegistry(): ScrollMetricRegistry | undefined
{
    return getContext<ScrollMetricRegistry | undefined>(SCROLL_METRIC_KEY);
}
