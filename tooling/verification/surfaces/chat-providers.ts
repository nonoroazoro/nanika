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
        "[...document.querySelectorAll('.collection-icon img')].length === 3 && [...document.querySelectorAll('.collection-icon img')].every(image => image.complete && image.naturalWidth > 0)"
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

    // Row 2: Issue state (Claude Code) — normal row, danger dot, path shown, version omitted, Enter does not open.
    await browser("press", "ArrowDown");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=option][aria-selected=true]')?.textContent.includes('Claude Code')"
    );
    await browser("press", "Enter");
    await browser(
        "eval",
        `(() => {
        if (!document.querySelector('.detail-pane .metadata-tone[data-tone="danger"]')) throw new Error('Expected danger tone dot for issue provider');
        if (!document.querySelector('.detail-pane')?.textContent.includes('/custom/missing/claude')) throw new Error('Expected configured path for issue provider');
        if (document.querySelector('.detail-pane')?.textContent.includes('CLI version')) throw new Error('Issue provider must not render unknown version');
        if (Number(document.documentElement.dataset.actionInvocationCount ?? 0) !== window.providerInvocations) throw new Error('Issue provider invoked open action');
        return true;
    })()`
    );

    // Row 3: Muted unavailable state (Antigravity) — muted row, muted dot, only Status shown, Enter does not open.
    await browser("press", "ArrowDown");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=option][aria-selected=true]')?.textContent.includes('Antigravity')"
    );
    await browser("press", "Enter");
    await browser(
        "eval",
        `(() => {
        const rows = [...document.querySelectorAll('[role=option]')];
        if (!rows[2]?.querySelector('.collection-row.muted')) throw new Error('Expected muted class on disabled provider row');
        if (rows[0]?.querySelector('.collection-row.muted') || rows[1]?.querySelector('.collection-row.muted')) throw new Error('Ready and issue rows must not be muted');
        if (!document.querySelector('.detail-pane .metadata-tone[data-tone="muted"]')) throw new Error('Expected muted tone dot');
        if (document.querySelectorAll('.detail-pane dl > div').length !== 1) throw new Error('Muted provider detail must only show Status row');
        if (Number(document.documentElement.dataset.actionInvocationCount ?? 0) !== window.providerInvocations) throw new Error('Muted provider invoked open action');
        return true;
    })()`
    );

    // Return to Row 1 (Codex Ready) for EN & ZH-Hans verification & screenshots.
    await browser("click", "[role=option][aria-posinset='1']");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=option][aria-selected=true]')?.textContent.includes('Codex')"
    );
    for (const locale of ["en", "zh-Hans"])
    {
        await browser("eval", `window.changeLauncherLanguage('${locale}')`);
        await browser("wait", "--fn", `document.documentElement.lang === '${locale}'`);
        await browser(
            "eval",
            `(() => {
            const rows = [...document.querySelectorAll('[role=option]')];
            if (rows.length !== 3) throw new Error('Expected three providers');
            if (!rows[0].textContent.includes('1.2.3') || rows[0].textContent.includes('detected')) throw new Error('Ready provider row contains verbose status');
            const expectedStatus = '${locale}' === 'en' ? 'Ready' : '就绪';
            if (!document.querySelector('.detail-pane .metadata-tone[data-tone="positive"]')) throw new Error('Expected positive tone dot on ready provider');
            if (!document.querySelector('.detail-pane')?.textContent.includes(expectedStatus)) throw new Error('Missing concise ready status: ' + expectedStatus);
            const expectedIssue = '${locale}' === 'en' ? 'Invalid path' : '路径无效';
            const expectedMuted = '${locale}' === 'en' ? 'Disabled' : '已禁用';
            if (!rows[1].textContent.includes(expectedIssue) || !rows[2].textContent.includes(expectedMuted)) throw new Error('Missing concise issue/disabled subtitles');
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
        await browser("wait", "button[aria-label='Switch agent']");
        for (let attempt = 0; attempt < 3; attempt++)
        {
            await browser("click", "button[aria-label='Switch agent']");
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
