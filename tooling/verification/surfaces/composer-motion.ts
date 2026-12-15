import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify visible intermediate states, interruption and toolbar geometry on the product composer.
 * @param browser Owned headless browser session
 */
export async function verifyComposerMotion(
    browser: BrowserCommand,
    theme: "dark" | "light" = "light"
): Promise<void>
{
    await browser(
        "eval",
        `(async () => {
        const input = document.querySelector('[data-composer]');
        const form = input.closest('form');
        const send = form.querySelector('.send-button');
        const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
        const settle = async element => Promise.allSettled(element.getAnimations({ subtree: true }).map(animation => animation.finished));
        input.blur();
        await settle(form);
        const unfocused = Number.parseFloat(getComputedStyle(form, '::after').opacity);
        input.focus();
        await frame();
        await frame();
        const focus = form.getAnimations({ subtree: true }).find(animation => animation.effect?.pseudoElement === '::after' && animation.transitionProperty === 'opacity');
        if (!focus) throw new Error('Focus elevation jumps without an opacity transition');
        focus.pause();
        focus.currentTime = 140;
        const middle = Number.parseFloat(getComputedStyle(form, '::after').opacity);
        focus.finish();
        const focused = Number.parseFloat(getComputedStyle(form, '::after').opacity);
        if (!(middle > unfocused && middle < focused)) throw new Error('Focus elevation has no intermediate opacity: ' + JSON.stringify({ unfocused, middle, focused }));
        if (getComputedStyle(form, '::after').boxShadow === 'none') throw new Error('Focused composer elevation lacks diffuse shadow');
        const disabled = getComputedStyle(send).backgroundColor;
        document.execCommand('insertText', false, 'x');
        await frame();
        await frame();
        const enable = send.getAnimations().find(animation => animation.transitionProperty === 'background-color');
        if (!enable) throw new Error('Send enable jumps without a color transition');
        enable.pause();
        enable.currentTime = 100;
        const partial = getComputedStyle(send).backgroundColor;
        if (partial === disabled) throw new Error('Send color does not interpolate');
        input.dispatchEvent(new KeyboardEvent('keydown', {key:'a', code:'KeyA', metaKey:true, bubbles:true, cancelable:true}));
        input.dispatchEvent(new KeyboardEvent('keydown', {key:'Backspace', code:'Backspace', bubbles:true, cancelable:true}));
        await frame();
        await frame();
        if (!send.disabled) throw new Error('Empty composer remains sendable');
        if (!send.getAnimations().some(animation => animation.transitionProperty === 'background-color')) throw new Error('Interrupted send transition does not reverse');
        await settle(send);
        if (getComputedStyle(send).backgroundColor !== disabled) throw new Error('Send did not return to disabled color');
        for (const selector of ['.context-details-trigger', '.composer-attach', '.send-button']) {
            const button = form.querySelector(selector);
            if (getComputedStyle(button).borderRadius !== '50%') throw new Error('Toolbar button is not circular: ' + selector);
        }
        const buttons = ['.context-details-trigger', '.composer-attach', '.send-button'].map(selector => form.querySelector(selector).getBoundingClientRect());
        const gaps = [buttons[1].left - buttons[0].right, buttons[2].left - buttons[1].right];
        if (Math.abs(gaps[0] - gaps[1]) > .5) throw new Error('Toolbar gaps differ: '+gaps);
        const label = form.querySelector('.selected-label').getBoundingClientRect();
        if (Math.abs(label.left - input.getBoundingClientRect().left) > 1) throw new Error('Model label is not aligned with input');
        return { gaps, disabled, partial };
    })()`
    );
    await browser("set", "media", theme, "reduced-motion");
    await browser(
        "eval",
        `(async () => {
        const input = document.querySelector('[data-composer]');
        input.blur(); input.focus();
        await new Promise(resolve => requestAnimationFrame(resolve));
        if (input.closest('form').getAnimations({ subtree: true }).some(animation => animation.playState === 'running')) throw new Error('Focus motion ignores reduced motion');
        return true;
    })()`
    );
    await browser("set", "media", theme, "no-preference");
}
