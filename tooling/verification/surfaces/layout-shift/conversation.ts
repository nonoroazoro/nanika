import {
    openVerifiedSurface,
    verifyClickStability,
    verifyHorizontalScrollStability,
    verifyScrollStability,
    verifyWheelScrollStability
} from "../../layout-shift.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies conversation scroll viewports and interactive controls maintain zero post-paint layout shift.
 * @param browser Headless browser command runner
 */
export async function verifyConversationLayoutShift(browser: BrowserCommand): Promise<void>
{
    await _verifyRichTranscriptAndControls(browser);
    await _verifySlowUpwardScrollZeroWrites(browser);
    await _verifyPermissions(browser);
    await _verifyConfigPopover(browser);
    await _verifyOnboardingScroll(browser);
}

/**
 * Checks verification errors on any outgoing page, opens a launcher state, and enters the conversation view.
 * @param browser Headless browser command runner
 * @param state Launcher fixture variant query value
 * @param readySelector Selector confirming the conversation view is interactive
 */
async function _openConversation(
    browser: BrowserCommand,
    state: string,
    readySelector: string
): Promise<void>
{
    await openVerifiedSurface(
        browser,
        `?surface=launcher&state=${state}`,
        "input[aria-label='Search for apps and commands']"
    );
    await browser("press", "Enter");
    await browser("wait", readySelector);
}

/**
 * Verifies slow upward/downward transcript scroll, wide tables/code horizontal scroll, activity toggles,
 * question rail, context details, rename, model select, and composer interactions.
 * @param browser Headless browser command runner
 */
async function _verifyRichTranscriptAndControls(browser: BrowserCommand): Promise<void>
{
    await _openConversation(browser, "conversation-submit", "[data-composer]");
    await browser("set", "viewport", "1280", "900");
    await browser("set", "media", "light", "no-preference");

    await browser(
        "eval",
        `(() => {
        const wideTable = [
            '| Column One | Column Two | Column Three | Column Four | Column Five | Column Six | Column Seven | Column Eight |',
            '| --- | --- | --- | --- | --- | --- | --- | --- |',
            '| Alpha value wide cell | Bravo value wide cell | Charlie value wide cell | Delta value wide cell | Echo value wide cell | Foxtrot value wide cell | Golf value wide cell | Hotel value wide cell |',
            '| 1001 | 2002 | 3003 | 4004 | 5005 | 6006 | 7007 | 8008 |'
        ].join('\\n');
        const wideCode = [
            '\`\`\`ts',
            'export const longIdentifierNameForHorizontalScrollVerification = "segment-alpha-beta-gamma-delta-epsilon-zeta-eta-theta-iota-kappa-lambda-mu-nu-xi-omicron-pi-rho-sigma-tau-upsilon-phi-chi-psi-omega";',
            'export function verifyStableWidth(input: string): string { return input.repeat(4); }',
            '\`\`\`'
        ].join('\\n');
        const richAnswer = [
            'First analytical paragraph examining layout shift geometry across virtualized rows and markdown blocks.',
            '',
            wideTable,
            '',
            wideCode,
            '',
            'Closing summary paragraph verifying multi-block vertical rhythm remains constant.'
        ].join('\\n');
        const items = [];
        for (let turn = 0; turn < 12; turn++) {
            items.push({
                id: 'ls-user-' + turn,
                role: 'user',
                text: 'Turn ' + turn + ': audit scroll stability and markdown container alignment.'
            });
            if (turn === 5 || turn === 11) {
                items.push({
                    id: 'ls-tool-' + turn,
                    role: 'tool',
                    text: Array.from({ length: 18 }, (_, line) => 'line ' + line + ': checked container box parity').join('\\n'),
                    details: {
                        activity: true,
                        timestamp: null,
                        durationMs: 420,
                        turnId: 'ls-turn-' + turn,
                        turnDurationMs: 1450,
                        summary: turn === 5 ? 'Inspected mid-transcript layout' : 'Inspected tail layout',
                        attachments: []
                    }
                });
            }
            items.push({
                id: 'ls-assistant-' + turn,
                role: 'assistant',
                text: turn % 3 === 0 ? richAnswer : 'Turn ' + turn + ' explanation with **bold alignment** and multi-line markdown content.\\n\\n' + 'Stable prose paragraph. '.repeat(14)
            });
        }
        window.publishContinuousTranscript(items);
        return true;
    })()`
    );

    await browser(
        "wait",
        "--fn",
        "Boolean(document.querySelector('article[data-message-id=ls-assistant-11] .markdown-body'))"
    );
    await browser(
        "eval",
        `(async () => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        let height = 0;
        let stable = 0;
        for (let frame = 0; frame < 400 && stable < 16; frame++) {
            await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
            stable = viewport.scrollHeight === height ? stable + 1 : 0;
            height = viewport.scrollHeight;
        }
        if (stable < 16) throw new Error('Transcript never settled before layout-shift scroll checks');
        return true;
    })()`
    );

    await verifyScrollStability(browser, {
        label: "conversation transcript vertical scroll",
        viewportSelector: ".conversation-scroll .scroll-viewport",
        anchorSelector: ".markdown-body, article[data-role=user] .message-body, .activity-summary",
        gutterContentSelector: ".messages",
        lockedSelectors: [".conversation > header", ".composer-row", ".conversation-actions"],
        maxStepPx: 140,
        stepsPerDirection: 24,
        tolerancePx: 2,
        horizontalTolerancePx: 1
    });

    await browser(
        "eval",
        "(() => { document.querySelector('.conversation-scroll .scroll-viewport')?.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true })); document.querySelector('.table-scroll')?.scrollIntoView({ block: 'center' }); return true; })()"
    );
    await verifyHorizontalScrollStability(browser, {
        label: "conversation table horizontal scroll",
        viewportSelector: ".table-scroll",
        anchorSelector: "table",
        lockedSelectors: [".conversation > header", ".composer-row", ".conversation-scroll .scroll-viewport"]
    });

    await browser(
        "eval",
        "(() => { document.querySelector('.conversation-scroll .scroll-viewport')?.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true })); document.querySelector('.code-content')?.scrollIntoView({ block: 'center' }); return true; })()"
    );
    await verifyHorizontalScrollStability(browser, {
        label: "conversation code-block horizontal scroll",
        viewportSelector: ".code-content",
        anchorSelector: ".text-document",
        lockedSelectors: [".conversation > header", ".composer-row", ".conversation-scroll .scroll-viewport"]
    });

    await browser(
        "eval",
        `(() => {
        window.__lsOriginalClipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
        Object.defineProperty(navigator, 'clipboard', {
            configurable: true,
            value: { write: async () => {} }
        });
        return true;
    })()`
    );
    try
    {
        await verifyClickStability(browser, {
            label: "conversation code copy click",
            clickSelector: ".code-copy",
            waitForSelector: ".code-copy.copied",
            lockedSelectors: [".conversation > header", ".composer-row", ".code-content"],
            viewportWidthSelector: ".conversation-scroll .scroll-viewport"
        });

        await browser(
            "eval",
            "document.querySelector('article[data-message-id=ls-assistant-11]')?.scrollIntoView({ block: 'center' }); true"
        );
        await browser("hover", "article[data-message-id=ls-assistant-11]");
        await verifyClickStability(browser, {
            label: "conversation message copy click",
            clickSelector: "article[data-message-id=ls-assistant-11] .message-actions button",
            waitForFn:
                "document.querySelector('article[data-message-id=ls-assistant-11] .message-actions button')?.classList.contains('copied') || document.querySelector('article[data-message-id=ls-assistant-11] .message-actions button')?.getAttribute('aria-label') === 'Copied'",
            lockedSelectors: [
                ".conversation > header",
                ".composer-row",
                "article[data-message-id=ls-assistant-11] .message-body"
            ],
            viewportWidthSelector: ".conversation-scroll .scroll-viewport"
        });
    }
    finally
    {
        await browser(
            "eval",
            `(() => {
            if (window.__lsOriginalClipboard) {
                Object.defineProperty(navigator, 'clipboard', window.__lsOriginalClipboard);
            } else {
                delete navigator.clipboard;
            }
            delete window.__lsOriginalClipboard;
            return true;
        })()`
        ).catch(() => undefined);
    }

    // Mid-transcript activity expand/collapse locking visible sibling above it and container width.
    await browser(
        "eval",
        `(async () => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        for (let fraction = 0.65; fraction >= 0; fraction -= 0.1) {
            viewport.dispatchEvent(new WheelEvent('wheel', { deltaY: -120, bubbles: true }));
            viewport.scrollTop = Math.floor(viewport.scrollHeight * fraction);
            await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 40)));
            if (document.querySelector('article[data-message-id=ls-user-5] .message-body')) break;
        }
        return true;
    })()`
    );
    await browser("wait", "article[data-message-id=ls-user-5] .message-body");
    await browser(
        "eval",
        `(() => {
        const userMid = document.querySelector('article[data-message-id=ls-user-5] .message-body');
        const midSummary = [...document.querySelectorAll('.activity-summary')].find(el =>
            userMid && (userMid.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING)
        );
        if (!userMid || !midSummary) throw new Error('Missing mid-transcript activity summary');
        userMid.setAttribute('data-ls-above-mid', '1');
        midSummary.setAttribute('data-ls-mid-activity', '1');
        midSummary.scrollIntoView({ block: 'center' });
        return true;
    })()`
    );
    await verifyClickStability(browser, {
        label: "conversation mid-transcript activity expand",
        clickSelector: "[data-ls-mid-activity='1']",
        waitForFn: "document.querySelector(\"[data-ls-mid-activity='1']\")?.getAttribute('aria-expanded') === 'true'",
        lockedSelectors: [".conversation > header", ".composer-row"],
        preservedAnchors: [{ selector: "[data-ls-above-mid='1']" }],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation mid-transcript activity collapse",
        clickSelector: "[data-ls-mid-activity='1']",
        waitForFn: "document.querySelector(\"[data-ls-mid-activity='1']\")?.getAttribute('aria-expanded') === 'false'",
        lockedSelectors: [".conversation > header", ".composer-row"],
        preservedAnchors: [{ selector: "[data-ls-above-mid='1']" }],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    // Bottom activity expand/collapse at tail position.
    await browser(
        "eval",
        `(() => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        viewport.scrollTop = viewport.scrollHeight;
        return true;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        const summary = [...document.querySelectorAll('.activity-summary')].at(-1);
        if (!summary) throw new Error('Missing bottom activity summary');
        summary.setAttribute('data-ls-bottom-activity', '1');
        return true;
    })()`
    );
    await verifyClickStability(browser, {
        label: "conversation bottom activity expand",
        clickSelector: "[data-ls-bottom-activity='1']",
        waitForFn:
            "document.querySelector(\"[data-ls-bottom-activity='1']\")?.getAttribute('aria-expanded') === 'true'",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation bottom activity collapse",
        clickSelector: "[data-ls-bottom-activity='1']",
        waitForFn:
            "document.querySelector(\"[data-ls-bottom-activity='1']\")?.getAttribute('aria-expanded') === 'false'",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    // Latest-message button click while scrolled upward.
    await browser(
        "eval",
        `(() => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        viewport.dispatchEvent(new WheelEvent('wheel', { deltaY: -180, bubbles: true }));
        viewport.scrollTop = Math.max(0, Math.floor(viewport.scrollHeight * 0.25));
        return true;
    })()`
    );
    await browser("wait", ".latest-message");
    await verifyClickStability(browser, {
        label: "conversation latest-message click",
        clickSelector: ".latest-message",
        waitForFn: "!document.querySelector('.latest-message')",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport",
        settleMs: 360
    });

    // Question rail toggle, overflow scroll (under compact height), filter typing, and entry click.
    await browser("set", "viewport", "960", "460");
    await verifyClickStability(browser, {
        label: "conversation question rail open",
        clickSelector: ".question-rail",
        waitForSelector: ".question-directory",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyScrollStability(browser, {
        label: "conversation question list scroll",
        viewportSelector: ".question-list .scroll-viewport",
        anchorSelector: ".question-entry",
        lockedSelectors: [".conversation > header", ".composer-row", ".question-filter"],
        maxStepPx: 90,
        stepsPerDirection: 6
    });
    await verifyClickStability(browser, {
        label: "conversation question filter type",
        runClick: async () =>
        {
            await browser("fill", ".question-filter", "Turn 3");
        },
        waitForFn:
            "document.querySelectorAll('.question-entry').length >= 1 && document.querySelector('.question-entry')?.textContent.includes('Turn 3')",
        lockedSelectors: [".conversation > header", ".composer-row", ".question-filter"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation question entry click",
        clickSelector: ".question-entry",
        waitForSelector: "article.question-highlight",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport",
        settleMs: 320
    });
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.question-directory')");

    // Context details popup + scroll (compact height) + copy + close.
    await browser("set", "viewport", "960", "280");
    await verifyClickStability(browser, {
        label: "conversation context details open",
        clickSelector: ".context-details-trigger",
        waitForSelector: ".conversation-details .copy-button",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyScrollStability(browser, {
        label: "conversation context details scroll",
        viewportSelector: ".conversation-details-scroll .scroll-viewport",
        anchorSelector: ".conversation-context > div",
        gutterContentSelector: ".conversation-context",
        lockedSelectors: [".conversation > header", ".composer-row"],
        maxStepPx: 48,
        stepsPerDirection: 4
    });
    await verifyClickStability(browser, {
        label: "conversation context details copy",
        clickSelector: ".conversation-details .copy-button",
        waitForSelector: ".conversation-details .copy-button.copied",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation context details close",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector('.conversation-details')",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    await browser("set", "viewport", "1280", "900");

    // Inline conversation rename open & cancel keeps header, viewport, and composer aligned.
    await verifyClickStability(browser, {
        label: "conversation rename open",
        clickSelector: "[aria-label='Rename conversation']",
        waitForSelector: "input[aria-label='Conversation title']",
        lockedSelectors: [".conversation > header", ".composer-row", ".conversation-actions"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation rename cancel",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector(\"input[aria-label='Conversation title']\")",
        lockedSelectors: [".conversation > header", ".composer-row", ".conversation-actions"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    // Model Select open & close.
    await verifyClickStability(browser, {
        label: "conversation model select open",
        clickSelector: ".conversation-status-bar [role=combobox]",
        waitForSelector: ".select-options",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation model select close",
        runClick: async () =>
        {
            await browser("press", "Escape");
        },
        waitForFn: "!document.querySelector('.select-options')",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    // Composer slash command completions open + option click close.
    await verifyClickStability(browser, {
        label: "conversation command completion open",
        runClick: async () =>
        {
            await browser("focus", "[data-composer]");
            await browser("fill", "[data-composer]", "/");
        },
        waitForSelector: ".command-completions-scroll .scroll-viewport",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation command completion select",
        clickSelector: ".command-completions [role=option]",
        waitForFn: "!document.querySelector('.command-completions-scroll')",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    // Composer multiline scroll stability.
    await browser(
        "fill",
        "[data-composer]",
        Array.from({ length: 28 }, (_, index) => `Composer line ${index}`).join("\n")
    );
    await browser(
        "wait",
        "--fn",
        "(() => { const vp = document.querySelector('.composer-scroll [data-scroll-area-viewport]'); return Boolean(vp && vp.scrollHeight > vp.clientHeight + 8); })()"
    );
    await verifyScrollStability(browser, {
        label: "conversation composer multiline scroll",
        viewportSelector: ".composer-scroll [data-scroll-area-viewport]",
        anchorSelector: "[data-composer]",
        lockedSelectors: [".conversation > header", ".conversation-status-bar"],
        maxStepPx: 72,
        stepsPerDirection: 6
    });

    // Attachment insert and remove keeps header and transcript width stable.
    await browser("fill", "[data-composer]", "Draft with attachment");
    await verifyClickStability(browser, {
        label: "conversation attach files",
        clickSelector: ".composer-attach",
        waitForSelector: ".composer-attachment",
        lockedSelectors: [".conversation > header", ".conversation-status-bar"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
    await verifyClickStability(browser, {
        label: "conversation remove attachment chip",
        clickSelector: ".composer-attachment button",
        waitForFn: "document.querySelectorAll('.composer-attachment').length === 1",
        lockedSelectors: [".conversation > header", ".conversation-status-bar"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
}

/**
 * Verifies floating permission detail scroll (at compact height) and button click keep layout locked.
 * @param browser Headless browser command runner
 */
async function _verifyPermissions(browser: BrowserCommand): Promise<void>
{
    await _openConversation(browser, "conversation", "[data-composer]");
    await browser("set", "viewport", "960", "700");
    await browser("wait", "--text", "Message read unavailable");
    await browser("find", "role", "button", "click", "--name", "Try again", "--exact");
    await browser("wait", ".permission-footer button[data-tone='allow']");
    await browser("set", "viewport", "760", "340");

    await verifyScrollStability(browser, {
        label: "conversation permission detail scroll",
        viewportSelector: ".permission-detail-scroll .scroll-viewport",
        anchorSelector: ".permission-description",
        lockedSelectors: [".conversation > header", ".composer-row"],
        maxStepPx: 36,
        stepsPerDirection: 4
    });

    await browser("set", "viewport", "960", "700");
    await verifyClickStability(browser, {
        label: "conversation permission allow click",
        clickSelector: ".permission-footer button[data-tone='allow']",
        waitForFn: "!document.querySelector('.permission-card')",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
}

/**
 * Verifies conversation config popover scrolling, slider drag/click, genuine model/control transition, and drill-down.
 * @param browser Headless browser command runner
 */
async function _verifyConfigPopover(browser: BrowserCommand): Promise<void>
{
    await _openConversation(browser, "conversation-config", ".config-trigger");
    await browser("set", "viewport", "760", "340");

    await verifyClickStability(browser, {
        label: "conversation config popover open",
        clickSelector: ".config-trigger",
        waitForSelector: ".config-popover",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    await verifyScrollStability(browser, {
        label: "conversation config options scroll",
        viewportSelector: ".config-options-scroll .scroll-viewport",
        anchorSelector: ".config-popover [role=option], .config-popover [role=slider]",
        lockedSelectors: [".conversation > header", ".composer-row", ".config-popover"],
        maxStepPx: 48,
        stepsPerDirection: 6
    });

    await verifyClickStability(browser, {
        label: "conversation config scale slider track click",
        runClick: async () =>
        {
            await browser(
                "eval",
                `(() => {
                const track = document.querySelector('.config-popover .scale-track');
                const rect = track.getBoundingClientRect();
                const x = rect.left + rect.width * 0.08;
                const y = rect.top + rect.height / 2;
                track.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: x, clientY: y, bubbles: true }));
                track.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: x, clientY: y, bubbles: true }));
                return true;
            })()`
            );
        },
        waitForFn: "document.querySelector('.config-popover [role=slider]')?.getAttribute('aria-valuetext') === 'Low'",
        lockedSelectors: [".conversation > header", ".composer-row", ".config-popover"]
    });

    await verifyClickStability(browser, {
        label: "conversation config model switch to Orchestrator",
        runClick: async () =>
        {
            await browser("find", "role", "option", "click", "--name", "Orchestrator", "--exact");
        },
        waitForFn:
            "Boolean(document.querySelector('.config-popover .config-segmented-control') && document.querySelector('.config-trigger')?.textContent.includes('Orchestrator'))",
        lockedSelectors: [".conversation > header", ".composer-row"]
    });

    await verifyClickStability(browser, {
        label: "conversation config segmented executor switch",
        runClick: async () =>
        {
            await browser("find", "role", "radio", "click", "--name", "Carbon", "--exact");
        },
        waitForFn: "Boolean(document.querySelector('.config-trigger')?.textContent.includes('Carbon'))",
        lockedSelectors: [".conversation > header", ".composer-row", ".config-popover"]
    });

    await _openConversation(browser, "conversation-config-multi", ".config-trigger");
    await browser("set", "viewport", "960", "680");
    await browser("click", ".config-trigger");
    await browser("wait", ".config-drill-row");

    await verifyClickStability(browser, {
        label: "conversation config multi drill-down open",
        clickSelector: ".config-drill-row",
        waitForSelector: ".config-back-button",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });

    await verifyClickStability(browser, {
        label: "conversation config multi drill-down back",
        clickSelector: ".config-back-button",
        waitForSelector: ".config-drill-row",
        lockedSelectors: [".conversation > header", ".composer-row"],
        viewportWidthSelector: ".conversation-scroll .scroll-viewport"
    });
}

/**
 * Verifies onboarding setup view scroll stability under compact viewport height.
 * @param browser Headless browser command runner
 */
async function _verifyOnboardingScroll(browser: BrowserCommand): Promise<void>
{
    await _openConversation(browser, "conversation-setup", ".conversation-onboarding-scroll .scroll-viewport");
    await browser("set", "viewport", "760", "320");

    await verifyScrollStability(browser, {
        label: "conversation onboarding scroll",
        viewportSelector: ".conversation-onboarding-scroll .scroll-viewport",
        anchorSelector:
            ".conversation-onboarding-body button, .conversation-onboarding-body h1, .conversation-onboarding-body h2",
        gutterContentSelector: ".conversation-empty",
        lockedSelectors: [".conversation > header"],
        maxStepPx: 64,
        stepsPerDirection: 6
    });
}

/**
 * Verifies slow upward wheel scrolling produces zero programmatic scrollTop writes in normal-sized conversations
 * and zero visual anchor jitter across large virtualized Chinese multi-chunk Markdown transcripts.
 * @param browser Headless browser command runner
 */
async function _verifySlowUpwardScrollZeroWrites(browser: BrowserCommand): Promise<void>
{
    const buildTranscriptSetup = (turns: number) => `
        const zhItem = (n) => n + ". **施法者与武器词缀/基底**：法器 (Focus) 所有法术 \`+1\` 与亵渎召唤 \`+1\` (\`Amanamu's\`) 改为前缀；法杖/长杖/法器伤害前缀统一改为 \`more\`（额外总增）数值并新增一批法杖/长杖/短杖后缀；细杖、弓、战弩（\`Stout Crossbow\` 停止获取、\`Flexed Crossbow\` 需求等级降至 67）及长矛多项基底词缀与攻速调整。";
        const items = [];
        for (let t = 0; t < ${turns}; t++) {
            items.push({ id: "zw-u-" + t, role: "user", text: t % 2 === 0 ? "完整文档在那" : "总结 POE2 1.0 Patch Notes 第 " + t + " 部分" });
            items.push({
                id: "zw-act-" + t,
                role: "tool",
                text: "checked file " + t,
                details: { activity: true, timestamp: null, durationMs: 420, turnId: "zw-turn-" + t, turnDurationMs: 1200, summary: "执行记录 " + t, attachments: [] }
            });
            const count = t % 6 === 0 ? 120 : (t % 2 === 0 ? 18 : 6);
            const body = "## 第 " + t + " 节更新汇总\\n\\n" + Array.from({ length: count }, (_, i) => zhItem(i + 1)).join("\\n");
            items.push({ id: "zw-a-" + t, role: "assistant", text: body });
        }
        window.publishContinuousTranscript(items);
    `;

    // 1. Normal conversation (16 turns = 48 rows <= 60): unvirtualized, zero scrollTop writes.
    await _openConversation(browser, "conversation-submit", "[data-composer]");
    await browser("set", "viewport", "860", "640");
    await verifyWheelScrollStability(browser, {
        label: "unvirtualized slow upward scroll (16 turns)",
        viewportSelector: ".conversation-scroll .scroll-viewport",
        anchorSelector: "article[data-message-id]",
        setupScript: buildTranscriptSetup(16),
        expectZeroWrites: true,
        tolerancePx: 2,
        runWheel: async () =>
        {
            await browser("mouse", "move", "430", "320");
            for (let step = 0; step < 36; step++)
            {
                await browser("mouse", "wheel", "-80");
            }
            await browser("wait", "220");
        }
    });

    // 2. Large virtualized conversation (30 turns = 90 rows > 60): bounded residency, zero anchor jitter across scroll + idle settle.
    await _openConversation(browser, "conversation-submit", "[data-composer]");
    await browser("set", "viewport", "860", "640");
    await verifyWheelScrollStability(browser, {
        label: "virtualized slow upward scroll (30 turns)",
        viewportSelector: ".conversation-scroll .scroll-viewport",
        anchorSelector: "article[data-message-id]",
        setupScript: buildTranscriptSetup(30),
        expectZeroWrites: false,
        maxMountedSelector: "article[data-message-id]",
        maxMountedCount: 80,
        tolerancePx: 2,
        runWheel: async () =>
        {
            await browser("mouse", "move", "430", "320");
            for (let step = 0; step < 48; step++)
            {
                await browser("mouse", "wheel", "-80");
            }
            await browser("wait", "240");
        }
    });

    // 3. Large virtualized conversation (55 turns = 165 rows > 60) at bottom edge:
    // scrolling up ~90px and back down must cause 0 row boundary thrashing, 0 spacer shifts,
    // 0 programmatic scrollTop writes, and 0 frame mismatches.
    await _openConversation(browser, "conversation-submit", "[data-composer]");
    await browser("set", "viewport", "960", "700");
    await verifyWheelScrollStability(browser, {
        label: "bottom-edge up/down scroll (55 turns)",
        viewportSelector: ".conversation-scroll .scroll-viewport",
        anchorSelector: "article[data-message-id=edge-u-54]",
        setupScript: `
            const zh = "覆盖同一武器大类的主流升华，直接给出 Top N 角色清单与可直接导入分析的 \`account\` / \`character\`。\\n\\n";
            const items = [];
            for (let t = 0; t < 55; t++) {
                items.push({ id: "edge-u-" + t, role: "user", text: t === 54 ? "你可以测试" : "问题 " + t });
                items.push({
                    id: "edge-act-" + t,
                    role: "tool",
                    text: "step " + t,
                    details: { activity: true, timestamp: null, durationMs: 400, turnId: "edge-turn-" + t, turnDurationMs: 1200, summary: "执行记录 " + t, attachments: [] }
                });
                const body = t % 2 === 0
                    ? "## 回复 " + t + "\\n\\n" + Array.from({ length: 16 }, (_, i) => (i + 1) + ". " + zh).join("")
                    : "## 短回复 " + t + "\\n\\n简短结论。";
                items.push({ id: "edge-a-" + t, role: "assistant", text: body });
            }
            window.publishContinuousTranscript(items);
        `,
        expectZeroWrites: true,
        writeThresholdPx: 0.25,
        tolerancePx: 1.5,
        trackFirstRowSelector: ".virtual-row",
        trackBeforeSpacerSelector: ".virtual-list > div",
        runWheel: async () =>
        {
            await browser("mouse", "move", "480", "350");
            for (let step = 0; step < 6; step++)
            {
                await browser("mouse", "wheel", "-15");
            }
            await browser("wait", "200");
            for (let step = 0; step < 15; step++)
            {
                await browser("mouse", "wheel", "10");
            }
            await browser("wait", "200");
        }
    });
}
