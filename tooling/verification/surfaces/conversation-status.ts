import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify localized non-happy-path presentation without repeating native provider operations.
 * @param browser Owned browser session
 * @param output Screenshot directory
 */
export async function verifyConversationStatus(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser(
        "eval",
        "window.composerBeforeRestore = document.querySelector('.composer-row').getBoundingClientRect().top; window.completeConversationRestore(); true"
    );
    await browser("wait", ".conversation-status-bar [role=combobox]");
    await browser(
        "eval",
        "const delta = document.querySelector('.composer-row').getBoundingClientRect().top - window.composerBeforeRestore; if (Math.abs(delta) > 1) throw new Error('Ready publication moved composer by ' + delta + 'px'); true"
    );
    await browser("fill", "[data-composer]", "Keep this draft 中文");
    await browser("set", "viewport", "460", "420");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        for (const locale of ["en", "zh-Hans"])
        {
            await browser("eval", `window.changeLauncherLanguage('${locale}'); true`);
            for (const status of ["signin", "failed", "interrupted", "setup"])
            {
                await browser("eval", `window.publishConversationStatus('${status}'); true`);
                const expected = {
                    en: {
                        signin: "Sign in with codex login",
                        failed: "Error",
                        interrupted: "Interrupted",
                        setup: "Start a conversation"
                    },
                    "zh-Hans": { signin: "codex login", failed: "错误", interrupted: "已中断", setup: "开始对话" }
                };
                const isError = status === "failed" || status === "signin";
                await browser(
                    "wait",
                    "--fn",
                    `(() => {
                const content = document.querySelector('.conversation').textContent;
                const expected = ${JSON.stringify(expected)}['${locale}']['${status}'];
                return content.includes(expected);
            })()`
                );
                await browser(
                    "eval",
                    `(() => {
                if (${status === "setup"}) {
                    if (document.querySelector('.conversation-status-bar, [data-composer], .message-log')) throw new Error('Setup mounted conversation controls');
                    const setup = document.querySelector('.setup-paths');
                    if (!setup || setup.querySelectorAll('button').length !== 2) throw new Error('Setup actions are unavailable');
                    const action = setup.querySelector('button').getBoundingClientRect();
                    if (action.top < 0 || action.bottom > innerHeight) throw new Error('Required setup action is scrolled out of view');
                } else {
                    const composer = document.querySelector('[data-composer]');
                    if (window.readComposerText() !== 'Keep this draft 中文') throw new Error('Status publication lost the draft');
                    const send = document.querySelector('.send-button');
                    if (!send || send.disabled) throw new Error('Status disabled submission');
                    if (${isError} && !document.querySelector('.message-log article[data-role=system][role=status]')) throw new Error('CLI error is not an accessible message');
                    const error = document.querySelector('article[data-severity=error]');
                    if (error) {
                        const probe = document.createElement('span');
                        probe.style.color = 'var(--text-danger)';
                        error.append(probe);
                        const expected = getComputedStyle(probe).color;
                        probe.remove();
                        for (const element of [error, ...error.querySelectorAll('.message-label, .message-heading, .text-document')]) {
                            if (getComputedStyle(element).color !== expected) throw new Error('Error message does not use the theme error color');
                        }
                    }
                    if (document.querySelector('.composer-status') || document.querySelector('.conversation footer').textContent.includes('401 Unauthorized')) throw new Error('Composer contains status/error text');
                }
                if (document.querySelector('.working-indicator')) throw new Error('Settled status still reports working');
                if (document.documentElement.scrollWidth > innerWidth || scrollY !== 0) throw new Error('Status overflows the window');
                if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
                return true;
            })()`
                );
                await browser("screenshot", join(output, `conversation-${status}-${locale}-${theme}.png`));
            }
        }
    }
    await verifyConversationDiagnostics(browser, output);
}

/** Verify full diagnostics use the shared message actions and align their heading. */
export async function verifyConversationDiagnostics(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        for (const locale of ["en", "zh-Hans"])
        {
            await browser(
                "eval",
                `window.changeLauncherLanguage('${locale}'); window.publishConversationStatus('writer'); true`
            );
            await browser(
                "wait",
                "--fn",
                "(() => { const button = document.querySelector('article[data-severity=error] .copy-button'); const footer = document.querySelector('.conversation footer'); return Boolean(document.querySelector('.diagnostic-body')?.textContent.includes('already has an active writer') && button && footer && button.closest('.virtual-row')?.getAnimations().length === 0 && button.getBoundingClientRect().bottom <= footer.getBoundingClientRect().top); })()"
            );
            await browser(
                "eval",
                `(() => {
                const article = document.querySelector('article[data-severity=error]');
                if (article.querySelector('details, summary')) throw Error('Error details must never collapse');
                const icon = article.querySelector('.message-heading svg').getBoundingClientRect();
                const label = article.querySelector('.message-label').getBoundingClientRect();
                if (Math.abs((icon.top + icon.bottom - label.top - label.bottom) / 2) > 1) throw Error('Error icon and heading are not centered');
                if (!article.querySelector('.message-actions time')) throw Error('Missing error timestamp');
                if (article.querySelectorAll('button').length !== 1) throw Error('Duplicate diagnostic actions');
                Object.defineProperty(navigator.clipboard, 'write', {configurable: true, value: async items => {
                    window.copiedDiagnostic = await (await items[0].getType('text/plain')).text();
                }});
                return true;
            })()`
            );
            await browser("click", "article[data-severity=error] .copy-button");
            await browser(
                "wait",
                "--fn",
                "window.copiedDiagnostic?.includes('thread 01a18b3a-a268-7150-8664-de644d9298a5 already has an active writer') && window.copiedDiagnostic.includes('Codex')"
            );
            await browser("wait", "article[data-severity=error] .copy-button.copied");
            await browser(
                "wait",
                "--fn",
                "!document.querySelector('article[data-severity=error] .copy-button.copied')"
            );
            await browser("screenshot", join(output, `conversation-writer-${locale}-${theme}.png`));
        }
    }
    await browser(
        "eval",
        "if(window.verificationErrors.length) throw Error(window.verificationErrors.join('\\n')); true"
    );
}
