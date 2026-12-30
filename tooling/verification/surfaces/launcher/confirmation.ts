import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verify confirmation exit animation isolation, reduced-motion handling, and search restoration.
 * @param browser Headless browser command runner
 * @param confirmed Whether the exit settles an acceptance (`Enter`) or cancellation (`Escape`)
 * @param reduced Whether `prefers-reduced-motion: reduce` is enabled
 */
export async function verifyConfirmationExit(
    browser: BrowserCommand,
    confirmed: boolean,
    reduced: boolean
): Promise<void>
{
    const search = "input[aria-label='Search for apps and commands']";
    await browser("fill", search, "Empty");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "[role=alertdialog]");
    await browser(
        "wait",
        "--fn",
        "Number(getComputedStyle(document.querySelector('[role=alertdialog]')).opacity) === 1"
    );
    await browser(
        "eval",
        `(() => {
        const root = document.documentElement;
        const search = document.querySelector("input[aria-label='Search for apps and commands']");
        const initialCount = Number(root.dataset.invocationCount ?? 0);
        delete root.dataset.dismissed;
        delete root.dataset.confirmationAtInvoke;
        window.confirmationExit = new Promise((resolve, reject) => {
            const frames = [];
            let exercised = false;
            const deadline = performance.now() + 3000;
            const sample = () => {
                try {
                    const dialog = document.querySelector('[role=alertdialog]');
                    const opacity = dialog ? Number(getComputedStyle(dialog).opacity) : 0;
                    frames.push(opacity);
                    if (dialog?.hasAttribute('data-ending-style')) {
                        if (!document.body.inert || document.activeElement === search) {
                            throw new Error('Confirmation released input before its exit completed');
                        }
                        if (${reduced} && getComputedStyle(dialog).transform !== 'none') {
                            throw new Error('Reduced motion retained the dialog scale');
                        }
                        if (!exercised && opacity > 0 && opacity < 1) {
                            exercised = true;
                            search.focus();
                            if (document.activeElement === search) throw new Error('Closing modal allowed search focus');
                            for (const key of ['x', 'Escape', 'Tab', 'Enter']) {
                                const event = new KeyboardEvent('keydown', { key, repeat: true, bubbles: true, cancelable: true });
                                if (document.activeElement.dispatchEvent(event)) throw new Error('Closing modal leaked ' + key);
                            }
                            // Synthetic clicks bypass inert; the recorded choice must still be immutable.
                            for (const button of dialog.querySelectorAll('button')) button.click();
                        }
                    }
                    if (opacity > 0 && (root.dataset.dismissed || root.dataset.confirmationAtInvoke)) {
                        throw new Error('Confirmation exit was cut short');
                    }
                    if (!dialog) {
                        const count = Number(root.dataset.invocationCount ?? 0) - initialCount;
                        const receipt = root.dataset.confirmationAtInvoke ? JSON.parse(root.dataset.confirmationAtInvoke) : null;
                        if (!exercised || document.body.inert || document.activeElement !== search || search.value !== 'Empty') {
                            throw new Error('Confirmation did not restore unchanged search after the complete exit');
                        }
                        if (count !== ${confirmed ? 1 : 0} || Boolean(root.dataset.dismissed) !== ${confirmed}
                            || (${confirmed} && (!receipt?.confirmed || receipt.opacity !== 0))) {
                            throw new Error('Confirmation lost or changed its recorded decision');
                        }
                        resolve({ confirmed: ${confirmed}, reduced: ${reduced}, frames, receipt, count });
                    } else if (performance.now() > deadline) throw new Error('Confirmation did not finish');
                    else requestAnimationFrame(sample);
                } catch (error) { reject(error); }
            };
            requestAnimationFrame(sample);
        });
        return true;
    })()`
    );
    await browser("press", confirmed ? "Enter" : "Escape");
    await browser("eval", "window.confirmationExit");
}

/**
 * Verify confirmation blur interruption releases inert isolation without losing an accepted invocation.
 * @param browser Headless browser command runner
 */
export async function verifyConfirmationInterruption(browser: BrowserCommand): Promise<void>
{
    await browser("fill", "input[aria-label='Search for apps and commands']", "Empty");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "[role=alertdialog]");
    await browser(
        "wait",
        "--fn",
        "Number(getComputedStyle(document.querySelector('[role=alertdialog]')).opacity) === 1"
    );
    await browser(
        "eval",
        `(async () => {
        const root = document.documentElement;
        const initialCount = Number(root.dataset.invocationCount ?? 0);
        const dialog = document.querySelector('[role=alertdialog]');
        [...dialog.querySelectorAll('button')].find(button => button.textContent.trim() === 'Empty Trash').click();
        if (!document.body.inert) throw new Error('Confirmation did not acquire input isolation');
        await new Promise(requestAnimationFrame);
        window.dispatchEvent(new Event('blur'));
        if (document.body.inert) throw new Error('Interrupted confirmation retained input isolation');
        if (document.activeElement.matches('input')) throw new Error('Interrupted confirmation restored focus');
        await new Promise(requestAnimationFrame);
        if (Number(root.dataset.invocationCount) !== initialCount + 1) {
            throw new Error('Interrupted confirmation lost its accepted invocation');
        }
        return true;
    })()`
    );
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser(
        "eval",
        "(() => { if (document.body.inert || document.activeElement.matches('input')) throw new Error('Stale exit restored focus after interruption'); return true; })()"
    );
}

/**
 * Verify the skippable confirmation checkbox ignores Escape and forwards opt-out only when confirmed.
 * @param browser Headless browser command runner
 */
export async function verifyConfirmationSkipOption(browser: BrowserCommand): Promise<void>
{
    const search = "input[aria-label='Search for apps and commands']";
    await browser("fill", search, "Empty");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "[role=alertdialog] [role=checkbox]");
    await browser(
        "eval",
        `(async () => {
        const root = document.documentElement;
        delete root.dataset.confirmationAtInvoke;
        const checkbox = document.querySelector('[role=alertdialog] [role=checkbox]');
        if (!checkbox || checkbox.getAttribute('aria-checked') !== 'false') {
            throw new Error('Expected unchecked skip-confirmation checkbox');
        }
        const initialCount = Number(root.dataset.invocationCount ?? 0);
        window.skipEscapeInitialCount = initialCount;
        checkbox.click();
        await new Promise(requestAnimationFrame);
        if (checkbox.getAttribute('aria-checked') !== 'true') {
            throw new Error('Skip-confirmation checkbox did not toggle on');
        }
        return true;
    })()`
    );
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser(
        "eval",
        `(() => {
        const root = document.documentElement;
        if (Number(root.dataset.invocationCount ?? 0) !== window.skipEscapeInitialCount) {
            throw new Error('Escape after checking skip option must not invoke');
        }
        if (root.dataset.confirmationAtInvoke) {
            throw new Error('Escape after checking skip option must not record confirmation');
        }
        return true;
    })()`
    );

    await browser("press", "Enter");
    await browser("wait", "[role=alertdialog] [role=checkbox]");
    await browser(
        "eval",
        `(async () => {
        const checkbox = document.querySelector('[role=alertdialog] [role=checkbox]');
        if (checkbox.getAttribute('aria-checked') !== 'false') {
            throw new Error('Reopening confirmation must reset skip checkbox');
        }
        checkbox.click();
        await new Promise(requestAnimationFrame);
        if (checkbox.getAttribute('aria-checked') !== 'true') {
            throw new Error('Skip-confirmation checkbox did not toggle on before confirm');
        }
        const confirm = [...document.querySelectorAll('[role=alertdialog] button')]
            .find(button => button.textContent?.trim() === 'Empty Trash');
        if (!confirm) throw new Error('Missing Empty Trash confirm button');
        confirm.click();
        return true;
    })()`
    );
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser(
        "eval",
        `(() => {
        const raw = document.documentElement.dataset.confirmationAtInvoke;
        const receipt = raw ? JSON.parse(raw) : null;
        if (!receipt?.confirmed || !receipt?.disableConfirmation) {
            throw new Error('Confirming with skip checked must pass disableConfirmation: true, got ' + raw);
        }
        return true;
    })()`
    );
}
