import { join } from "node:path";

import { openVerifiedSurface, waitForFiniteAnimations } from "../layout-shift.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercise the unified composer config popover (grouped models, effort slider,
 * short-viewport flex shrink, roving tabindex listbox + click-to-focus slider,
 * focus handoff across mode transitions, drill-down Escape/Back focus restore,
 * native English passthrough, and standalone mode select).
 * @param browser Owned headless Chromium session
 * @param output Screenshot directory
 */
export async function verifyConversationConfig(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("set", "viewport", "1152", "864");
    await browser("set", "media", "dark");
    await browser("eval", "location.search = '?surface=launcher&state=conversation-config'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");

    await browser(
        "eval",
        `(() => {
        const trigger = document.querySelector('.config-trigger');
        const mode = document.querySelector('.conversation-status-bar [role=combobox][aria-label="Mode"]');
        const summary = document.querySelector('.conversation-summary');
        if (!trigger || !mode || !summary) throw new Error('Missing unified config trigger or standalone mode select');
        if (!trigger.textContent.includes('Gemini 4 Neon') || !trigger.textContent.includes('High')) {
            throw new Error('Unexpected initial config summary: ' + trigger.textContent);
        }
        if (summary.getBoundingClientRect().height > 30) {
            throw new Error('Compact status summary wrapped onto multiple lines');
        }
        return true;
    })()`
    );

    // Verify short viewport keeps inline ScaleSlider visible inside flex-shrinking popover.
    await browser("set", "viewport", "960", "520");
    await browser("click", ".config-trigger");
    await browser("wait", ".config-popover");
    await browser(
        "eval",
        `(() => {
        const popover = document.querySelector('.config-popover')?.getBoundingClientRect();
        const slider = document.querySelector('.config-popover [role=slider]')?.getBoundingClientRect();
        if (!popover || !slider) throw new Error('Missing popover or slider in short viewport');
        if (slider.bottom > popover.bottom + 1 || popover.top < 0) {
            throw new Error('Inline slider clipped inside short viewport: ' + JSON.stringify({ popover, slider }));
        }
        return true;
    })()`
    );

    // Return to 1152x864 and confirm 7-model list expands cleanly without premature scrollbar.
    await browser("set", "viewport", "1152", "864");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.scale-description') || document.querySelector('.config-segmented-description')) {
            throw new Error('Option descriptions must not render inside config popover');
        }
        const scrollViewport = document.querySelector('.config-options-scroll .scroll-viewport');
        if (!scrollViewport) throw new Error('Expected config options ScrollArea viewport');
        if (document.querySelector('.config-options-scroll .scroll-thumb')) {
            throw new Error('7-model list showed an unnecessary scrollbar');
        }
        if (scrollViewport.scrollHeight > scrollViewport.clientHeight + 1) {
            throw new Error('7-model list overflowed expanded viewport height');
        }
        const groups = document.querySelectorAll('.config-popover [role=group][aria-labelledby]');
        if (groups.length !== 3) {
            throw new Error('Expected 3 labelled listbox option groups, got ' + groups.length);
        }
        return true;
    })()`
    );

    // Picking a model updates selection without closing; roving tabindex enables Arrow + single Tab to slider.
    await browser("find", "role", "option", "click", "--name", "Claude Opus 5.5", "--exact");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-popover') && document.querySelector('.config-trigger')?.textContent.includes('Claude Opus 5.5')"
    );
    await browser("focus", ".config-popover [role=option][aria-selected='true']");
    // Moving across group headings or bottom dividers stays in pointer mode without flickering focus background back on.
    await browser("hover", ".config-popover [data-value='gemini-4-neon']");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-panel')?.getAttribute('data-input') === 'pointer'"
    );
    await browser("hover", ".config-popover .select-group-heading");
    await browser(
        "eval",
        `(() => {
        const panel = document.querySelector('.config-panel');
        const focused = document.querySelector('.config-popover [data-value="claude-opus-5-5"]');
        if (panel?.getAttribute('data-input') !== 'pointer' || getComputedStyle(focused).backgroundColor !== 'rgba(0, 0, 0, 0)') {
            throw new Error('Crossing group heading reset hover mode: ' + JSON.stringify({ input: panel?.getAttribute('data-input'), bg: getComputedStyle(focused).backgroundColor }));
        }
        return true;
    })()`
    );
    await browser("hover", ".config-popover .config-divider");
    await browser(
        "eval",
        `(() => {
        const panel = document.querySelector('.config-panel');
        const focused = document.querySelector('.config-popover [data-value="claude-opus-5-5"]');
        if (panel?.getAttribute('data-input') !== 'pointer' || getComputedStyle(focused).backgroundColor !== 'rgba(0, 0, 0, 0)') {
            throw new Error('Crossing footer divider reset hover mode: ' + JSON.stringify({ input: panel?.getAttribute('data-input'), bg: getComputedStyle(focused).backgroundColor }));
        }
        return true;
    })()`
    );
    await browser("press", "ArrowDown");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.config-panel')?.getAttribute('data-input') !== 'keyboard') {
            throw new Error('ArrowDown did not restore keyboard input mode');
        }
        if (document.activeElement?.getAttribute('data-value') !== 'claude-sonnet-5-5') {
            throw new Error('ArrowDown did not move focus to next option: ' + document.activeElement?.textContent);
        }
        return true;
    })()`
    );
    await browser("press", "Tab");
    await browser(
        "eval",
        `(() => {
        if (!document.activeElement?.matches('.config-popover [role=slider]')) {
            throw new Error('Tab from roving listbox did not land directly on ScaleSlider');
        }
        return true;
    })()`
    );

    // Pointer drag across the track commits AND focuses slider so immediate ArrowRight works without explicit focus.
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.config-popover')");
    await browser("click", ".config-trigger");
    await browser("wait", ".config-popover");
    await browser(
        "eval",
        `(() => {
        const track = document.querySelector('.config-popover .scale-track');
        if (!track) throw new Error('Missing ScaleSlider track');
        const rect = track.getBoundingClientRect();
        const startX = rect.left + rect.width * 0.68;
        const endX = rect.left + rect.width * 0.08;
        const y = rect.top + rect.height / 2;
        track.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: startX, clientY: y, bubbles: true }));
        track.dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, pointerType: 'mouse', buttons: 1, clientX: endX, clientY: y, bubbles: true }));
        track.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, pointerType: 'mouse', button: 0, clientX: endX, clientY: y, bubbles: true }));
        if (document.activeElement !== track) {
            throw new Error('Clicking ScaleSlider track did not focus slider');
        }
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-popover [role=slider]')?.getAttribute('aria-valuetext') === 'Low'"
    );
    // Dragging past the right edge keeps the white thumb strictly within the track bounds while dragging.
    await browser(
        "eval",
        `(() => {
        const track = document.querySelector('.config-popover .scale-track');
        if (!track) throw new Error('Missing ScaleSlider track');
        const rect = track.getBoundingClientRect();
        const startX = rect.left + rect.width * 0.1;
        const overflowX = rect.right + 80;
        const y = rect.top + rect.height / 2;
        track.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 2, pointerType: 'mouse', button: 0, clientX: startX, clientY: y, bubbles: true }));
        track.dispatchEvent(new PointerEvent('pointermove', { pointerId: 2, pointerType: 'mouse', buttons: 1, clientX: overflowX, clientY: y, bubbles: true }));
        return true;
    })()`
    );
    await waitForFiniteAnimations(browser);
    await browser(
        "eval",
        `(() => {
        const slider = document.querySelector('.config-popover .scale-slider.dragging');
        const track = document.querySelector('.config-popover .scale-track');
        const thumb = document.querySelector('.config-popover .scale-thumb');
        if (!slider || !track || !thumb) throw new Error('Missing dragging slider/track/thumb');
        const trackRect = track.getBoundingClientRect();
        const thumbRect = thumb.getBoundingClientRect();
        if (thumbRect.left < trackRect.left || thumbRect.right > trackRect.right) {
            throw new Error('ScaleSlider thumb escaped track bounds during drag: ' + JSON.stringify({ trackRect, thumbRect }));
        }
        const y = trackRect.top + trackRect.height / 2;
        track.dispatchEvent(new PointerEvent('pointerup', { pointerId: 2, pointerType: 'mouse', button: 0, clientX: trackRect.right + 80, clientY: y, bubbles: true }));
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-popover [role=slider]')?.getAttribute('aria-valuetext') === 'Extra'"
    );
    await browser("press", "ArrowLeft");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-popover [role=slider]')?.getAttribute('aria-valuetext') === 'High'"
    );
    await browser("screenshot", join(output, "config-effort-dark.png"));

    await browser("set", "media", "light");
    await browser("wait", "100");
    await browser("screenshot", join(output, "config-effort-light.png"));

    // Switching to Orchestrator keeps popover open, preserves footer height (<= 1px delta),
    // and keeps SegmentedControl indicator aligned after reopen animation.
    await browser(
        "eval",
        `(() => {
        const popover = document.querySelector('.config-popover');
        if (!popover) throw new Error('Missing popover before Orchestrator switch');
        window.__scalePopoverHeight = popover.getBoundingClientRect().height;
        return true;
    })()`
    );
    await browser("find", "role", "option", "click", "--name", "Orchestrator", "--exact");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-popover .config-segmented-control') && !document.querySelector('.config-popover [role=slider]') && document.querySelector('.config-trigger')?.textContent.includes('Orchestrator')"
    );
    await browser(
        "eval",
        `(() => {
        const height = document.querySelector('.config-popover')?.getBoundingClientRect().height ?? 0;
        if (Math.abs(height - window.__scalePopoverHeight) > 1) {
            throw new Error('Popover footer height jittered between ScaleSlider and SegmentedControl: ' + JSON.stringify({ before: window.__scalePopoverHeight, after: height }));
        }
        return true;
    })()`
    );
    await browser("find", "role", "radio", "click", "--name", "Carbon", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-trigger')?.textContent.includes('Carbon')"
    );
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.config-popover')");
    await browser("click", ".config-trigger");
    await browser("wait", ".config-popover .config-segmented-control .segmented-indicator");
    await waitForFiniteAnimations(browser);
    await browser(
        "eval",
        `(() => {
        const activeButton = document.querySelector('.config-popover .config-segmented-control [role="radio"][aria-checked="true"]');
        const indicator = document.querySelector('.config-popover .config-segmented-control .segmented-indicator');
        if (!activeButton || !indicator) throw new Error('Missing active executor radio or indicator');
        const btnRect = activeButton.getBoundingClientRect();
        const indRect = indicator.getBoundingClientRect();
        if (Math.abs(indRect.left - btnRect.left) > 1.5 || Math.abs(indRect.width - btnRect.width) > 1.5) {
            throw new Error('Segmented indicator offset after popupMotion scale: ' + JSON.stringify({ btnRect, indRect }));
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "config-orchestrator.png"));

    await browser("find", "role", "option", "click", "--name", "Claude Haiku 5.5", "--exact");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-popover') && !document.querySelector('.config-popover .config-segmented-control') && !document.querySelector('.config-popover [role=slider]') && document.querySelector('.config-trigger')?.textContent.includes('Claude Haiku 5.5')"
    );
    await browser("find", "role", "option", "click", "--name", "Gemini 4 Neon", "--exact");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-popover [role=slider]') && document.querySelector('.config-trigger')?.textContent.includes('Gemini 4 Neon')"
    );

    // Switching launcher locale to zh-Hans must keep config controls and mode labels in native English.
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.config-popover')");
    await browser("eval", "window.changeLauncherLanguage('zh-Hans'); true");
    await browser("wait", "--fn", "document.documentElement.lang === 'zh-Hans'");
    await browser("click", ".conversation-status-bar [role=combobox][aria-label='Mode']");
    await browser("find", "role", "option", "click", "--name", "Auto", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.conversation-status-bar [role=combobox][aria-label=\"Mode\"]')?.textContent.includes('Auto') && !document.querySelector('.select-options')"
    );
    await browser(
        "eval",
        `(() => {
        const barText = document.querySelector('.conversation-status-bar')?.textContent ?? '';
        if (/[\u4e00-\u9fff]/.test(barText)) {
            throw new Error('Composer status bar leaked localized text: ' + barText);
        }
        return true;
    })()`
    );
    await browser("eval", "window.changeLauncherLanguage('en'); true");
    await browser("wait", "--fn", "document.documentElement.lang === 'en'");

    await browser("set", "viewport", "460", "720");
    await browser(
        "eval",
        `(() => {
        const summary = document.querySelector('.conversation-summary');
        if (!summary || summary.getBoundingClientRect().height > 30) {
            throw new Error('Narrow status bar wrapped: ' + summary?.getBoundingClientRect().height);
        }
        if (document.documentElement.scrollWidth > window.innerWidth) {
            throw new Error('Narrow conversation overflowed horizontally');
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-config-narrow.png"));

    // Multi-select card: drill-down, Escape back restores exact source row focus, segmented control & tooltip z-index.
    await browser("set", "viewport", "1152", "864");
    await browser("set", "media", "dark");
    await openVerifiedSurface(
        browser,
        "?surface=launcher&state=conversation-config-multi",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");

    await browser("click", ".config-trigger");
    await browser("wait", ".config-drill-row");
    await browser(
        "eval",
        `(() => {
        const rows = document.querySelectorAll('.config-drill-row');
        if (rows.length !== 2) throw new Error('Expected 2 drill-down rows, got ' + rows.length);
        if (!document.querySelector('.config-popover [role=slider]')) throw new Error('Expected Effort slider under drill-down rows');
        if (!document.querySelector('.config-popover [role=radiogroup]')) throw new Error('Expected SegmentedControl under Effort slider');
        return true;
    })()`
    );
    await browser("click", ".config-popover [role=radio]:nth-of-type(3)");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.config-trigger')?.textContent.includes('Strict')"
    );
    await browser("screenshot", join(output, "config-drilldown-main.png"));

    // Click 2nd drill row (Executor), verify Escape restores focus specifically to Executor row.
    await browser("click", ".config-drill-row[data-drill-id='executor_model']");
    await browser("wait", ".config-subview");
    await browser("press", "Escape");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-drill-row') && document.activeElement?.getAttribute('data-drill-id') === 'executor_model'"
    );

    await browser("click", ".config-drill-row[data-drill-id='planner_model']");
    await browser(
        "wait",
        "--fn",
        "!!Array.from(document.querySelectorAll('.config-popover [role=option]')).find(node => node.textContent?.includes('Claude 4 Opus'))"
    );
    await browser("screenshot", join(output, "config-drilldown.png"));

    await browser("find", "role", "option", "click", "--name", "Claude 4 Opus", "--exact");
    await browser(
        "wait",
        "--fn",
        "!!document.querySelector('.config-drill-row') && document.querySelector('.config-trigger')?.textContent.includes('Claude 4 Opus')"
    );
}
