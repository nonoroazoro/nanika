import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify Chat's manifest-backed settings through the ordinary product components.
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyChatSettings(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=settings&state=chat'; true");
    await browser("wait", "input[aria-label='Executable path']");
    await browser(
        "eval",
        `(() => {
        const labels = ['Codex', 'Claude Code', 'Grok Build', 'OpenCode', 'Cursor'];
        for (const label of labels) if (!document.body.innerText.includes(label)) throw new Error('Missing provider ' + label);
        const groupTitles = [...document.querySelectorAll('.configuration-group > h2')].map(el => el.textContent.trim());
        if (groupTitles.join('|') !== 'Chat|Codex|Claude Code|Grok Build|OpenCode|Cursor') {
            throw new Error('Unexpected Chat group order: ' + groupTitles.join('|'));
        }
        if (document.querySelectorAll('input[aria-label="Executable path"]').length !== 5) throw new Error('Expected five overrides');
        if (document.querySelectorAll('[role="switch"][aria-label="Enable agent"]').length !== 5) throw new Error('Expected five enable controls');
        document.querySelector('input[aria-label="Executable path"]').setAttribute('data-chat-override', '');
        return true;
    })()`
    );
    await browser("fill", "[data-chat-override]", "/Example/CLI 工具/codex");
    await browser("press", "Tab");
    await browser("wait", "--fn", "Number(document.documentElement.dataset.settingsWrites) > 0");
    await browser("screenshot", join(output, "chat-settings-en.png"));
    await browser("eval", "window.changeSettingsLanguage('zh-Hans'); true");
    await browser("wait", "input[aria-label='可执行文件路径']");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="可执行文件路径"]');
        if (input?.value !== '/Example/CLI 工具/codex') throw new Error('Language change discarded override');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chat settings overflow horizontally');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "chat-settings-zh.png"));
    await browser("eval", "location.search = '?surface=settings'; true");
}
