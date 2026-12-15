import {
    openVerifiedSurface,
    verifyClickStability,
    verifyScrollOverflowTransition,
    verifyScrollStability
} from "../../layout-shift.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies settings sidebar/detail scrolling, directory list scrolling, overflow gutter transitions, form controls,
 * no-hover hint/error clicks, validation controls, and error banner dismissal.
 * @param browser Headless browser command runner
 */
export async function verifySettingsLayoutShift(browser: BrowserCommand): Promise<void>
{
    await _verifySidebarAndDetailScroll(browser);
    await _verifyChatAdvancedOverflowAndTooltips(browser);
    await _verifyDefaultAndGeneralControls(browser);
    await _verifyValidationArrayAndObjectControls(browser);
    await _verifyHostErrorDismissal(browser);
}

/**
 * Verifies overflowing sidebar, detail, and directory scroll viewports, sidebar navigation clicks, and search filtering.
 * @param browser Headless browser command runner
 */
async function _verifySidebarAndDetailScroll(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=settings&state=scroll-layout",
        "input[aria-label='Maximum history entries']"
    );
    await browser("set", "viewport", "620", "460");
    await browser("fill", ".sidebar input", "Clipboard");
    await browser("wait", ".sidebar .result-field");

    await verifyScrollStability(browser, {
        label: "settings sidebar scroll (620x460)",
        viewportSelector: ".sidebar .scroll-viewport",
        anchorSelector: ".sidebar button",
        lockedSelectors: [".settings-detail-pane"],
        maxStepPx: 72,
        stepsPerDirection: 8
    });
    await browser("fill", ".sidebar input", "");

    await verifyScrollStability(browser, {
        label: "settings detail scroll (620x460)",
        viewportSelector: ".settings-detail .scroll-viewport",
        anchorSelector: ".configuration-group, .action-group, h2",
        lockedSelectors: [".sidebar"],
        maxStepPx: 96,
        stepsPerDirection: 10
    });

    await browser("set", "viewport", "920", "680");
    await browser("eval", "document.querySelector('.directory-list')?.scrollIntoView({ block: 'center' }); true");
    await verifyScrollStability(browser, {
        label: "settings directory list scroll",
        viewportSelector: ".directory-list .scroll-viewport",
        anchorSelector: ".directory-items .directory",
        lockedSelectors: [".sidebar"],
        maxStepPx: 80,
        stepsPerDirection: 6
    });

    await verifyClickStability(browser, {
        label: "settings sidebar General click",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "General", "--exact");
        },
        waitForSelector: ".general-page",
        lockedSelectors: [".sidebar"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings sidebar search filter",
        runClick: async () =>
        {
            await browser("fill", ".sidebar input", "Clipboard");
        },
        waitForSelector: ".sidebar .result-field",
        lockedSelectors: [".settings-detail-pane"],
        viewportWidthSelector: ".sidebar .scroll-viewport"
    });

    await browser("fill", ".sidebar input", "");
}

/**
 * Verifies expanding Chat Advanced settings across the overflow boundary without shifting gutters or sibling inputs,
 * plus clicking hint/error triggers directly from neutral pointer position (0, 0).
 * @param browser Headless browser command runner
 */
async function _verifyChatAdvancedOverflowAndTooltips(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=settings&state=chat",
        "[role='switch'][aria-label='Codex Enable']"
    );
    // Keep collapsed Advanced non-overflowing at 860px, then expand sections to cross into overflow.
    await browser("set", "viewport", "920", "860");
    await browser(
        "wait",
        "--fn",
        "(() => { const vp = document.querySelector('.settings-detail .scroll-viewport'); return Boolean(vp && vp.scrollHeight <= vp.clientHeight + 1); })()"
    );

    await verifyScrollOverflowTransition(browser, {
        label: "settings chat advanced expand crosses overflow boundary",
        viewportSelector: ".settings-detail .scroll-viewport",
        contentSelector: ".extension-page",
        lockedSelectors: [".sidebar", "input[aria-label='Default proxy']"],
        toggleAction: async () =>
        {
            // Expand bottom-up so upper sections expanding do not shift lower buttons mid-click.
            await browser("find", "role", "button", "click", "--name", "Antigravity Advanced", "--exact");
            await browser("find", "role", "button", "click", "--name", "Claude Code Advanced", "--exact");
            await browser("find", "role", "button", "click", "--name", "Codex Advanced", "--exact");
        }
    });

    await browser("set", "viewport", "920", "680");

    // Click SettingHint trigger directly without prior hover to guarantee click-only tooltip placement works cleanly.
    await browser("mouse", "move", "0", "0");
    await verifyClickStability(browser, {
        label: "settings hint trigger direct click without hover",
        clickSelector: "[id='settings/com.nanika.chat/field/chat.proxy'] button.setting-hint-trigger",
        waitForSelector: ".setting-tooltip:not(.is-error)",
        lockedSelectors: [
            ".sidebar",
            "input[aria-label='Default proxy']",
            "[id='settings/com.nanika.chat/field/chat.proxy'] button.inline-property-action"
        ],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    // Inline proxy failure -> SettingErrorIndicator direct click without hover.
    await browser("fill", "input[aria-label='Default proxy']", "http://127.0.0.1:7890");
    await browser("press", "Tab");
    await browser("eval", "window.failNextProxyTest(true); true");
    await verifyClickStability(browser, {
        label: "settings inline proxy test error click",
        clickSelector: "[id='settings/com.nanika.chat/field/chat.proxy'] button.inline-property-action",
        waitForSelector: "[id='settings/com.nanika.chat/field/chat.proxy'] button.setting-error-trigger",
        lockedSelectors: [".sidebar", "input[aria-label='Default proxy']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await browser("mouse", "move", "0", "0");
    await verifyClickStability(browser, {
        label: "settings error trigger direct click without hover",
        clickSelector: "[id='settings/com.nanika.chat/field/chat.proxy'] button.setting-error-trigger",
        waitForSelector: ".setting-tooltip.is-error",
        lockedSelectors: [".sidebar", "input[aria-label='Default proxy']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });
}

/**
 * Verifies default extension controls (IntegerLimit, DirectoryList, ConfirmationDialog, Enable Switch)
 * and General controls (Language Select, Theme SegmentedControl, ShortcutRecorder).
 * @param browser Headless browser command runner
 */
async function _verifyDefaultAndGeneralControls(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=settings",
        "input[aria-label='Maximum history entries']"
    );
    await browser("set", "viewport", "920", "680");

    await verifyClickStability(browser, {
        label: "settings integer limit toggle to Unlimited",
        runClick: async () =>
        {
            await browser(
                "find",
                "role",
                "button",
                "click",
                "--name",
                "\u2068Maximum history entries\u2069: Unlimited",
                "--exact"
            );
        },
        waitForFn: "document.querySelector('input[aria-label=\"Maximum history entries\"]')?.readOnly === true",
        lockedSelectors: [".sidebar", "input[aria-label='Maximum history entries']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings integer limit restore finite",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Use limit");
        },
        waitForFn: "document.querySelector('input[aria-label=\"Maximum history entries\"]')?.readOnly === false",
        lockedSelectors: [".sidebar", "input[aria-label='Maximum history entries']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings directory Add folder",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Add folder", "--exact");
        },
        waitForFn: "document.querySelectorAll('.directory-items .directory').length >= 2",
        lockedSelectors: [".sidebar", ".directory-toolbar button"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings directory Remove folder",
        clickSelector: ".directory-items .remove-folder",
        waitForFn: "document.querySelectorAll('.directory-items .directory').length === 1",
        lockedSelectors: [".sidebar", ".directory-toolbar button"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings Clear action confirmation dialog open",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
        },
        waitForSelector: "[role=alertdialog]",
        lockedSelectors: [".sidebar"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings Clear confirmation dialog cancel",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector('[role=alertdialog]')",
        lockedSelectors: [".sidebar"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings extension Enable switch toggle",
        runClick: async () =>
        {
            await browser(
                "find",
                "role",
                "switch",
                "click",
                "--name",
                "Enable \u2068Clipboard History\u2069",
                "--exact"
            );
        },
        waitForFn:
            "document.querySelector(\"[role=switch][aria-label='Enable \\u2068Clipboard History\\u2069']\")?.getAttribute('aria-checked') === 'false'",
        lockedSelectors: [".sidebar"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    // General page controls: Language Select, Theme SegmentedControl, ShortcutRecorder start & cancel.
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("wait", ".general-page");

    await verifyClickStability(browser, {
        label: "settings general Language select open",
        clickSelector: "[role=combobox][aria-label='Language']",
        waitForSelector: "[role=listbox]",
        lockedSelectors: [".sidebar", "[role=combobox][aria-label='Language']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings general Language select close",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector('[role=listbox]')",
        lockedSelectors: [".sidebar", "[role=combobox][aria-label='Language']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings general Theme segmented control switch",
        runClick: async () =>
        {
            await browser("find", "role", "radio", "click", "--name", "Dark", "--exact");
        },
        waitForFn: "document.querySelector('[role=radio][aria-checked=true]')?.textContent.trim() === 'Dark'",
        lockedSelectors: [
            ".sidebar",
            "[role=combobox][aria-label='Language']",
            "button[aria-label='Open launcher shortcut']"
        ],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings general ShortcutRecorder start recording",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Open launcher shortcut", "--exact");
        },
        waitForFn:
            "document.querySelector('button[aria-label=\"Open launcher shortcut\"]')?.getAttribute('aria-pressed') === 'true'",
        lockedSelectors: [".sidebar", "button[aria-label='Open launcher shortcut']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "settings general ShortcutRecorder cancel recording",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn:
            "document.querySelector('button[aria-label=\"Open launcher shortcut\"]')?.getAttribute('aria-pressed') === 'false'",
        lockedSelectors: [".sidebar", "button[aria-label='Open launcher shortcut']"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });
}

/**
 * Verifies structured array and optional object validation controls (`Show more`, `Add entry`, `Remove`, `Include`).
 * @param browser Headless browser command runner
 */
async function _verifyValidationArrayAndObjectControls(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=settings&state=validation",
        "input[aria-label='Sample count']"
    );
    await browser("set", "viewport", "920", "680");
    await browser(
        "eval",
        `(() => {
        const showMore = [...document.querySelectorAll('button')].find(btn => btn.textContent?.includes('Show more'));
        showMore?.scrollIntoView({ block: 'center' });
        return true;
    })()`
    );

    await verifyClickStability(browser, {
        label: "settings validation Show more click",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Show more");
        },
        waitForSelector: "input[id='setting-fixture.options-20-count']",
        lockedSelectors: [".sidebar"],
        preservedAnchors: [{ selector: "h1", allowVerticalShift: true }],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await browser(
        "eval",
        `(() => {
        const addBtn = [...document.querySelectorAll('button')].find(btn => btn.textContent?.trim() === 'Add entry');
        addBtn?.scrollIntoView({ block: 'center' });
        return true;
    })()`
    );

    await verifyClickStability(browser, {
        label: "settings validation Add entry click",
        runClick: async () =>
        {
            await browser("find", "role", "button", "click", "--name", "Add entry", "--exact");
        },
        waitForSelector: "input[id='setting-fixture.options-21-count']",
        lockedSelectors: [".sidebar"],
        preservedAnchors: [{ selector: "h1", allowVerticalShift: true }],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await browser(
        "eval",
        "document.querySelector(\".array button[aria-label^='Remove']\")?.scrollIntoView({ block: 'center' }); true"
    );

    await verifyClickStability(browser, {
        label: "settings validation Remove entry click",
        runClick: async () =>
        {
            await browser("find", "first", ".array button[aria-label^='Remove']", "click");
        },
        waitForFn: "!document.querySelector(\"input[id='setting-fixture.options-21-count']\")",
        lockedSelectors: [".sidebar"],
        preservedAnchors: [{ selector: "h1", allowVerticalShift: true }],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await browser(
        "eval",
        "document.querySelector(\"[role=switch][aria-label^='Include']\")?.scrollIntoView({ block: 'center' }); true"
    );

    await verifyClickStability(browser, {
        label: "settings validation optional object Include switch",
        runClick: async () =>
        {
            await browser("find", "first", "[role=switch][aria-label^='Include']", "click");
        },
        waitForFn:
            "document.querySelector(\"[role=switch][aria-label^='Include']\")?.getAttribute('aria-checked') === 'true'",
        lockedSelectors: [".sidebar"],
        preservedAnchors: [{ selector: "h1", allowVerticalShift: true }],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });
}

/**
 * Verifies invocation error banner dismissal and startup error retry preserve layout alignment.
 * @param browser Headless browser command runner
 */
async function _verifyHostErrorDismissal(browser: BrowserCommand): Promise<void>
{
    await openVerifiedSurface(
        browser,
        "?surface=settings&state=invocation-error",
        "input[aria-label='Maximum history entries']"
    );
    await browser("set", "viewport", "920", "680");
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("find", "role", "button", "click", "--name", "Clear history", "--exact");
    await browser("wait", "--fn", "document.documentElement.dataset.actionAttempts === '1'");
    await browser("eval", "window.finishInvocationFailure(); true");
    await browser("wait", ".settings-banner-dismiss");

    await verifyClickStability(browser, {
        label: "settings invocation notification banner dismiss",
        clickSelector: ".settings-banner-dismiss",
        waitForFn: "!document.querySelector('.settings-banner')",
        lockedSelectors: [".sidebar"],
        preservedAnchors: [{ selector: "h1", allowVerticalShift: true }],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });

    await openVerifiedSurface(
        browser,
        "?surface=settings&state=host-errors&platform=windows",
        ".window-error button"
    );
    await browser("set", "viewport", "920", "680");
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("wait", ".startup-error + button");
    await browser("eval", "window.setStartupReadFailure(false); true");
    await browser(
        "eval",
        "document.querySelector('.startup-error + button')?.scrollIntoView({ block: 'center' }); true"
    );

    await verifyClickStability(browser, {
        label: "settings startup error recovery retry",
        clickSelector: ".startup-error + button",
        waitForFn: "!document.querySelector('.startup-error')",
        lockedSelectors: [".sidebar"],
        viewportWidthSelector: ".settings-detail .scroll-viewport"
    });
}
