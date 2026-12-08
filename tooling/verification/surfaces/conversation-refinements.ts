import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify in-place title editing and appendable lists using the product components.
 * @param browser Owned headless browser session
 * @param output Artifact directory
 */
export async function verifyConversationRefinements(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-refinements'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('[data-composer]');
        input.blur();
        return true;
    })()`
    );
    for (const width of [912, 1280, 460])
    {
        await browser("set", "viewport", String(width), "720");
        await browser(
            "eval",
            `(() => {
            const viewport = document.querySelector('.conversation-scroll [data-scroll-area-viewport]');
            const footer = document.querySelector('.conversation footer').getBoundingClientRect();
            if (viewport.getBoundingClientRect().bottom <= footer.top)
                throw new Error('Transcript does not extend behind the composer');
            const clearance = parseFloat(getComputedStyle(document.querySelector('.messages')).paddingBottom);
            const composer = document.querySelector('.composer-row').getBoundingClientRect();
            const radius = parseFloat(getComputedStyle(document.querySelector('.conversation')).getPropertyValue('--composer-radius'));
            if (Math.abs(viewport.getBoundingClientRect().bottom - (composer.bottom - radius)) > 1)
                throw new Error('Transcript must end above the composer bottom corners');
            if (clearance + radius < footer.height)
                throw new Error('Last message has insufficient composer clearance');
            const messages = document.querySelector('.messages').getBoundingClientRect();
            const composerBox = document.querySelector('.composer-row').getBoundingClientRect();
            if (
                Math.abs((messages.left - composerBox.left) - 6) > 1
                || Math.abs((composerBox.right - messages.right) - 6) > 1
            )
                throw new Error('Conversation outer edges are misaligned: ' + JSON.stringify([messages, composerBox]));
            const message = document.querySelector('article[data-role="assistant"]');
            if (message && Math.abs(message.getBoundingClientRect().left - messages.left) > 1)
                throw new Error('Assistant text is inset from the shared edge');
            const input = document.querySelector('[data-composer]').getBoundingClientRect();
            if (input.left <= composerBox.left || input.right >= composerBox.right)
                throw new Error('Composer lost its inner padding');
            return true;
        })()`
        );
        await browser("screenshot", join(output, `conversation-alignment-${width}.png`));
    }
    await browser("set", "viewport", "912", "720");
    await browser("click", ".composer-toolbar");
    await browser(
        "eval",
        "if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Empty composer toolbar does not focus input'); true"
    );

    await browser(
        "eval",
        "document.documentElement.dataset.headerHeight = String(document.querySelector('.conversation > header').getBoundingClientRect().height); true"
    );
    await browser("hover", ".conversation h1");
    await browser(
        "eval",
        "document.documentElement.dataset.modelIdleColor = getComputedStyle(document.querySelector('.conversation-summary .select-trigger')).backgroundColor; true"
    );
    await browser("hover", ".conversation-summary .select-trigger");
    await browser(
        "wait",
        "--fn",
        "getComputedStyle(document.querySelector('.conversation-summary .select-trigger')).backgroundColor !== document.documentElement.dataset.modelIdleColor"
    );
    await browser("hover", ".conversation h1");
    await browser(
        "wait",
        "--fn",
        "getComputedStyle(document.querySelector('.conversation-summary .select-trigger')).backgroundColor === document.documentElement.dataset.modelIdleColor"
    );
    await browser("set", "viewport", "460", "520");
    await browser(
        "eval",
        `(() => {
        const bar = document.querySelector('.conversation-status-bar');
        const composer = document.querySelector('.composer-row');
        if (!bar || !composer || !composer.contains(bar)) throw new Error('Status bar is not inside the composer');
        if (!bar.querySelector('.select-trigger')) throw new Error('Model picker is missing from the status bar');
        if (!bar.querySelector('.context-details-trigger')) throw new Error('Context details trigger is missing from the status bar');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Status bar overflows');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "compact-status-bar.png"));
    await browser("find", "role", "combobox", "click", "--name", "Model", "--exact");
    await browser("wait", ".select-group-heading");
    await browser(
        "eval",
        `(() => {
        const trigger = document.querySelector('.select-trigger');
        const triggerStyle = getComputedStyle(trigger);
        const paddingLeft = Number.parseFloat(triggerStyle.paddingLeft);
        const paddingRight = Number.parseFloat(triggerStyle.paddingRight);
        if (Math.abs(paddingLeft - paddingRight) > 0.5 || paddingLeft < 6) {
            throw new Error('Model selector trigger padding is asymmetric: ' + paddingLeft + ' / ' + paddingRight);
        }
        const triggerLabel = trigger.querySelector('.selected-label').getBoundingClientRect();
        const optionLabel = document.querySelector('.select-options .popup-item > span').getBoundingClientRect();
        if (Math.abs(triggerLabel.left - optionLabel.left) > 1) throw new Error('Model menu text does not align with the selected model');
        const heading = document.querySelector('.select-group-heading');
        const headingStyle = getComputedStyle(heading);
        const headingStart = heading.getBoundingClientRect().left + Number.parseFloat(headingStyle.paddingLeft);
        if (Math.abs(headingStart - optionLabel.left) > 1) {
            throw new Error('Model group heading does not align with option labels');
        }
        const groups = [...document.querySelectorAll('.select-group')];
        const labels = groups.map(group => group.querySelector('.select-group-heading')?.textContent.trim());
        if (JSON.stringify(labels) !== JSON.stringify(['GPT-6', 'GPT-5'])) throw new Error('Model version groups are incorrect');
        const names = groups.map(group => [...group.querySelectorAll('[role=option]')].map(item => item.textContent.trim()));
        if (JSON.stringify(names) !== JSON.stringify([['GPT-6.1-Sol', 'GPT-6-Astra'], ['GPT-5.4', 'GPT-5.3']])) throw new Error('Model groups changed native option order');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "grouped-models.png"));
    await browser("press", "Escape");
    await browser(
        "eval",
        "window.detailsLeft=document.querySelector('.conversation-status-bar .context-details-trigger').getBoundingClientRect().left; true"
    );
    for (const model of ["GPT-6.1-Sol", "GPT-5.4", "GPT-6-Astra"])
    {
        await browser("find", "role", "combobox", "click", "--name", "Model", "--exact");
        await browser("find", "role", "option", "click", "--name", model, "--exact");
        await browser(
            "eval",
            `(async () => {
            for(let frame=0;frame<20;frame++) {
                await new Promise(requestAnimationFrame);
                if(Math.abs(document.querySelector('.conversation-status-bar .context-details-trigger').getBoundingClientRect().left-window.detailsLeft)>.5)throw Error('Switching model moved the context trigger');
            }
            return true;
        })()`
        );
    }

    await browser("set", "viewport", "960", "720");
    await browser(
        "eval",
        `(() => {
        const rect = document.querySelector('.rename-toggle').getBoundingClientRect();
        document.documentElement.dataset.renameLeft = String(rect.left);
        document.documentElement.dataset.renameCenter = String(rect.top + rect.height / 2);
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "Rename conversation", "--exact");
    await browser(
        "eval",
        "if (document.querySelector('.conversation > header').getBoundingClientRect().height !== Number(document.documentElement.dataset.headerHeight)) throw new Error('Rename changed header height'); true"
    );
    await browser("wait", ".conversation > header .title-editor input");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector('.rename-toggle').getBoundingClientRect();
        const input = document.querySelector('.title-editor input').getBoundingClientRect();
        const mark = document.querySelector('.conversation-mark').getBoundingClientRect();
        if (Math.abs(button.left - Number(document.documentElement.dataset.renameLeft)) > 1) throw new Error('Rename icon jumped horizontally');
        const center = button.top + button.height / 2;
        if (Math.abs(center - Number(document.documentElement.dataset.renameCenter)) > 1 || Math.abs(center - input.top - input.height / 2) > 1 || Math.abs(center - mark.top - mark.height / 2) > 1) throw new Error('Header controls are not vertically centered');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "inline-title-editing.png"));

    await browser(
        "eval",
        "if (document.querySelector('footer .rename-row')) throw new Error('Rename occupies the message composer'); if (document.activeElement !== document.querySelector('.title-editor input')) throw new Error('Rename is not focused'); true"
    );
    await browser("fill", "input[aria-label='Conversation title']", "Short");
    await browser(
        "eval",
        "document.documentElement.dataset.shortTitleWidth = String(document.querySelector('.title-editor').getBoundingClientRect().width); true"
    );
    await browser("fill", "input[aria-label='Conversation title']", "Longer conversation title");
    await browser(
        "eval",
        `(() => {
        const editor = document.querySelector('.title-editor').getBoundingClientRect();
        const icon = document.querySelector('.rename-toggle').getBoundingClientRect();
        if (editor.width <= Number(document.documentElement.dataset.shortTitleWidth) + 40) throw new Error('Title editor does not grow with text');
        if (icon.left - editor.right > 12) throw new Error('Rename icon does not follow title');
        return true;
    })()`
    );
    await browser("fill", "input[aria-label='Conversation title']", "A very long conversation title ".repeat(7));
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('.title-editor input');
        const width = input.getBoundingClientRect().width;
        if (width > Math.min(448, innerWidth * .4) + 1 || input.scrollWidth <= input.clientWidth) throw new Error('Long title must be bounded and scroll internally');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "inline-title-long.png"));
    await browser("fill", "input[aria-label='Conversation title']", "Short");
    await browser(
        "eval",
        "if (Math.abs(document.querySelector('.title-editor').getBoundingClientRect().width - Number(document.documentElement.dataset.shortTitleWidth)) > 1) throw new Error('Title editor did not shrink after deletion'); true"
    );
    await browser("fill", "input[aria-label='Conversation title']", "Renamed in place");
    await browser("press", "Enter");
    await browser("wait", "--fn", "document.querySelector('.conversation h1')?.textContent === 'Renamed in place'");
    await browser("screenshot", join(output, "inline-title.png"));
    await browser("fill", "[data-composer]", "Repeated explicit input");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector('.send-button');
        const count = Number(document.documentElement.dataset.viewEventCount ?? 0);
        document.documentElement.dataset.beforeRepeatedSend = String(count);
        button.click();
        button.click();
        if (button.disabled) throw new Error('Pending submission disabled Send');
        if (document.querySelector('.select-trigger').disabled) throw new Error('Pending submission disabled model choice');
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "Number(document.documentElement.dataset.viewEventCount) >= Number(document.documentElement.dataset.beforeRepeatedSend) + 2"
    );
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === ''");
    await browser("fill", "[data-composer]", "/ren");
    await browser("wait", ".command-completions");
    await browser("press", "Tab");
    await browser(
        "eval",
        "if (document.querySelector('[data-composer]').textContent !== '/rename ') throw new Error('Command completion failed'); true"
    );
    await browser("fill", "[data-composer]", "");
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", "--fn", "document.documentElement.dataset.historyTotal === '50'");
    await browser(
        "eval",
        "const pane = document.querySelector('.list-pane .extension-viewport'); if (!pane) throw new Error('Shared list viewport missing'); pane.scrollTop = pane.scrollHeight; true"
    );
    await browser("wait", "--fn", "Number(getComputedStyle(document.querySelector('.scan-progress')).opacity) > 0");
    await browser(
        "eval",
        "if(!document.querySelector('.collection-row')) throw Error('Pagination removed existing rows'); true"
    );
    await browser("wait", "--fn", "document.documentElement.dataset.historyTotal === '100'");
    await browser(
        "eval",
        "if (document.body.textContent.includes('Next page')) throw new Error('Manual pagination is visible'); true"
    );
    await browser("screenshot", join(output, "lazy-history.png"));
    await browser("fill", "input[placeholder='Search history']", "slow");
    await browser("wait", ".scan-progress");
    await browser(
        "eval",
        "if(getComputedStyle(document.querySelector('.scan-progress')).animationDelay !== '0.2s') throw Error('History scan delay is not 200ms'); true"
    );
    await browser("wait", "--fn", "Number(getComputedStyle(document.querySelector('.scan-progress')).opacity) > 0");
    await browser("fill", "input[placeholder='Search history']", "new slow");
    await browser("wait", "--fn", "!document.querySelector('.scan-progress')");
    await browser("fill", "input[placeholder='Search history']", "missing");
    await browser("wait", ".list-empty .empty-state");
    await browser("fill", "input[placeholder='Search history']", "missin");
    await browser("wait", "--fn", "Number(getComputedStyle(document.querySelector('.scan-progress')).opacity) > 0");
    for (let deletion = 0; deletion < 5; deletion++)
    {
        await browser("press", "Backspace");
        await browser(
            "eval",
            `(() => {
            const scan = document.querySelector('.scan-progress');
            if (!scan || Number(getComputedStyle(scan).opacity) <= 0) throw Error('Deleting the query reset the active scan');
            if (document.querySelector('.list-empty .empty-state')) throw Error('Pending search showed the empty introduction');
            return true;
        })()`
        );
    }
    await browser("fill", "input[placeholder='Search history']", "");
    await browser(
        "eval",
        "if(document.querySelector('.scan-progress') || !document.querySelector('.collection-row')) throw Error('Clearing search did not immediately restore quiet cached inventory'); true"
    );
    await browser("screenshot", join(output, "history-cleared-query.png"));
    await browser(
        "eval",
        "window.fastScanVisible=false; window.checkFastScan=true; (()=>{const sample=()=>{const scan=document.querySelector('.scan-progress'); if(scan && Number(getComputedStyle(scan).opacity)>0)window.fastScanVisible=true; if(window.checkFastScan)requestAnimationFrame(sample);};requestAnimationFrame(sample);})(); true"
    );
    await browser("fill", "input[placeholder='Search history']", "fast");
    await browser("wait", "--fn", "!document.querySelector('.scan-progress')");
    await browser(
        "eval",
        "window.checkFastScan=false; if(window.fastScanVisible)throw Error('Fast search flashed the scan'); true"
    );

    await browser(
        "eval",
        "window.historyInvocations = Number(document.documentElement.dataset.actionInvocationCount ?? 0); true"
    );
    await browser("click", ".collection-track [role=option]");
    await browser(
        "wait",
        "--fn",
        "Number(document.documentElement.dataset.actionInvocationCount ?? 0) === window.historyInvocations + 1"
    );
    await browser("fill", "input[placeholder='Search history']", "leave pending");
    await browser("wait", ".scan-progress");
    await browser("press", "Escape");
    await browser("wait", "[data-composer]");
    await browser("wait", "1000");
    await browser(
        "eval",
        "if(document.querySelector('.extension-view .scan-progress') || !document.querySelector('[data-composer]'))throw Error('Late history search changed the conversation route'); true"
    );
}
