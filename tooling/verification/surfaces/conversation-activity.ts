import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify one stable execution row before the first token, during streaming and after completion.
 * @param browser Owned Chromium session
 * @param output Screenshot directory
 */
export async function verifyConversationActivity(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("set", "media", "light", "no-preference");
    await browser("set", "viewport", "960", "720");
    await browser("fill", "[data-composer]", "");
    await browser("eval", "window.publishActivityPhase(0); true");
    await browser("wait", ".working-indicator");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-role=user] .message-body')?.textContent.includes('Please inspect')"
    );
    await browser(
        "eval",
        `(() => {
        const record = document.querySelector('.activity-details');
        window.activityRecord = record;
        window.pendingUser = document.querySelector('article[data-role=user]');
        window.pendingBody = window.pendingUser.querySelector('.message-body');
        window.pendingBodyHeight = window.pendingBody.getBoundingClientRect().height;
        window.composerBounds = document.querySelector('.composer-row').getBoundingClientRect().toJSON();
        if (document.querySelectorAll('.activity-details').length !== 1) throw new Error('Duplicate status before tokens');
        if (document.querySelector('article[data-role=assistant]')) throw new Error('Empty answer displayed');
        if (Math.abs(record.getBoundingClientRect().left - document.querySelector('.message-log').getBoundingClientRect().left) > 1) throw new Error('Activity has extra left inset');
        if (record.querySelector('.stop-task')) throw new Error('Removed stop control remains');
        const mark = record.querySelector('.working-mark');
        const label = record.querySelector('.working-label');
        const dotBounds = mark.getBoundingClientRect(), labelBounds = label.getBoundingClientRect();
        if (Math.abs((dotBounds.top + dotBounds.bottom - labelBounds.top - labelBounds.bottom) / 2) > .5) throw new Error('Indicator and text are not centered');
        const buttons = document.querySelectorAll('.composer-actions [data-composer-action]');
        if (buttons.length !== 1) throw new Error('Expected single morphing composer action button');
        const stopButton = buttons[0];
        if (!stopButton.classList.contains('stop-button') || stopButton.getAttribute('data-composer-action') !== 'stop' || stopButton.type !== 'button' || stopButton.disabled || stopButton.getAttribute('aria-keyshortcuts') !== null) {
            throw new Error('Empty working composer must expose clickable Stop without Enter shortcut');
        }
        window.primaryComposerAction = stopButton;
        window.stopBaselineEvents = document.documentElement.dataset.viewEventCount ?? '0';
        if (label.textContent !== 'Working') throw new Error('Unexpected working label: ' + label.textContent);
        const animation = label.getAnimations()[0];
        if (!animation) throw new Error('Working text has no breathing animation');
        animation.pause(); animation.currentTime = 0;
        const low = getComputedStyle(label).opacity;
        animation.currentTime = 1000;
        if (Number(getComputedStyle(label).opacity) <= Number(low)) throw new Error('Working text does not breathe');
        animation.play();
        return true;
    })()`
    );
    await browser("focus", "[data-composer]");
    await browser("press", "Enter");
    await browser(
        "eval",
        "if ((document.documentElement.dataset.viewEventCount ?? '0') !== window.stopBaselineEvents) throw new Error('Enter triggered Stop on an empty working composer'); true"
    );
    await browser("type", "[data-composer]", "Steer draft");
    await browser("wait", ".composer-actions [data-composer-action='send'].send-button");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector('.composer-actions [data-composer-action]');
        if (button !== window.primaryComposerAction || button.type !== 'submit' || button.disabled || button.getAttribute('aria-keyshortcuts') !== 'Enter') {
            throw new Error('Typing while working did not morph Stop in place into enabled Send');
        }
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "x".repeat(32769));
    await browser("wait", ".composer-actions [data-composer-action='stop'].stop-button");
    await browser(
        "eval",
        `(() => {
        const stopButton = document.querySelector('.composer-actions [data-composer-action="stop"].stop-button');
        if (!stopButton || stopButton.disabled) throw new Error('Oversized draft while working must keep Stop reachable');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "");
    await browser("wait", ".composer-actions [data-composer-action='stop'].stop-button");
    await browser(
        "eval",
        "if (document.querySelector('.composer-actions [data-composer-action]') !== window.primaryComposerAction) throw new Error('Clearing input did not morph Send back in place to Stop'); true"
    );
    await browser("wait", "450");
    await browser("screenshot", join(output, "activity-before-tokens.png"));
    await browser("set", "media", "light", "reduced-motion");
    await browser(
        "eval",
        "if (document.querySelector('.working-label').getAnimations().length || document.querySelector('.working-mark').getAnimations().length) throw new Error('Working motion ignores reduced motion'); true"
    );
    await browser("set", "media", "light", "no-preference");
    await browser("eval", "window.publishActivityPhase(1); true");
    await browser("wait", "article[data-role=assistant] .markdown-body");
    await browser(
        "eval",
        `(() => {
        const record = document.querySelector('.activity-details');
        const answer = document.querySelector('article[data-role=assistant]');
        if (record !== window.activityRecord) throw new Error('First activity remounted the execution row');
        if (document.querySelector('article[data-role=user]') !== window.pendingUser) throw new Error('Native acknowledgement remounted the user message');
        if (window.pendingUser.querySelector('.message-body') !== window.pendingBody || !window.pendingBody.textContent.includes('Please inspect')) throw new Error('Native acknowledgement blanked displayed content');
        if (Math.abs(window.pendingBody.getBoundingClientRect().height - window.pendingBodyHeight) > .5) throw new Error('Native acknowledgement shifted message height');
        const composer = document.querySelector('.composer-row').getBoundingClientRect();
        if (Math.abs(composer.top - window.composerBounds.top) > .5 || Math.abs(composer.height - window.composerBounds.height) > .5) throw new Error('Working transition shifted composer');
        if (getComputedStyle(document.querySelector('.message-log')).opacity !== '1') throw new Error('Working dims entire transcript');
        if (!(record.compareDocumentPosition(answer) & Node.DOCUMENT_POSITION_FOLLOWING)) throw new Error('Streaming appeared above execution');
        if (document.querySelectorAll('.working-indicator').length !== 1) throw new Error('Duplicated running status');
        if (record.querySelector('.activity-panel').inert || record.querySelector('.activity-summary').getAttribute('aria-expanded') !== 'true') throw new Error('Running details did not expand automatically');
        return true;
    })()`
    );
    await browser("set", "media", "dark");
    await browser("screenshot", join(output, "activity-streaming.png"));
    await browser("wait", "--text", "Ran rg needle");
    await browser("click", ".activity-summary");
    await browser("eval", "window.publishActivityPhase(1); true");
    await browser("wait", "--fn", "document.querySelector('.activity-panel').inert");
    await browser("click", ".activity-summary");
    await browser("wait", "--fn", "!document.querySelector('.activity-panel').inert");
    await browser(
        "eval",
        "window.beforeExplicitStopCount = Number(document.documentElement.dataset.viewEventCount ?? 0); true"
    );
    await browser("click", "[data-composer-action='stop']");
    await browser(
        "wait",
        "--fn",
        "Number(document.documentElement.dataset.viewEventCount ?? 0) === window.beforeExplicitStopCount + 1"
    );
    await browser("eval", "window.publishActivityPhase(2); true");
    await browser("wait", "--fn", "!document.querySelector('.working-indicator')");
    await browser("wait", ".composer-actions [data-composer-action='send'].send-button");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector('.composer-actions [data-composer-action]');
        if (button !== window.primaryComposerAction || !button.disabled) throw new Error('Completion did not morph button back into disabled Send in place');
        const record = document.querySelector('.activity-details');
        if (record !== window.activityRecord || !record.querySelector('.activity-panel').inert || record.querySelector('.activity-summary').getAttribute('aria-expanded') !== 'false') throw new Error('Completion did not automatically collapse details');
        if (!record.textContent.includes('58') || record.querySelector('.stop-task')) throw new Error('Native completion not reflected');
        if (!(record.compareDocumentPosition(document.querySelector('article[data-role=assistant]')) & Node.DOCUMENT_POSITION_FOLLOWING)) throw new Error('Completion moved record below answer');
        return true;
    })()`
    );
    await browser("wait", "450");
    await browser("screenshot", join(output, "activity-completed.png"));
    await browser("click", ".activity-summary");
    await browser("wait", "--fn", "!document.querySelector('.activity-panel').inert");
    await browser("eval", "window.publishActivityPhase(3); true");
    await browser("wait", "--fn", "!document.querySelector('.activity-details')");
}
