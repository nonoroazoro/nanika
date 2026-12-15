import type { BrowserCommand } from "./BrowserCommand.ts";

/**
 * Check the shared rail boundary in each mounted product scroll area (or one scoped scroll viewport).
 * @param browser Owned headless session
 * @param options Optional viewport and content scope
 */
export async function verifyScrollGutters(
    browser: BrowserCommand,
    options?: {
        contentSelector?: string;
        label?: string;
        viewportSelector?: string;
    }
): Promise<void>
{
    const labelJson = JSON.stringify(options?.label ?? "scroll-area");
    const viewportJson = JSON.stringify(options?.viewportSelector ?? null);
    const contentJson = JSON.stringify(options?.contentSelector ?? null);

    await browser(
        "eval",
        `(() => {
        const label = ${labelJson};
        const viewportSelector = ${viewportJson};
        const contentSelector = ${contentJson};
        let areas = [];
        let scopedViewport = null;
        if (viewportSelector) {
            scopedViewport = document.querySelector(viewportSelector);
            if (!scopedViewport) {
                throw new Error(label + ': missing viewport ' + viewportSelector);
            }
            const area = scopedViewport.closest('.scroll-area');
            if (!area) {
                throw new Error(label + ': viewport is outside .scroll-area (' + viewportSelector + ')');
            }
            areas = [area];
        } else {
            areas = [...document.querySelectorAll('.scroll-area')].filter(area => area.clientWidth && area.clientHeight);
            if (!areas.length) {
                throw new Error('No product scroll area was exercised');
            }
        }
        return areas.map(area => {
            const viewport = scopedViewport ?? area.querySelector(':scope > .scroll-viewport');
            const track = area.querySelector(':scope > .scroll-track');
            if (!viewport || !track) {
                throw new Error(label + ': missing .scroll-viewport or .scroll-track inside ' + area.className);
            }
            const railStyle = getComputedStyle(track);
            if (railStyle.display === 'none' || railStyle.visibility === 'hidden') {
                throw new Error(label + ': hidden .scroll-track inside ' + area.className);
            }
            const contentEl = contentSelector ? document.querySelector(contentSelector) : viewport;
            if (!contentEl) {
                throw new Error(label + ': missing gutter content selector ' + contentSelector);
            }
            const areaRect = area.getBoundingClientRect();
            const contentRect = contentEl.getBoundingClientRect();
            const rail = track.getBoundingClientRect();
            const requiredGap = viewportSelector ? 0.5 : -2;
            if (contentRect.right > rail.left + requiredGap || contentRect.left < areaRect.left - 1 || rail.right > areaRect.right + 0.5) {
                throw new Error(label + ': scroll rail overlaps content: ' + JSON.stringify({ area: area.className, content: contentRect.toJSON(), rail: rail.toJSON(), areaRect: areaRect.toJSON() }));
            }
            if (viewport.scrollWidth > viewport.clientWidth + 1) {
                throw new Error(label + ': reserved rail caused horizontal overflow: ' + area.className);
            }
            return { area: area.className, gap: rail.left - contentRect.right, overflow: viewport.scrollHeight > viewport.clientHeight };
        });
    })()`
    );
}
