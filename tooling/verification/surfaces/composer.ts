import { join } from "node:path";

import { verifyComposerMotion } from "./composer-motion.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercise the product composer through an isolated host file-picker boundary.
 * @param browser Owned headless Chromium session
 * @param output Evidence directory
 */
export async function verifyComposer(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer][contenteditable=true]");
    for (const theme of ["dark", "light"] as const)
    {
        await browser("set", "media", theme, "no-preference");
        await verifyComposerMotion(browser, theme);
    }
    await browser("screenshot", join(output, "composer-empty-light.png"));
    await browser(
        "eval",
        "window.composerInitialHeight = document.querySelector('.composer-row').getBoundingClientRect().height; true"
    );
    await browser("fill", "[data-composer]", Array.from({ length: 30 }, (_, index) => `Line ${index}`).join("\n"));
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[data-composer]').getBoundingClientRect().height > 300 && !document.querySelector('.composer-row').getAnimations().some(animation => animation.playState === 'running')"
    );
    await browser(
        "eval",
        `(() => {
        const height = document.querySelector('.composer-row').getBoundingClientRect().height;
        if (height > window.composerInitialHeight * 2.05 || height < window.composerInitialHeight * 1.8) throw new Error('Composer height cap is not approximately double: ' + height);
        const viewport = document.querySelector('.composer-scroll [data-scroll-area-viewport]');
        if (viewport.scrollHeight <= viewport.clientHeight) throw new Error('Long composer does not scroll');
        const edge = document.querySelector('.messages').getBoundingClientRect().right;
        const actions = document.querySelector('.conversation-actions').getBoundingClientRect();
        if (Math.abs(actions.right - edge) > 1) throw new Error('Header actions are not aligned with transcript');
        return true;
    })()`
    );

    await browser("fill", "[data-composer]", "Compare before and after");
    await browser("press", "End");
    for (let index = 0; index < 10; index++)
    {
        await browser("press", "ArrowLeft");
    }
    await browser("click", ".composer-attach");
    await browser("wait", ".composer-attachment");
    await browser(
        "eval",
        `(() => {
        const form = document.querySelector('.composer-row');
        const radius = parseFloat(getComputedStyle(form).borderBottomLeftRadius);
        const list = document.querySelector('.conversation-scroll').getBoundingClientRect();
        if (Math.abs(list.bottom - form.getBoundingClientRect().bottom + radius) > 1) throw new Error('Messages extend into rounded composer corners');
        if (!form.querySelector('.conversation-status-bar [role=combobox]')) throw new Error('Model is outside composer');
        if (!form.querySelector('.context-details-trigger')) throw new Error('Details is outside composer');
        if (form.querySelectorAll('.composer-attachment').length !== 2) throw new Error('Multiple files were not inserted');
        const input = form.querySelector('[data-composer]');
        if (!input.textContent.includes('Compare ')) throw new Error('Picker lost text');
        if (!input.contains(form.querySelector('.composer-attachment'))) throw new Error('Attachment is not inline');
        return true;
    })()`
    );
    await browser("type", "[data-composer]", " continued ");
    await browser(
        "eval",
        "if (!window.readComposerText().includes('Compare before') || !window.readComposerText().includes('continued') || !window.readComposerText().includes('and after')) throw new Error('Attachment insertion lost text or blocked typing: '+window.readComposerText()); true"
    );
    await browser(
        "eval",
        "const chip = document.querySelector('.composer-attachment'); if (chip.getBoundingClientRect().height > parseFloat(getComputedStyle(document.querySelector('[data-composer]')).lineHeight)) throw new Error('Attachment exceeds text line height'); true"
    );
    await browser("find", "first", ".composer-attachment button", "click");
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 1");
    // Dispatch within the document only, never an OS modifier chord.
    await browser(
        "eval",
        "document.querySelector('[data-composer]').dispatchEvent(new KeyboardEvent('keydown', {key:'z',code:'KeyZ',metaKey:true,bubbles:true,cancelable:true})); true"
    );
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 2");
    await browser(
        "eval",
        "document.querySelector('[data-composer]').dispatchEvent(new KeyboardEvent('keydown', {key:'z',code:'KeyZ',metaKey:true,shiftKey:true,bubbles:true,cancelable:true})); true"
    );
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 1");
    await browser(
        "eval",
        `(() => {
        const form = document.querySelector('.composer-row').getBoundingClientRect();
        window.dropComposerFiles(['/tmp/other.png'], form.left + 40, form.top + 20);
        return true;
    })()`
    );
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 2");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        for (const width of [960, 460])
        {
            await browser("set", "viewport", String(width), "720");
            await browser(
                "eval",
                `(() => {
                const form = document.querySelector('.composer-row').getBoundingClientRect();
                const send = document.querySelector('.send-button').getBoundingClientRect();
                const attach = document.querySelector('.composer-attach').getBoundingClientRect();
                if (form.right > innerWidth || form.left < 0 || send.right > form.right || send.bottom > form.bottom || attach.right > send.left) throw new Error('Composer controls overflow or are misordered');
                if (document.documentElement.scrollWidth > innerWidth) throw new Error('Horizontal overflow');
                return true;
            })()`
            );
            await browser("screenshot", join(output, `composer-${theme}-${width}.png`));
        }
    }
    await browser("click", ".send-button");
    await browser("wait", "--fn", "window.lastComposerSubmission?.parts.filter(p => p.kind === 'file').length === 2");
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 0");
    await browser("fill", "[data-composer]", "/ren");
    await browser("wait", ".command-completions");
    await browser("press", "Tab");
    await browser(
        "eval",
        "if (document.querySelector('[data-composer]').textContent !== '/rename ') throw new Error('Completion failed'); true"
    );
    await browser("fill", "[data-composer]", "Original draft");
    await browser("eval", "window.deferComposerPicker(); true");
    await browser("click", ".composer-attach");
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", ".extension-view .status-bar");
    await browser("eval", "window.finishComposerPicker(); true");
    await browser("press", "Escape");
    await browser("wait", "[data-composer]");
    await browser("wait", ".composer-attachment");
    await browser(
        "eval",
        "if (!document.querySelector('[data-composer]').textContent.includes('Original draft') || !document.querySelector('[data-composer]').textContent.includes('late.png')) throw new Error('Late files lost origin draft'); true"
    );
    // Return before the old editor's asynchronous picker resolves.
    await browser("eval", "window.deferComposerPicker(); true");
    await browser("click", ".composer-attach");
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", ".extension-view .status-bar");
    await browser("press", "Escape");
    await browser("wait", "[data-composer]");
    await browser("eval", "window.finishComposerPicker(); true");
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 2");
    // A removed editing surface must release IME ownership even without compositionend.
    await browser(
        "eval",
        "document.querySelector('[data-composer]').dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true,data:'中'})); true"
    );
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", ".extension-view .status-bar");
    await browser("press", "Escape");
    await browser("wait", "[data-composer]");
    await browser("focus", "[data-composer]");
    await browser("press", "Enter");
    await browser("wait", "--fn", "document.querySelectorAll('.composer-attachment').length === 0");
    await browser("eval", "window.deferComposerPicker(); true");
    await browser("click", ".composer-attach");
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", ".extension-view .status-bar");
    await browser("eval", "window.failComposerPicker(); true");
    await browser("press", "Escape");
    await browser("wait", ".composer-error");
    await browser(
        "eval",
        "if (!document.querySelector('.composer-error').textContent.includes('File no longer exists')) throw new Error('Detached attachment failure was lost'); true"
    );
    await browser("fill", "[data-composer]", "x".repeat(32769));
    await browser("wait", "--fn", "document.querySelector('[data-composer]').getAttribute('aria-invalid') === 'true'");
    await browser(
        "eval",
        "if (!document.querySelector('.send-button').disabled || window.readComposerText().length !== 32769 || !document.querySelector('.composer-row').textContent.includes('32769 / 32768')) throw new Error('Oversized draft was lost or silently accepted'); true"
    );
    await browser("press", "Backspace");
    await browser("wait", "--fn", "!document.querySelector('.send-button').disabled");
    await browser(
        "eval",
        "if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n')); true"
    );
    await browser("find", "role", "button", "click", "--name", "New conversation", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.activeElement === document.querySelector('[data-composer]') && window.readComposerText() === ''"
    );
    await browser("type", "[data-composer]", "Immediately ready");
    await browser(
        "eval",
        "if (window.readComposerText() !== 'Immediately ready') throw new Error('New conversation cannot accept typing'); true"
    );
}
