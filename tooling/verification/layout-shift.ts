import { openSurface, verifyNoVerificationErrors } from "./browser-assertions.ts";
import { verifyScrollGutters } from "./scroll-area.ts";

import type { BrowserCommand } from "./BrowserCommand.ts";

const SHARED_PRELUDE = `
const postPaint = () => new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
const runningFiniteAnimations = () => document.getAnimations({ subtree: true }).filter(
    animation => animation.playState === 'running' && Number.isFinite(animation.effect?.getTiming().iterations ?? 1)
);
const toRect = element => {
    const box = element.getBoundingClientRect();
    return { left: box.left, top: box.top, width: box.width, height: box.height };
};
const captureLocked = (prefix, selectors) => selectors.map(selector => {
    const els = [...document.querySelectorAll(selector)];
    if (!els.length) throw new Error(prefix + ': missing locked selector ' + selector);
    return els.map(toRect);
});
const assertLocked = (prefix, selectors, expected, tolerance) => {
    const current = selectors.map(selector => [...document.querySelectorAll(selector)].map(toRect));
    for (let i = 0; i < selectors.length; i++) {
        if (current[i].length !== expected[i].length) {
            throw new Error(prefix + ': locked count changed for ' + selectors[i] + ' (' + expected[i].length + ' -> ' + current[i].length + ')');
        }
        for (let j = 0; j < expected[i].length; j++) {
            for (const key of ['left', 'top', 'width', 'height']) {
                if (Math.abs(current[i][j][key] - expected[i][j][key]) > tolerance) {
                    throw new Error(prefix + ': locked ' + selectors[i] + ' shifted ' + key + ': ' + JSON.stringify({ before: expected[i][j], after: current[i][j] }));
                }
            }
        }
    }
};
`;

/**
 * Checks verification errors on the outgoing page before opening the next target URL.
 * @param browser Headless browser command runner
 * @param target Next fixture URL or query string
 * @param readySelector Optional selector awaited after navigation
 */
export async function openVerifiedSurface(
    browser: BrowserCommand,
    target: string,
    readySelector?: string
): Promise<void>
{
    await verifyNoVerificationErrors(browser, "\n");
    await openSurface(browser, target, readySelector);
}

/**
 * Verifies post-paint vertical scroll stability and scroll-gutter consistency across gradual upward and downward steps.
 * @param browser Headless browser command runner
 * @param options Scroll stability measurement configuration
 */
export async function verifyScrollStability(
    browser: BrowserCommand,
    options: {
        anchorSelector?: string;
        expectScrollArea?: boolean;
        gutterContentSelector?: string;
        horizontalTolerancePx?: number;
        label: string;
        lockedSelectors?: string[];
        maxStepPx?: number;
        stepsPerDirection?: number;
        tolerancePx?: number;
        viewportSelector: string;
    }
): Promise<void>
{
    const {
        anchorSelector,
        expectScrollArea = true,
        gutterContentSelector,
        horizontalTolerancePx = 1,
        label,
        lockedSelectors = [],
        maxStepPx = 140,
        stepsPerDirection = 22,
        tolerancePx = 2,
        viewportSelector
    } = options;
    const labelJson = JSON.stringify(label);
    const viewportJson = JSON.stringify(viewportSelector);
    const anchorJson = JSON.stringify(anchorSelector ?? null);
    const lockedJson = JSON.stringify(lockedSelectors);
    const missingMsg = JSON.stringify(`${label}: missing viewport ${viewportSelector}`);
    const overflowMsg = JSON.stringify(`${label}: expected overflowing viewport`);
    const zeroStepsMsg = JSON.stringify(`${label}: executed zero scroll steps`);

    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        await postPaint();
        const label = ${labelJson};
        const viewport = document.querySelector(${viewportJson});
        if (!viewport) throw new Error(${missingMsg});
        const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
        if (maxScroll <= 8) {
            throw new Error(${overflowMsg} + ' (' + viewport.scrollHeight + '/' + viewport.clientHeight + ')');
        }
        const initialClientWidth = viewport.clientWidth;
        const initialViewportRect = toRect(viewport);
        const initialScrollLeft = viewport.scrollLeft;
        const lockedNames = ${lockedJson};
        const anchorQuery = ${anchorJson};
        const initialLocked = captureLocked(label, lockedNames);
        const checkFrameStability = (phase) => {
            const prefix = label + ' [' + phase + ']';
            if (Math.abs(viewport.clientWidth - initialClientWidth) > ${horizontalTolerancePx}) {
                throw new Error(prefix + ': viewport clientWidth shifted ' + initialClientWidth + ' -> ' + viewport.clientWidth);
            }
            const currentViewport = toRect(viewport);
            if (Math.abs(currentViewport.width - initialViewportRect.width) > ${horizontalTolerancePx} || Math.abs(currentViewport.left - initialViewportRect.left) > ${horizontalTolerancePx}) {
                throw new Error(prefix + ': viewport box shifted ' + JSON.stringify({ initialViewportRect, currentViewport }));
            }
            if (Math.abs(viewport.scrollLeft - initialScrollLeft) > ${horizontalTolerancePx}) {
                throw new Error(prefix + ': unexpected horizontal scroll ' + initialScrollLeft + ' -> ' + viewport.scrollLeft);
            }
            assertLocked(prefix, lockedNames, initialLocked, ${horizontalTolerancePx});
        };
        let totalStepsExecuted = 0;
        const runPass = async (direction, passName) => {
            for (let stepIndex = 0; stepIndex < ${stepsPerDirection}; stepIndex++) {
                const maxCurrent = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
                const requested = direction * ${maxStepPx};
                const clampedStep = direction < 0
                    ? Math.max(-viewport.scrollTop, requested)
                    : Math.min(maxCurrent - viewport.scrollTop, requested);
                if (Math.abs(clampedStep) < 1) break;
                const vpRect = viewport.getBoundingClientRect();
                const visibleAnchors = anchorQuery
                    ? [...viewport.querySelectorAll(anchorQuery)]
                        .map(el => ({ el, rect: toRect(el) }))
                        .filter(item => item.rect.height > 0 && item.rect.width > 0 && item.rect.top + item.rect.height > vpRect.top + 2 && item.rect.top < vpRect.bottom - 2)
                    : [];
                if (anchorQuery && !visibleAnchors.length) {
                    throw new Error(label + ' [' + passName + ' step ' + stepIndex + ']: no visible anchors matched ' + anchorQuery);
                }
                const scrollBefore = viewport.scrollTop;
                viewport.dispatchEvent(new WheelEvent('wheel', { deltaY: clampedStep, bubbles: true }));
                viewport.scrollBy({ top: clampedStep, behavior: 'instant' });
                await postPaint();
                checkFrameStability(passName + ' first-paint step ' + stepIndex);
                const vpFirst = viewport.getBoundingClientRect();
                const scrollFirst = viewport.scrollTop;
                const firstDelta = scrollFirst - scrollBefore;
                if (Math.abs(firstDelta) < 1) {
                    throw new Error(label + ' [' + passName + ' first-paint step ' + stepIndex + ']: scrollTop did not advance (clampedStep=' + clampedStep + ')');
                }
                const firstPaintMap = new Map();
                const firstInterior = scrollFirst > 1 && scrollFirst < Math.max(0, viewport.scrollHeight - viewport.clientHeight) - 1;
                let firstChecked = 0;
                for (const item of visibleAnchors) {
                    const expectedFirstTop = firstInterior ? item.rect.top - clampedStep : item.rect.top - firstDelta;
                    const expectedStillVisible = expectedFirstTop + item.rect.height > vpFirst.top + 2 && expectedFirstTop < vpFirst.bottom - 2;
                    if (!item.el.isConnected) {
                        if (expectedStillVisible) {
                            throw new Error(label + ' [' + passName + ' first-paint step ' + stepIndex + ']: interior visible anchor detached');
                        }
                        continue;
                    }
                    const first = toRect(item.el);
                    if (first.height === 0 || first.top + first.height <= vpFirst.top + 2 || first.top >= vpFirst.bottom - 2) continue;
                    firstChecked++;
                    firstPaintMap.set(item.el, first);
                    if (Math.abs(first.left - item.rect.left) > ${horizontalTolerancePx} || Math.abs(first.width - item.rect.width) > ${horizontalTolerancePx}) {
                        throw new Error(label + ' [' + passName + ' first-paint step ' + stepIndex + ']: anchor width/left shifted ' + JSON.stringify({ before: item.rect, first }));
                    }
                    if (Math.abs(first.top - expectedFirstTop) > ${tolerancePx}) {
                        throw new Error(label + ' [' + passName + ' first-paint step ' + stepIndex + ']: anchor top jittered ' + JSON.stringify({ expectedTop: expectedFirstTop, actualTop: first.top, clampedStep, scrollDelta: firstDelta, before: item.rect, first }));
                    }
                }
                if (anchorQuery && !firstChecked) {
                    throw new Error(label + ' [' + passName + ' first-paint step ' + stepIndex + ']: all visible anchors detached or exited viewport in a single step');
                }
                await postPaint();
                await postPaint();
                checkFrameStability(passName + ' settled step ' + stepIndex);
                const vpAfter = viewport.getBoundingClientRect();
                const scrollDelta = viewport.scrollTop - scrollBefore;
                if (Math.abs(scrollDelta) < 1) {
                    throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: scrollTop reverted after paint (clampedStep=' + clampedStep + ')');
                }
                let settledChecked = 0;
                const isInterior = viewport.scrollTop > 1 && viewport.scrollTop < Math.max(0, viewport.scrollHeight - viewport.clientHeight) - 1;
                for (const item of visibleAnchors) {
                    const expectedTop = isInterior ? item.rect.top - clampedStep : item.rect.top - scrollDelta;
                    const expectedStillVisible = expectedTop + item.rect.height > vpAfter.top + 2 && expectedTop < vpAfter.bottom - 2;
                    if (!item.el.isConnected) {
                        if (expectedStillVisible) {
                            throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: interior visible anchor detached');
                        }
                        continue;
                    }
                    const after = toRect(item.el);
                    if (after.height === 0 || after.top + after.height <= vpAfter.top + 2 || after.top >= vpAfter.bottom - 2) continue;
                    settledChecked++;
                    if (Math.abs(after.left - item.rect.left) > ${horizontalTolerancePx}) {
                        throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: anchor left shifted ' + JSON.stringify({ before: item.rect, after }));
                    }
                    if (Math.abs(after.width - item.rect.width) > ${horizontalTolerancePx}) {
                        throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: anchor width shifted ' + JSON.stringify({ before: item.rect, after }));
                    }
                    if (Math.abs(after.top - expectedTop) > ${tolerancePx}) {
                        throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: anchor top jittered ' + JSON.stringify({ expectedTop, actualTop: after.top, clampedStep, scrollDelta, before: item.rect, after }));
                    }
                    const first = firstPaintMap.get(item.el);
                    if (first && Math.abs(after.top - first.top) > 1) {
                        throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: post-paint anchor drifted after initial frame ' + JSON.stringify({ first, after }));
                    }
                }
                if (anchorQuery && !settledChecked) {
                    throw new Error(label + ' [' + passName + ' settled step ' + stepIndex + ']: all visible anchors detached or exited viewport');
                }
                totalStepsExecuted++;
            }
        };
        if (viewport.scrollTop > maxScroll * 0.4) {
            await runPass(-1, 'up');
            await runPass(1, 'down');
        } else {
            await runPass(1, 'down');
            await runPass(-1, 'up');
        }
        if (totalStepsExecuted === 0) {
            throw new Error(${zeroStepsMsg});
        }
        return true;
    })()`
    );

    if (expectScrollArea)
    {
        await verifyScrollGutters(browser, {
            viewportSelector,
            contentSelector: gutterContentSelector,
            label
        });
    }
}

/**
 * Verifies post-paint horizontal scroll stability across overflowing containers without shifting vertical or sibling geometry.
 * @param browser Headless browser command runner
 * @param options Horizontal scroll measurement configuration
 */
export async function verifyHorizontalScrollStability(
    browser: BrowserCommand,
    options: {
        anchorSelector: string;
        label: string;
        lockedSelectors?: string[];
        maxStepPx?: number;
        tolerancePx?: number;
        viewportSelector: string;
    }
): Promise<void>
{
    const {
        anchorSelector,
        label,
        lockedSelectors = [],
        maxStepPx = 120,
        tolerancePx = 1,
        viewportSelector
    } = options;
    const labelJson = JSON.stringify(label);
    const viewportJson = JSON.stringify(viewportSelector);
    const anchorJson = JSON.stringify(anchorSelector);
    const lockedJson = JSON.stringify(lockedSelectors);
    const missingMsg = JSON.stringify(`${label}: missing horizontal viewport ${viewportSelector}`);
    const overflowMsg = JSON.stringify(`${label}: expected horizontal overflow`);
    const missingAnchorMsg = JSON.stringify(`${label}: missing horizontal anchor ${anchorSelector}`);
    const zeroStepsMsg = JSON.stringify(`${label}: executed zero horizontal scroll steps`);

    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        await postPaint();
        const label = ${labelJson};
        const viewport = document.querySelector(${viewportJson});
        if (!viewport) throw new Error(${missingMsg});
        const maxLeft = Math.max(0, viewport.scrollWidth - viewport.clientWidth);
        if (maxLeft <= 8) {
            throw new Error(${overflowMsg} + ' (' + viewport.scrollWidth + '/' + viewport.clientWidth + ')');
        }
        const initialHeight = viewport.clientHeight;
        const initialTop = viewport.getBoundingClientRect().top;
        const lockedNames = ${lockedJson};
        const initialLocked = captureLocked(label, lockedNames);
        let totalStepsExecuted = 0;
        for (const direction of [1, -1]) {
            for (let stepIndex = 0; stepIndex < 10; stepIndex++) {
                const maxCurrent = Math.max(0, viewport.scrollWidth - viewport.clientWidth);
                const clamped = direction > 0
                    ? Math.min(maxCurrent - viewport.scrollLeft, direction * ${maxStepPx})
                    : Math.max(-viewport.scrollLeft, direction * ${maxStepPx});
                if (Math.abs(clamped) < 1) break;
                const anchor = viewport.querySelector(${anchorJson});
                if (!anchor) throw new Error(${missingAnchorMsg});
                const before = toRect(anchor);
                const scrollBefore = viewport.scrollLeft;
                viewport.scrollBy({ left: clamped, behavior: 'instant' });
                await postPaint();
                const after = toRect(anchor);
                const scrollDelta = viewport.scrollLeft - scrollBefore;
                if (Math.abs(scrollDelta) < 1) {
                    throw new Error(label + ': horizontal scrollLeft did not advance');
                }
                if (Math.abs(viewport.clientHeight - initialHeight) > ${tolerancePx} || Math.abs(viewport.getBoundingClientRect().top - initialTop) > ${tolerancePx}) {
                    throw new Error(label + ': horizontal scroll shifted container height/top');
                }
                if (Math.abs(after.top - before.top) > ${tolerancePx} || Math.abs((before.left - after.left) - scrollDelta) > ${tolerancePx}) {
                    throw new Error(label + ': horizontal anchor shifted unexpectedly ' + JSON.stringify({ before, after, scrollDelta }));
                }
                assertLocked(label + ' step ' + stepIndex, lockedNames, initialLocked, ${tolerancePx});
                totalStepsExecuted++;
            }
        }
        if (totalStepsExecuted === 0) {
            throw new Error(${zeroStepsMsg});
        }
        return true;
    })()`
    );
}

/**
 * Verifies post-paint geometry stability across click-triggered UI state changes, checking immediate and settled frames.
 * @param browser Headless browser command runner
 * @param options Click target and locked geometry expectations
 */
export async function verifyClickStability(
    browser: BrowserCommand,
    options: {
        clickSelector?: string;
        label: string;
        lockedSelectors?: string[];
        preservedAnchors?: Array<{
            allowVerticalShift?: boolean;
            selector: string;
        }>;
        runClick?: () => Promise<void>;
        settleMs?: number;
        tolerancePx?: number;
        viewportWidthSelector?: string;
        waitForFn?: string;
        waitForSelector?: string;
    }
): Promise<void>
{
    const {
        clickSelector,
        label,
        lockedSelectors = [],
        preservedAnchors = [],
        runClick,
        settleMs = 260,
        tolerancePx = 1,
        viewportWidthSelector,
        waitForFn,
        waitForSelector
    } = options;
    const labelJson = JSON.stringify(label);
    const lockedJson = JSON.stringify(lockedSelectors);
    const anchorsJson = JSON.stringify(preservedAnchors);
    const widthJson = JSON.stringify(viewportWidthSelector ?? null);
    const missingAnchorPrefix = JSON.stringify(`${label}: missing anchor `);

    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        await postPaint();
        const label = ${labelJson};
        const lockedNames = ${lockedJson};
        const anchorSpecs = ${anchorsJson};
        const widthSelector = ${widthJson};
        let viewportClientWidth = null;
        if (widthSelector) {
            const widthEl = document.querySelector(widthSelector);
            if (!widthEl) throw new Error(label + ': missing viewportWidthSelector ' + widthSelector);
            viewportClientWidth = widthEl.clientWidth;
        }
        let clsEntries = [];
        let clsObserver = null;
        if (typeof PerformanceObserver === 'function' && PerformanceObserver.supportedEntryTypes?.includes('layout-shift')) {
            clsObserver = new PerformanceObserver(list => {
                for (const entry of list.getEntries()) {
                    if (!entry.hadRecentInput && entry.value > 0) {
                        clsEntries.push(entry.value);
                    }
                }
            });
            clsObserver.observe({ type: 'layout-shift', buffered: false });
        }
        window.__clickLayoutBaseline = {
            viewportClientWidth,
            docOverflow: document.documentElement.scrollWidth - innerWidth,
            locked: captureLocked(label, lockedNames),
            clsEntries,
            clsObserver,
            allowVerticalShift: anchorSpecs.some(spec => spec.allowVerticalShift),
            anchors: anchorSpecs.map(spec => {
                const el = document.querySelector(spec.selector);
                if (!el) throw new Error(${missingAnchorPrefix} + spec.selector);
                return { spec, el, rect: toRect(el) };
            })
        };
        return true;
    })()`
    );

    try
    {
        if (runClick)
        {
            await runClick();
        }
        else if (clickSelector)
        {
            await browser("click", clickSelector);
        }
        else
        {
            throw new Error(`${label}: clickSelector or runClick must be provided`);
        }

        if (waitForSelector)
        {
            await browser("wait", waitForSelector);
        }
        if (waitForFn)
        {
            await browser("wait", "--fn", waitForFn);
        }

        await browser(
            "eval",
            `(async () => {
            ${SHARED_PRELUDE}
            const label = ${labelJson};
            const widthSelector = ${widthJson};
            const lockedNames = ${lockedJson};
            const baseline = window.__clickLayoutBaseline;
            if (!baseline) throw new Error(label + ': missing __clickLayoutBaseline');
            const assertPhase = (phase) => {
                const prefix = label + ' [' + phase + ']';
                if (widthSelector) {
                    const widthEl = document.querySelector(widthSelector);
                    if (!widthEl) throw new Error(prefix + ': missing viewportWidthSelector ' + widthSelector);
                    if (baseline.viewportClientWidth !== null && Math.abs(widthEl.clientWidth - baseline.viewportClientWidth) > ${tolerancePx}) {
                        throw new Error(prefix + ': viewport clientWidth shifted ' + baseline.viewportClientWidth + ' -> ' + widthEl.clientWidth);
                    }
                }
                const currentOverflow = document.documentElement.scrollWidth - innerWidth;
                if (currentOverflow > Math.max(1, baseline.docOverflow)) {
                    throw new Error(prefix + ': click introduced horizontal document overflow (' + currentOverflow + 'px)');
                }
                assertLocked(prefix, lockedNames, baseline.locked, ${tolerancePx});
                for (const entry of baseline.anchors) {
                    if (!entry.el.isConnected) {
                        throw new Error(prefix + ': preserved anchor disconnected ' + entry.spec.selector);
                    }
                    const after = toRect(entry.el);
                    const keys = ['left', 'width', 'height'];
                    if (!entry.spec.allowVerticalShift) keys.push('top');
                    for (const key of keys) {
                        if (Math.abs(after[key] - entry.rect[key]) > ${tolerancePx}) {
                            throw new Error(prefix + ': anchor ' + entry.spec.selector + ' shifted ' + key + ': ' + JSON.stringify({ before: entry.rect, after }));
                        }
                    }
                }
            };
            await postPaint();
            assertPhase('immediate');
            if (${settleMs} > 0) {
                const running = runningFiniteAnimations();
                if (running.length) {
                    await Promise.race([
                        Promise.allSettled(running.map(animation => animation.finished)),
                        new Promise(resolve => setTimeout(resolve, ${settleMs}))
                    ]);
                }
                await postPaint();
                await postPaint();
                assertPhase('settled');
            }
            baseline.clsObserver?.disconnect();
            if (!baseline.allowVerticalShift) {
                const unexpectedShift = baseline.clsEntries.reduce((sum, value) => sum + value, 0);
                if (unexpectedShift > 0.01) {
                    throw new Error(label + ': browser reported unexpected layout-shift (' + unexpectedShift.toFixed(4) + ')');
                }
            }
            return true;
        })()`
        );
    }
    finally
    {
        await browser(
            "eval",
            "(() => { window.__clickLayoutBaseline?.clsObserver?.disconnect?.(); delete window.__clickLayoutBaseline; return true; })()"
        ).catch(() => undefined);
    }
}

/**
 * Verifies crossing from non-overflowing to overflowing content inside a scroll viewport keeps content width and siblings locked.
 * @param browser Headless browser command runner
 * @param options Overflow transition selectors and trigger action
 */
export async function verifyScrollOverflowTransition(
    browser: BrowserCommand,
    options: {
        contentSelector: string;
        label: string;
        lockedSelectors?: string[];
        settleMs?: number;
        toggleAction: () => Promise<void>;
        tolerancePx?: number;
        viewportSelector: string;
    }
): Promise<void>
{
    const {
        contentSelector,
        label,
        lockedSelectors = [],
        settleMs = 280,
        toggleAction,
        tolerancePx = 1,
        viewportSelector
    } = options;
    const labelJson = JSON.stringify(label);
    const viewportJson = JSON.stringify(viewportSelector);
    const contentJson = JSON.stringify(contentSelector);
    const lockedJson = JSON.stringify(lockedSelectors);
    const missingMsg = JSON.stringify(`${label}: missing viewport or content`);
    const nonOverflowMsg = JSON.stringify(`${label}: expected non-overflowing viewport before toggle`);
    const didNotOverflowMsg = JSON.stringify(`${label}: toggle did not cross overflow threshold`);

    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        await postPaint();
        const label = ${labelJson};
        const viewport = document.querySelector(${viewportJson});
        const content = document.querySelector(${contentJson});
        if (!viewport || !content) throw new Error(${missingMsg});
        if (viewport.scrollHeight > viewport.clientHeight + 1) {
            throw new Error(${nonOverflowMsg});
        }
        window.__overflowBaseline = {
            clientWidth: viewport.clientWidth,
            contentRect: toRect(content),
            locked: captureLocked(label, ${lockedJson})
        };
        return true;
    })()`
    );

    try
    {
        await toggleAction();
        await browser(
            "eval",
            `(async () => {
            ${SHARED_PRELUDE}
            const label = ${labelJson};
            const baseline = window.__overflowBaseline;
            if (!baseline) throw new Error(label + ': missing __overflowBaseline');
            if (${settleMs} > 0) {
                const running = runningFiniteAnimations();
                if (running.length) {
                    await Promise.race([
                        Promise.allSettled(running.map(animation => animation.finished)),
                        new Promise(resolve => setTimeout(resolve, ${settleMs}))
                    ]);
                }
            }
            await postPaint();
            const viewport = document.querySelector(${viewportJson});
            const content = document.querySelector(${contentJson});
            if (!viewport || !content) throw new Error(${missingMsg});
            if (viewport.scrollHeight <= viewport.clientHeight) {
                throw new Error(${didNotOverflowMsg});
            }
            if (Math.abs(viewport.clientWidth - baseline.clientWidth) > ${tolerancePx}) {
                throw new Error(label + ': scrollbar appearance changed viewport clientWidth ' + baseline.clientWidth + ' -> ' + viewport.clientWidth);
            }
            const afterContent = toRect(content);
            if (Math.abs(afterContent.left - baseline.contentRect.left) > ${tolerancePx} || Math.abs(afterContent.width - baseline.contentRect.width) > ${tolerancePx}) {
                throw new Error(label + ': content shifted/resized on overflow ' + JSON.stringify({ before: baseline.contentRect, after: afterContent }));
            }
            assertLocked(label, ${lockedJson}, baseline.locked, ${tolerancePx});
            return true;
        })()`
        );
        await verifyScrollGutters(browser);
    }
    finally
    {
        await browser("eval", "delete window.__overflowBaseline; true").catch(() => undefined);
    }
}

/**
 * Waits for currently running finite Web Animations and two painted frames.
 * @param browser Headless browser command runner
 * @param timeoutMs Maximum animation wait before checking next paint frames
 */
export async function waitForFiniteAnimations(browser: BrowserCommand, timeoutMs = 260): Promise<void>
{
    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        const running = runningFiniteAnimations();
        if (running.length) {
            await Promise.race([
                Promise.allSettled(running.map(animation => animation.finished)),
                new Promise(resolve => setTimeout(resolve, ${timeoutMs}))
            ]);
        }
        await postPaint();
        await postPaint();
        return true;
    })()`
    );
}

let nextMonitorSequence = 0;

/**
 * Settles async row heights, monitors frame-by-frame anchor drift relative to scrollTop delta and programmatic scrollTop writes across real wheel events, and guarantees teardown.
 * @param browser Headless browser command runner
 * @param options Wheel stability verification parameters and driver action
 */
export async function verifyWheelScrollStability(
    browser: BrowserCommand,
    options: {
        anchorSelector: string;
        expectZeroWrites: boolean;
        label: string;
        maxMountedCount?: number;
        maxMountedSelector?: string;
        runWheel: () => Promise<void>;
        settleLoadingSelector?: string;
        setupScript?: string;
        tolerancePx?: number;
        trackBeforeSpacerSelector?: string;
        trackFirstRowSelector?: string;
        viewportSelector: string;
        writeThresholdPx?: number;
    }
): Promise<void>
{
    const {
        anchorSelector,
        expectZeroWrites,
        label,
        maxMountedCount,
        maxMountedSelector = "article[data-message-id]",
        runWheel,
        setupScript = "",
        settleLoadingSelector = "[data-source-loading=true]",
        tolerancePx = 1.5,
        trackBeforeSpacerSelector,
        trackFirstRowSelector,
        viewportSelector,
        writeThresholdPx = 0.5
    } = options;
    const monitorKey = `__wheelMonitor_${++nextMonitorSequence}`;
    const monitorKeyJson = JSON.stringify(monitorKey);
    const labelJson = JSON.stringify(label);
    const viewportJson = JSON.stringify(viewportSelector);
    const anchorJson = JSON.stringify(anchorSelector);
    const loadingJson = JSON.stringify(settleLoadingSelector);
    const mountedJson = JSON.stringify(maxMountedSelector);
    const firstRowJson = JSON.stringify(trackFirstRowSelector ?? null);
    const spacerJson = JSON.stringify(trackBeforeSpacerSelector ?? null);
    const maxMountedLimit = maxMountedCount ?? null;

    await browser(
        "eval",
        `(async () => {
        ${SHARED_PRELUDE}
        ${setupScript}
        const vp = document.querySelector(${viewportJson});
        if (!vp) throw new Error(${labelJson} + ': missing viewport ' + ${viewportJson});
        let lastHeight = 0;
        let stableFrames = 0;
        for (let frame = 0; frame < 400 && stableFrames < 16; frame++) {
            await postPaint();
            const loadingCount = vp.querySelectorAll(${loadingJson}).length;
            stableFrames = loadingCount === 0 && vp.scrollHeight === lastHeight ? stableFrames + 1 : 0;
            lastHeight = vp.scrollHeight;
        }
        if (stableFrames < 16) {
            throw new Error(${labelJson} + ': viewport did not settle before wheel monitor');
        }

        const originalDesc = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
        const writes = [];
        let frameWriteDelta = 0;
        Object.defineProperty(vp, 'scrollTop', {
            configurable: true,
            get() { return originalDesc.get.call(this); },
            set(value) {
                const prev = originalDesc.get.call(this);
                const result = originalDesc.set.call(this, value);
                const actual = originalDesc.get.call(this);
                const actualDelta = actual - prev;
                frameWriteDelta += actualDelta;
                if (Math.abs(actualDelta) > ${writeThresholdPx}) {
                    writes.push({ prev: Math.round(prev * 10) / 10, next: Math.round(actual * 10) / 10, delta: Math.round(actualDelta * 10) / 10 });
                }
                return result;
            }
        });

        const state = {
            stop: false,
            done: null,
            writes,
            anomalies: [],
            rowTransitions: 0,
            spacerChanges: 0,
            cleanup: () => {
                state.stop = true;
                if (originalDesc) {
                    delete vp.scrollTop;
                }
                delete window[${monitorKeyJson}];
            }
        };
        const firstRowSel = ${firstRowJson};
        const spacerSel = ${spacerJson};
        let lastFirstRow = firstRowSel ? document.querySelector(firstRowSel)?.dataset.rowKey : undefined;
        let lastSpacer = spacerSel ? document.querySelector(spacerSel)?.style.height : undefined;
        let prevMap = new Map();
        let prevScrollTop = originalDesc.get.call(vp);
        frameWriteDelta = 0;
        state.done = (async () => {
            while (!state.stop) {
                await postPaint();
                const curScrollTop = originalDesc.get.call(vp);
                const stepWriteDelta = frameWriteDelta;
                frameWriteDelta = 0;
                if (firstRowSel) {
                    const curFirstRow = document.querySelector(firstRowSel)?.dataset.rowKey;
                    if (curFirstRow !== lastFirstRow) {
                        state.rowTransitions++;
                        lastFirstRow = curFirstRow;
                    }
                }
                if (spacerSel) {
                    const curSpacer = document.querySelector(spacerSel)?.style.height;
                    if (curSpacer !== lastSpacer) {
                        state.spacerChanges++;
                        lastSpacer = curSpacer;
                    }
                }
                const vpRect = vp.getBoundingClientRect();
                const curMap = new Map();
                const candidates = vp.querySelectorAll(${anchorJson});
                for (let index = 0; index < candidates.length; index++) {
                    const el = candidates[index];
                    const r = el.getBoundingClientRect();
                    if (r.bottom > vpRect.top + 4 && r.top < vpRect.bottom - 4) {
                        const id = el.dataset.messageId || el.id || String(index);
                        curMap.set(id, r.top);
                        const prevTop = prevMap.get(id);
                        if (prevTop !== undefined) {
                            const mismatch = (r.top - prevTop) + ((curScrollTop - stepWriteDelta) - prevScrollTop);
                            if (Math.abs(mismatch) > ${tolerancePx}) {
                                state.anomalies.push({
                                    id,
                                    mismatch: Math.round(mismatch * 100) / 100,
                                    scrollTop: Math.round(curScrollTop),
                                    writeDelta: Math.round(stepWriteDelta * 100) / 100
                                });
                            }
                        }
                    }
                }
                prevMap = curMap;
                prevScrollTop = curScrollTop;
            }
        })();
        window[${monitorKeyJson}] = state;
        return true;
    })()`
    );

    try
    {
        await runWheel();
        await browser(
            "eval",
            `(async () => {
            const state = window[${monitorKeyJson}];
            if (!state) throw new Error(${labelJson} + ': missing wheel monitor state');
            state.stop = true;
            await state.done;
            state.cleanup();
            const mounted = document.querySelectorAll(${mountedJson}).length;
            if (state.anomalies.length > 0) {
                throw new Error(${labelJson} + ': scroll anchor drift detected: ' + JSON.stringify(state.anomalies.slice(0, 8)));
            }
            if (${expectZeroWrites} && state.writes.length > 0) {
                throw new Error(${labelJson} + ': unexpected programmatic scrollTop writes: ' + JSON.stringify(state.writes.slice(0, 8)));
            }
            if (${firstRowJson} && (state.rowTransitions > 0 || state.spacerChanges > 0)) {
                throw new Error(${labelJson} + ': virtual row boundary thrashing: ' + JSON.stringify({ rowTransitions: state.rowTransitions, spacerChanges: state.spacerChanges }));
            }
            const maxMountedLimit = ${maxMountedLimit};
            if (maxMountedLimit !== null && mounted > maxMountedLimit) {
                throw new Error(${labelJson} + ': expected bounded DOM residency <= ' + maxMountedLimit + ', got ' + mounted);
            }
            return true;
        })()`
        );
    }
    finally
    {
        await browser(
            "eval",
            `(async () => { const state = window[${monitorKeyJson}]; if (!state) return true; state.stop = true; await state.done?.catch?.(() => undefined); state.cleanup(); return true; })()`
        ).catch(() => undefined);
    }
}
