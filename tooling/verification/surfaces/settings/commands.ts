import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies the declarative extension commands card across locales, themes, filtering, toggles, and search reveal.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyCommandsSection(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=commands");
    await browser("set", "viewport", "920", "680");
    await browser("set", "media", "dark", "no-preference");
    await browser("wait", ".commands-section .command-row");
    await browser(
        "eval",
        `(() => {
        const rows = [...document.querySelectorAll('.commands-section .command-row')];
        if (rows.length !== 3) throw new Error('Expected 3 fixture commands, found ' + rows.length);
        const badge = document.querySelector('.commands-count')?.textContent?.trim();
        if (!badge?.includes('2') || !badge?.includes('3')) {
            throw new Error('Unexpected enabled count badge: ' + badge);
        }
        const shutdown = document.getElementById('settings/nanika.clipboard/command/shutdown');
        if (!shutdown?.classList.contains('is-hidden')) {
            throw new Error('Hidden command row must be dimmed');
        }
        const shutdownPill = shutdown.querySelector('.confirm-pill');
        if (!shutdownPill?.disabled) {
            throw new Error('Hidden command confirmation toggle must be disabled');
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-commands-dark-en.png"));

    await browser("set", "media", "light", "no-preference");
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "--text", "清倒废纸篓");
    await browser(
        "wait",
        "--fn",
        "getComputedStyle(document.querySelector('#settings\\\\/nanika\\\\.clipboard\\\\/command\\\\/shutdown .checkbox-box')).backgroundColor === 'rgb(255, 255, 255)'"
    );
    await browser("screenshot", join(output, "settings-commands-light-zh.png"));
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser("wait", "--text", "Empty Trash");
    await browser("set", "media", "dark", "no-preference");

    // Inline filter hides non-matching rows without reordering matching ones.
    const filter = ".commands-filter input[type='search']";
    await browser("fill", filter, "trash");
    await browser(
        "eval",
        `(() => {
        const rows = [...document.querySelectorAll('.commands-section .command-row')];
        if (rows.length !== 1 || rows[0].id !== 'settings/nanika.clipboard/command/trash.empty') {
            throw new Error('Expected only trash.empty after filtering, got ' + rows.map(row => row.id).join(','));
        }
        return true;
    })()`
    );

    // Sidebar search jump to a command filtered out by the inline filter clears the filter and reveals the row.
    await browser("fill", ".sidebar input", "shutdown");
    await browser(
        "wait",
        "--fn",
        "document.querySelectorAll(\"nav[aria-label='Settings search results'] button\").length >= 1"
    );
    await browser(
        "eval",
        `(() => {
        const target = [...document.querySelectorAll("nav[aria-label='Settings search results'] button")].find(button =>
            button.textContent?.includes('Shut Down')
        );
        if (!target) throw new Error('Sidebar search did not list Shut Down command');
        target.click();
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector(\".commands-filter input[type='search']\").value === ''"
    );
    await browser(
        "eval",
        `(() => {
        const row = document.getElementById('settings/nanika.clipboard/command/shutdown');
        if (!row) throw new Error('Shut Down row not revealed after clearing inline filter');
        return true;
    })()`
    );
    await browser("fill", ".sidebar input", "");

    // Confirmation toggle must not shift row geometry.
    await browser(
        "eval",
        `(async () => {
        const row = document.getElementById('settings/nanika.clipboard/command/trash.empty');
        const pill = row?.querySelector('.confirm-pill');
        if (!row || !pill) throw new Error('Missing trash.empty confirmation pill');
        if (pill.getAttribute('aria-pressed') !== 'true') throw new Error('Expected initial confirm=true');
        const before = pill.getBoundingClientRect();
        pill.click();
        await new Promise(resolve => setTimeout(resolve, 60));
        if (pill.getAttribute('aria-pressed') !== 'false') throw new Error('Confirm pill did not toggle off');
        const after = pill.getBoundingClientRect();
        if (Math.abs(before.width - after.width) > 0.5 || Math.abs(before.left - after.left) > 0.5) {
            throw new Error('Confirmation toggle shifted layout: ' + JSON.stringify({ before, after }));
        }
        return true;
    })()`
    );

    // Visibility checkbox updates count badge and dimmed state.
    await browser(
        "eval",
        `(async () => {
        const row = document.getElementById('settings/nanika.clipboard/command/trash.empty');
        const checkbox = row?.querySelector('[role=checkbox]');
        if (!row || !checkbox) throw new Error('Missing trash.empty visibility checkbox');
        checkbox.click();
        await new Promise(resolve => setTimeout(resolve, 60));
        if (!row.classList.contains('is-hidden')) throw new Error('Unchecking command did not dim row');
        const badge = document.querySelector('.commands-count')?.textContent?.trim();
        if (!badge?.includes('1') || !badge?.includes('3')) {
            throw new Error('Expected 1 / 3 enabled count after hiding trash.empty, got ' + badge);
        }
        checkbox.click();
        await new Promise(resolve => setTimeout(resolve, 60));
        if (row.classList.contains('is-hidden')) throw new Error('Re-checking command did not restore row');
        return true;
    })()`
    );
}
