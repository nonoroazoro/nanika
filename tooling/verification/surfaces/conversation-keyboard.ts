import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify composer keyboard admission without rerunning unrelated conversation gates.
 * @param browser Owned headless browser session
 */
export async function verifyConversationKeyboard(browser: BrowserCommand): Promise<void>
{
    for (const shortcut of ["Control+Enter", "Meta+Enter"])
    {
        await browser("eval", "location.search = '?surface=launcher&state=conversation'; true");
        await browser("wait", "input[aria-label='Search for apps and commands']");
        await browser("press", "Enter");
        await browser("wait", "[data-composer]");
        await browser("hover", ".conversation-status-bar [role=combobox]");
        await browser(
            "eval",
            "(async () => { await Promise.all(document.querySelector('.conversation-status-bar [role=combobox]').getAnimations().map(a => a.finished)); window.modelHoverColor = getComputedStyle(document.querySelector('.conversation-status-bar [role=combobox]')).backgroundColor; return true; })()"
        );
        await browser("mouse", "down");
        await browser(
            "eval",
            "(async () => { const trigger = document.querySelector('.conversation-status-bar [role=combobox]'); for (let i = 0; i < 20; i++) { await new Promise(requestAnimationFrame); if (getComputedStyle(trigger).backgroundColor !== window.modelHoverColor) throw new Error('Pressing the model menu flashes its background'); } return true; })()"
        );
        await browser("mouse", "up");
        await browser(
            "eval",
            "(async () => { const trigger = document.querySelector('.conversation-status-bar [role=combobox]'); for (let i = 0; i < 20; i++) { await new Promise(requestAnimationFrame); if (getComputedStyle(trigger).backgroundColor !== window.modelHoverColor) throw new Error('Opening the model menu flashes its background'); } return true; })()"
        );
        await browser("press", "Escape");
        await browser("eval", "document.querySelector('[data-composer]').focus(); true");
        await browser(
            "eval",
            "document.querySelector('[data-composer]').dispatchEvent(new KeyboardEvent('keydown', {key:'a',code:'KeyA',metaKey:true,bubbles:true,cancelable:true})); true"
        );
        await browser("press", "Backspace");
        await browser("type", "[data-composer]", "First line");
        await browser("eval", "window.keyboardBaseline = document.documentElement.dataset.viewEventCount; true");
        await browser("press", "End");
        await browser("press", shortcut);
        await browser(
            "eval",
            `(() => {
                const input = document.querySelector('[data-composer]');
                if (window.readComposerText() !== 'First line\\n') throw new Error('Modified Enter must insert a newline');
                if (document.documentElement.dataset.viewEventCount !== window.keyboardBaseline) throw new Error('Modified Enter submitted a message');
                for (const modifier of ['ctrlKey', 'metaKey', 'plain']) {
                    for (const guard of ['isComposing', 'repeat']) {
                        input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', [modifier]:true, [guard]:true, bubbles:true, cancelable:true}));
                    }
                }
                if (document.documentElement.dataset.viewEventCount !== window.keyboardBaseline) throw new Error('Composition or repeat submitted a message');
                if (document.querySelector('.send-button').getAttribute('aria-keyshortcuts') !== 'Enter') throw new Error('Send must advertise Enter');
                const bar = document.querySelector('.conversation .status-bar');
                if (bar) throw new Error('Conversation must not show the shortcut status bar');
                return true;
            })()`
        );
        await browser("eval", "document.querySelector('[data-composer]').focus(); true");
        await browser(
            "eval",
            "document.querySelector('[data-composer]').dispatchEvent(new KeyboardEvent('keydown', {key:'a',code:'KeyA',metaKey:true,bubbles:true,cancelable:true})); true"
        );
        await browser("press", "Backspace");
        await browser("type", "[data-composer]", "First line");
        await browser(
            "eval",
            "const input = document.querySelector('[data-composer]'); const node = input.querySelector('[data-lexical-text]')?.firstChild; if (!node) throw new Error('Missing editor text'); const range = document.createRange(); range.setStart(node, 0); range.setEnd(node, 5); const selection = window.getSelection(); selection.removeAllRanges(); selection.addRange(range); true"
        );
        await browser("press", shortcut);
        await browser(
            "eval",
            "if (window.readComposerText() !== '\\n line') throw new Error('Newline did not replace the selection: ' + JSON.stringify(window.readComposerText()) + document.querySelector('[data-composer]').innerHTML); true"
        );
        await browser(
            "eval",
            "document.querySelector('[data-composer]').dispatchEvent(new KeyboardEvent('keydown', {key:'z',code:'KeyZ',metaKey:true,bubbles:true,cancelable:true})); true"
        );
        await browser(
            "eval",
            "if (!document.querySelector('[data-composer]').textContent.startsWith('First line')) throw new Error('Newline replacement cannot be undone: ' + JSON.stringify(document.querySelector('[data-composer]').textContent)); true"
        );
        await browser("press", "Enter");
        await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === ''");
        await browser(
            "eval",
            "if (Number(document.documentElement.dataset.viewEventCount) !== Number(window.keyboardBaseline ?? 0) + 1) throw new Error('Enter must dispatch exactly once'); true"
        );
        for (const child of ["History", "Switch provider"])
        {
            await browser("find", "role", "button", "click", "--name", child, "--exact");
            await browser("wait", ".extension-view .status-bar");
            await browser(
                "eval",
                "if (document.querySelector('.conversation')) throw new Error('Child route did not open'); if (document.querySelector('.status-bar').getBoundingClientRect().bottom > innerHeight) throw new Error('Child status bar is clipped'); true"
            );
            await browser("press", "Escape");
            await browser("wait", ".conversation [data-composer]");
        }
    }
}
