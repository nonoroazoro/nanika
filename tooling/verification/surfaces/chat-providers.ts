import { join } from "node:path";

import { verifyListLayout } from "./list-layout.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Check the shared provider list with actual Chat localization resources.
 * @param browser Owned browser session
 * @param output Screenshot directory
 */
export async function verifyChatProviders(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=chat-providers'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "--text", "1.2.3");
    await browser(
        "wait",
        "--fn",
        "[...document.querySelectorAll('.collection-icon img')].length === 5 && [...document.querySelectorAll('.collection-icon img')].every(image => image.complete && image.naturalWidth > 0)"
    );
    await verifyListLayout(browser, ".collection-track");
    await browser(
        "eval",
        "window.providerInvocations = Number(document.documentElement.dataset.actionInvocationCount ?? 0); true"
    );
    await browser("click", "[role=option][aria-posinset='1']");
    await browser(
        "eval",
        "if(Number(document.documentElement.dataset.actionInvocationCount ?? 0) !== window.providerInvocations) throw Error('Split list executed on single click'); true"
    );

    await browser("press", "ArrowDown");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=option][aria-selected=true]')?.textContent.includes('Claude Code')"
    );
    for (const locale of ["en", "zh-Hans"])
    {
        await browser("eval", `window.changeLauncherLanguage('${locale}')`);
        await browser("wait", "--fn", `document.documentElement.lang === '${locale}'`);
        await browser(
            "eval",
            `(() => {
            if (document.querySelectorAll('[role=option]').length !== 5) throw new Error('Expected five providers');
            if ([...document.querySelectorAll('[role=option]')].some(row => !row.textContent.includes('1.2.3') || row.textContent.includes('detected'))) throw new Error('Provider row contains verbose status');
            if (document.querySelector('footer')?.textContent.includes('Check providers again') || document.querySelector('footer')?.textContent.includes('重新检测')) throw new Error('Unsupported provider has a misleading primary action');
            if (document.documentElement.scrollWidth > innerWidth) throw new Error('Provider view overflows');
            if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
            return true;
        })()`
        );
        await browser("screenshot", join(output, `chat-providers-${locale}.png`));
    }
    for (const state of ["conversation", "conversation-providers-loading"])
    {
        await browser("eval", `location.search = '?surface=launcher&state=${state}'; true`);
        await browser("wait", "input[aria-label='Search for apps and commands']");
        await browser("press", "Enter");
        await browser("wait", "button[aria-label='Switch provider']");
        for (let attempt = 0; attempt < 3; attempt++)
        {
            await browser("click", "button[aria-label='Switch provider']");
            await browser("wait", ".extension-view");
            if (state === "conversation-providers-loading")
            {
                await browser(
                    "wait",
                    "--fn",
                    "Number(getComputedStyle(document.querySelector('.scan-progress')).opacity) > 0.9"
                );
            }
            await browser(
                "eval",
                `window.agentReturnFrames = [];
                window.addEventListener('keydown', event => {
                    if (event.key !== 'Escape') return;
                    let frames = 0;
                    function sample() {
                        window.agentReturnFrames.push([...document.querySelectorAll('#app > .extension-view, #app > .conversation')]
                            .map(element => ({ top: element.getBoundingClientRect().top, height: element.getBoundingClientRect().height })));
                        if (++frames < 24) requestAnimationFrame(sample);
                    }
                    requestAnimationFrame(sample);
                }, { once: true }); true`
            );
            await browser("press", "Escape");
            await browser("wait", "--fn", "window.agentReturnFrames.length === 24");
            await browser(
                "eval",
                `if (window.agentReturnFrames.some(roots => roots.length !== 1 || Math.abs(roots[0].top) > 1 || Math.abs(roots[0].height - innerHeight) > 1))
                    throw Error('Agent return retained or displaced a route: ' + JSON.stringify(window.agentReturnFrames));
                if (!document.querySelector('.conversation')) throw Error('Agent return did not restore conversation');
                if (window.verificationErrors.length) throw Error(window.verificationErrors.join('\\n'));
                true`
            );
        }
    }
    await browser("eval", "location.search = '?surface=launcher'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
}
