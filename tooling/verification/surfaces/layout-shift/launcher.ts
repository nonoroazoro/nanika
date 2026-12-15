import { openVerifiedSurface, verifyClickStability, verifyScrollStability } from "../../layout-shift.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies launcher root list, extension view, context menu, confirmation dialog, and startup failure layout stability.
 * @param browser Headless browser command runner
 */
export async function verifyLauncherLayoutShift(browser: BrowserCommand): Promise<void>
{
    await _verifyRootScrollAndConfirm(browser);
    await _verifyExtensionListDetailsAndMenu(browser);
    await _verifyDetailPaneScroll(browser);
    await _verifyStartupFailure(browser);
}

/**
 * Verifies root search result scrolling and confirmation dialog open/cancel keep root geometry stable.
 * @param browser Headless browser command runner
 */
async function _verifyRootScrollAndConfirm(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=launcher&state=scroll-layout",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("set", "viewport", "760", "460");

    await verifyScrollStability(browser, {
        label: "launcher root viewport scroll",
        viewportSelector: ".root-viewport",
        anchorSelector: "[role=option]",
        lockedSelectors: ["input[aria-label='Search for apps and commands']"],
        maxStepPx: 110,
        stepsPerDirection: 12
    });

    await browser("fill", "input[aria-label='Search for apps and commands']", "Empty");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");

    await verifyClickStability(browser, {
        label: "launcher root confirmation dialog open",
        runClick: async () =>
        {
            await browser("press", "Enter");
        },
        waitForSelector: "[role=alertdialog]",
        lockedSelectors: ["input[aria-label='Search for apps and commands']"],
        viewportWidthSelector: ".root-viewport",
        settleMs: 260
    });

    await verifyClickStability(browser, {
        label: "launcher root confirmation dialog cancel",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector('[role=alertdialog]')",
        lockedSelectors: ["input[aria-label='Search for apps and commands']"],
        viewportWidthSelector: ".root-viewport",
        settleMs: 260
    });
}

/**
 * Verifies extension list viewport scroll, filter SegmentedControl, and ContextMenu interactions.
 * @param browser Headless browser command runner
 */
async function _verifyExtensionListDetailsAndMenu(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=launcher&state=localized-list",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("set", "viewport", "760", "460");
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "input[placeholder='Search clipboard history']");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'false'"
    );

    await verifyScrollStability(browser, {
        label: "launcher extension list scroll",
        viewportSelector: ".extension-viewport",
        anchorSelector: "[role=option]",
        lockedSelectors: ["input[placeholder='Search clipboard history']", ".detail-pane"],
        maxStepPx: 96,
        stepsPerDirection: 10
    });

    await verifyClickStability(browser, {
        label: "launcher filter segmented control click",
        runClick: async () =>
        {
            await browser("find", "role", "radio", "click", "--name", "Text", "--exact");
        },
        waitForFn:
            "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'false' && document.querySelector('.filter [role=radio][aria-checked=true]')?.textContent.trim() === 'Text'",
        lockedSelectors: ["input[placeholder='Search clipboard history']", ".filter"],
        viewportWidthSelector: ".extension-viewport"
    });

    await verifyClickStability(browser, {
        label: "launcher filter reset click",
        runClick: async () =>
        {
            await browser("find", "role", "radio", "click", "--name", "All Types", "--exact");
        },
        waitForFn:
            "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'false' && document.querySelector('.filter [role=radio][aria-checked=true]')?.textContent.trim() === 'All Types'",
        lockedSelectors: ["input[placeholder='Search clipboard history']", ".filter"],
        viewportWidthSelector: ".extension-viewport"
    });

    // ContextMenu open, menuitemcheckbox toggle, and menu close.
    await verifyClickStability(browser, {
        label: "launcher context menu open",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "\u2068Clipboard History\u2069 menu", "--exact");
        },
        waitForSelector: "[role=menu]",
        lockedSelectors: ["input[placeholder='Search clipboard history']", ".extension-viewport", ".detail-pane"],
        viewportWidthSelector: ".extension-viewport"
    });

    await verifyClickStability(browser, {
        label: "launcher context menu checkbox toggle",
        runClick: async () =>
        {
            await browser("find", "role", "menuitemcheckbox", "click", "--name", "Syntax highlighting", "--exact");
        },
        waitForFn: "!document.querySelector('[role=menu]')",
        lockedSelectors: ["input[placeholder='Search clipboard history']", ".extension-viewport", ".detail-pane"],
        viewportWidthSelector: ".extension-viewport"
    });
}

/**
 * Verifies overflowing extension detail-pane scroll stability without shifting list pane or search input.
 * @param browser Headless browser command runner
 */
async function _verifyDetailPaneScroll(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=launcher&state=text-read-error",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("set", "viewport", "760", "420");
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", ".text-document");

    await verifyScrollStability(browser, {
        label: "launcher extension detail-pane scroll",
        viewportSelector: ".detail-pane .scroll-viewport",
        anchorSelector: ".text-document",
        lockedSelectors: [".extension-view > .collection-header", ".extension-view h1"],
        maxStepPx: 96,
        stepsPerDirection: 8
    });
}

/**
 * Verifies startup failure diagnostic expand/collapse and diagnostic textarea scroll stability.
 * @param browser Headless browser command runner
 */
async function _verifyStartupFailure(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(browser, "?surface=launcher&state=startup-failure");
    await browser("wait", "--text", "Could not open or update database.");
    await browser("set", "viewport", "760", "360");

    await verifyClickStability(browser, {
        label: "launcher startup diagnostics expand",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Show diagnostics", "--exact");
        },
        waitForSelector: "#startup-diagnostic textarea",
        preservedAnchors: [{ selector: ".launcher-failure .explanation", allowVerticalShift: true }],
        viewportWidthSelector: ".launcher-failure",
        settleMs: 260
    });

    await verifyScrollStability(browser, {
        label: "launcher startup diagnostic textarea scroll",
        viewportSelector: "#startup-diagnostic textarea",
        expectScrollArea: false,
        lockedSelectors: [".launcher-failure .explanation"],
        maxStepPx: 48,
        stepsPerDirection: 4
    });

    await verifyClickStability(browser, {
        label: "launcher startup diagnostics collapse",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Hide diagnostics", "--exact");
        },
        waitForFn: "document.querySelector('#startup-diagnostic')?.hidden === true",
        preservedAnchors: [{ selector: ".launcher-failure .explanation", allowVerticalShift: true }],
        viewportWidthSelector: ".launcher-failure",
        settleMs: 260
    });
}
