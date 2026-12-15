import { join } from "node:path";

import { verifyConversationActivity } from "./conversation-activity.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercise the shared rich-message renderer without a provider-specific GUI.
 * @param browser Owned Chromium session
 * @param output Screenshot directory
 */
export async function verifyConversationRich(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-rich'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", ".markdown-body strong");
    await browser("wait", "--fn", "document.querySelector('.attachment img')?.naturalWidth > 0");
    await browser("wait", "--text", "Image unavailable");
    await browser(
        "eval",
        `(() => {
        if (document.querySelectorAll('time').length !== 2) throw new Error('Native timestamps lost');
        document.querySelector('[data-composer]').focus();
        const walker = document.createTreeWalker(document.querySelector('.markdown-body p'), NodeFilter.SHOW_TEXT);
        let node = walker.nextNode(); while (node && node.textContent.length < 5) node = walker.nextNode();
        if (!node) throw new Error('Missing selectable text');
        const range = document.createRange(); range.setStart(node, 1); range.setEnd(node, 5);
        const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
        return true;
    })()`
    );
    await browser(
        "eval",
        "window.dispatchEvent(new KeyboardEvent('keydown', {key:'a',code:'KeyA',metaKey:true,bubbles:true,cancelable:true})); true"
    );
    await browser(
        "eval",
        `(() => {
        const selection = getSelection(); const body = document.querySelector('article[data-role=assistant] .message-body');
        if (!selection.toString().includes('Second paragraph remains selectable.') || !body.contains(selection.anchorNode) || !body.contains(selection.focusNode)) throw new Error('Select All escaped or cleared the message');
        selection.removeAllRanges();
        Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { write: async items => { window.copiedMessage = await (await items[0].getType('text/plain')).text(); } } });
        window.bodyBox = JSON.stringify(body.getBoundingClientRect().toJSON());
        return true;
    })()`
    );
    await browser("hover", "article[data-role=assistant]");
    await browser("hover", "article[data-role=assistant] .message-actions button");
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('article[data-role=assistant] .message-actions button');
        await Promise.all(button.getAnimations().map(a => a.finished));
        if (getComputedStyle(button).backgroundColor !== 'rgba(0, 0, 0, 0)') throw new Error('Copy hover has a filled background');
        if (!new DOMMatrix(getComputedStyle(button).transform).isIdentity) throw new Error('Copy hover moves its glyph');
        return true;
    })()`
    );
    await browser("click", "article[data-role=assistant] .message-actions button");
    await browser("wait", "--fn", "window.copiedMessage?.includes('**strong text**')");
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('article[data-role=assistant] .message-actions button');
        await Promise.all(button.getAnimations().map(a => a.finished));
        const probe = document.createElement('span'); probe.style.color = 'var(--text-success)'; button.append(probe);
        const expected = getComputedStyle(probe).color; probe.remove();
        if (getComputedStyle(button).color !== expected) throw new Error('Copy success is not green');
        return true;
    })()`
    );
    await browser(
        "eval",
        "if (JSON.stringify(document.querySelector('article[data-role=assistant] .message-body').getBoundingClientRect().toJSON()) !== window.bodyBox) throw new Error('Hover/copy shifted message layout: '+JSON.stringify({before:JSON.parse(window.bodyBox),after:document.querySelector('article[data-role=assistant] .message-body').getBoundingClientRect().toJSON()})); true"
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-role=assistant] .message-actions button')?.getAttribute('aria-label') === 'Copy'"
    );
    await browser("click", "article[data-role=assistant] .message-actions button");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-role=assistant] .message-actions button')?.getAttribute('aria-label') === 'Copied'"
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-role=assistant] .message-actions button')?.getAttribute('aria-label') === 'Copy'"
    );
    await browser("click", "article[data-role=user] .message-actions button");
    await browser("hover", ".conversation h1");
    await browser(
        "wait",
        "--fn",
        "[...document.querySelectorAll('.message-actions')].every(actions => getComputedStyle(actions).opacity === '1')"
    );
    await browser("press", "Tab");
    await browser("press", "Tab");
    await browser(
        "wait",
        "--fn",
        "document.activeElement.closest('.message-actions') && document.activeElement.matches(':focus-visible') && getComputedStyle(document.activeElement.closest('.message-actions')).opacity === '1'"
    );
    await browser(
        "eval",
        `(() => {
        for (const role of ['user', 'assistant']) {
            const article = document.querySelector('article[data-role=' + role + ']');
            const body = article.querySelector('.message-body');
            const icon = article.querySelector('.message-actions svg').getBoundingClientRect();
            const edge = role === 'user' ? body.getBoundingClientRect().right : body.getBoundingClientRect().left;
            const timestamp = article.querySelector('.message-actions time').getBoundingClientRect();
            if (timestamp.right > icon.left) throw new Error('Timestamp must precede copy for ' + role);
            const button = article.querySelector('.message-actions button').getBoundingClientRect();
            const glyphEdge = role === 'user' ? button.right : timestamp.left;
            if (button.right > body.getBoundingClientRect().right + 1) throw new Error('Copy hit area overflows message edge');
            if (Math.abs(edge - glyphEdge) > 1) throw new Error(role + ' metadata is not aligned with its message edge: ' + [edge, glyphEdge]);
        }
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('article[data-role=assistant] .message-actions button').getAttribute('aria-label') === 'Copy'"
    );
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('article[data-role=assistant] .message-actions button');
        const frames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const reset = new Promise(resolve => {
            const observer = new MutationObserver(() => {
                if (button.getAttribute('aria-label') === 'Copy') { observer.disconnect(); resolve(); }
            });
            observer.observe(button, { attributes: true, attributeFilter: ['aria-label'] });
        });
        button.click();
        await frames();
        const glyph = button.querySelector('svg path');
        const first = glyph.getAttribute('d');
        await frames();
        if (glyph.getAttribute('d') === first) throw new Error('Copy success appeared without morphing');
        await reset;
        await frames();
        const returning = glyph.getAttribute('d');
        await frames();
        if (glyph.getAttribute('d') === returning) throw new Error('Copy reset appeared without morphing');
        return true;
    })()`
    );
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('article[data-role=assistant] .message-actions button');
        button.click();
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
        document.dispatchEvent(new Event('visibilitychange'));
        try {
            await Promise.resolve();
            const glyph = button.querySelector('svg path');
            const settled = glyph.getAttribute('d');
            for (let frame = 0; frame < 8; frame++) await new Promise(requestAnimationFrame);
            if (glyph.getAttribute('d') !== settled) throw new Error('Hidden icon kept morphing');
        } finally {
            delete document.visibilityState;
            document.dispatchEvent(new Event('visibilitychange'));
        }
        return true;
    })()`
    );
    await browser("set", "media", "light", "reduced-motion");
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('article[data-role=assistant] .message-actions button');
        button.click();
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const glyph = button.querySelector('svg path');
        const settled = glyph.getAttribute('d');
        for (let frame = 0; frame < 8; frame++) await new Promise(requestAnimationFrame);
        if (glyph.getAttribute('d') !== settled) throw new Error('Reduced motion kept icon morphing');
        return true;
    })()`
    );
    await browser("set", "media", "light", "no-preference");
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('.activity-summary');
        const panel = document.querySelector('.activity-panel');
        if (document.querySelectorAll('.activity-summary').length !== 1) throw new Error('One native turn split into multiple groups');
        if (!panel.inert || panel.getBoundingClientRect().height > 1) throw new Error('Activity initially expanded');
        const glyph = button.querySelector('svg path');
        const initial = glyph.getAttribute('d');
        button.click();
        await new Promise(resolve => setTimeout(resolve, 60));
        const partial = panel.getBoundingClientRect().height;
        if (partial <= 0 || glyph.getAttribute('d') === initial) throw new Error('Missing disclosure motion');
        button.click();
        await new Promise(resolve => setTimeout(resolve, 320));
        if (!panel.inert || panel.getBoundingClientRect().height > 1) throw new Error('Interrupted disclosure failed to close');
        button.click();
        await new Promise(resolve => setTimeout(resolve, 500));
        if (panel.getBoundingClientRect().height <= partial) throw new Error('Disclosure height did not animate');
        if (panel.innerText.includes('arguments') || panel.innerText.includes('Completed')) throw new Error('Raw payload or generic status leaked');
        if (!panel.querySelector('.activity-step.failed')) throw new Error('Native failure lost');
        button.click();
        await new Promise(resolve => setTimeout(resolve, 300));
        return true;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        const text = document.querySelector('.activity-summary').textContent.replace(/[\u2066-\u2069]/g, '').trim();
        if (text !== 'Worked for 58s') throw new Error('Native turn timing missing: ' + text);
        return true;
    })()`
    );
    await browser("click", ".activity-summary");
    await browser("wait", "--text", "Ran rg needle");
    await browser("fill", "[data-composer]", "Composer selection stays native");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('[data-composer]');
        const event = new KeyboardEvent('keydown', { key: 'a', metaKey: true, bubbles: true, cancelable: true });
        input.dispatchEvent(event);
        if (document.activeElement !== input) throw new Error('Message shortcut hijacked composer focus');
        return true;
    })()`
    );
    await browser("wait", "500");
    await browser("screenshot", join(output, "rich-light.png"));
    await browser("set", "viewport", "460", "720");
    await browser("set", "media", "dark", "no-preference");
    await browser("wait", "500");
    await browser("screenshot", join(output, "rich-narrow.png"));
    await verifyConversationActivity(browser, output);
}
