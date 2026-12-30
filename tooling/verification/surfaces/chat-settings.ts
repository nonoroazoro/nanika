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
    await browser("wait", "[role='switch'][aria-label='Codex Enable']");
    await browser(
        "eval",
        `(() => {
        const labels = ['Codex', 'Claude Code', 'Antigravity'];
        for (const label of labels) if (!document.body.innerText.includes(label)) throw new Error('Missing provider ' + label);
        const groupTitles = [...document.querySelectorAll('.configuration-group > h2')].map(el => el.textContent.trim());
        if (groupTitles.join('|') !== 'Chat|Codex|Claude Code|Antigravity') {
            throw new Error('Unexpected Chat group order: ' + groupTitles.join('|'));
        }
        if (!document.querySelector('input[aria-label="Default proxy"]')) {
            throw new Error('Missing global Default proxy setting');
        }
        const initialProxyBtn = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] button.inline-property-action');
        if (!initialProxyBtn?.hasAttribute('disabled')) {
            throw new Error('Expected empty Default proxy play button to be disabled and grayed out');
        }
        const groupIcons = [...document.querySelectorAll('.configuration-group .group-icon img')];
        if (groupIcons.length !== 3 || !groupIcons.every(img => img.complete && img.naturalWidth > 0)) {
            throw new Error('Expected three loaded provider group icons');
        }
        if (document.querySelectorAll('[role="switch"][aria-label$=" Enable"]').length !== 3) throw new Error('Expected three disambiguated enable controls');
        const disclosures = [...document.querySelectorAll('.advanced-disclosure')];
        if (disclosures.length !== 3 || disclosures.some(el => el.classList.contains('open'))) {
            throw new Error('Expected three collapsed Advanced disclosures by default');
        }
        for (const el of disclosures) {
            const btn = el.querySelector('button.advanced-summary');
            const panel = el.querySelector('.advanced-panel');
            if (btn?.getAttribute('aria-expanded') !== 'false') throw new Error('Expected aria-expanded=false on closed Advanced toggle');
            if (!panel?.hasAttribute('inert')) throw new Error('Expected inert on closed Advanced panel');
            const tp = getComputedStyle(panel).transitionProperty;
            if (!tp.includes('grid-template-rows') || !tp.includes('opacity')) {
                throw new Error('Missing grid-template-rows/opacity motion on Advanced panel: ' + tp);
            }
        }
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chat settings overflow horizontally');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "chat-settings-en.png"));

    // Search for Proxy and verify grouped search disambiguation + auto-expand motion.
    await browser("fill", "input[aria-label='Search settings']", "Proxy");
    await browser("wait", ".result-field");
    await browser(
        "eval",
        `(() => {
        const items = [...document.querySelectorAll('.result-field')].map(el => el.textContent.trim());
        if (!items.includes('Default proxy') || !items.includes('Codex · Proxy') || !items.includes('Claude Code · Proxy')) {
            throw new Error('Expected disambiguated Proxy search results, got: ' + items.join(', '));
        }
        [...document.querySelectorAll('.result-field')].find(el => el.textContent.trim() === 'Codex · Proxy').click();
        return true;
    })()`
    );
    await browser("wait", "--fn", "document.querySelectorAll('.advanced-disclosure.open').length === 1");
    await browser("fill", "input[aria-label='Search settings']", "");
    await browser("click", "button.advanced-summary[aria-label='Codex Advanced']");
    await browser("wait", "--fn", "document.querySelectorAll('.advanced-disclosure.open').length === 0");

    // Adding or clearing the first override must not move either field during a save.
    await browser("click", "button.advanced-summary[aria-label='Codex Advanced']");
    await browser(
        "eval",
        `(async () => {
        const panel = document.querySelector(".advanced-disclosure.open");
        await Promise.all(panel.getAnimations({ subtree: true }).map(animation => animation.finished));
        const elements = [...panel.querySelectorAll(".advanced-summary, input")];
        if (elements.length !== 3) throw Error("Missing advanced controls");
        const geometry = () => elements.map(el => {
            const rect = el.getBoundingClientRect();
            return [rect.x, rect.y, rect.width, rect.height];
        });
        const before = JSON.stringify(geometry());
        const input = elements[2];
        for (const value of ["http://127.0.0.1:8888", ""]) {
            input.focus({ preventScroll: true });
            input.value = value;
            input.dispatchEvent(new Event("input", { bubbles: true }));
            input.blur();
            const start = performance.now();
            do {
                await new Promise(requestAnimationFrame);
                if (JSON.stringify(geometry()) !== before) throw Error("Advanced badge shifted the settings fields");
                if (performance.now() - start > 2000) throw Error("Advanced badge did not update");
            } while (!!panel.querySelector(".advanced-badge") !== !!value || performance.now() - start < 300);
        }
        return true;
    })()`
    );
    await browser("click", "button.advanced-summary[aria-label='Codex Advanced']");
    await browser("eval", "delete document.documentElement.dataset.settingsWrites; true");

    // Failed save on an advanced setting sets aria-invalid without counting unsaved draft in badge.
    await browser("click", "button.advanced-summary[aria-label='Codex Advanced']");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('input[aria-label=\"Codex CLI path\"]') && !document.querySelector('.advanced-panel')?.hasAttribute('inert')"
    );
    await browser(
        "eval",
        `(() => {
        window.failNextSettingsWrite("rejected");
        window.__cliRowHeightBefore = document.querySelector('[id="settings/nanika.chat/field/chat.codex.executable"]')?.getBoundingClientRect().height ?? 0;
        return true;
    })()`
    );
    await browser("fill", "input[aria-label='Codex CLI path']", "/Example/BadPath");
    await browser("press", "Tab");
    await browser("eval", "if (document.activeElement instanceof HTMLElement) document.activeElement.blur(); true");
    await browser(
        "wait",
        "[id='settings/nanika.chat/field/chat.codex.executable'] .setting-error-indicator .setting-error-dot"
    );
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.toast') || document.querySelector('.settings-banner')) throw new Error('Field failure rendered a toast or banner');
        const cliRowHeightAfter = document.querySelector('[id="settings/nanika.chat/field/chat.codex.executable"]')?.getBoundingClientRect().height ?? 0;
        if (Math.abs(cliRowHeightAfter - window.__cliRowHeightBefore) > 0.5) {
            throw new Error('Field error caused layout shift: ' + window.__cliRowHeightBefore + ' -> ' + cliRowHeightAfter);
        }
        const input = document.querySelector('input[aria-label="Codex CLI path"]');
        if (input?.getAttribute('aria-invalid') !== 'true') throw new Error('Failed save did not mark CLI path aria-invalid');
        if (document.querySelector('.advanced-disclosure .advanced-badge')) {
            throw new Error('Customized badge must not count unsaved failed value');
        }
        return true;
    })()`
    );
    await browser("hover", "[id='settings/nanika.chat/field/chat.codex.executable'] button.setting-error-trigger");
    await browser("wait", ".setting-tooltip.is-error");
    await browser(
        "eval",
        `(() => {
        const tip = document.querySelector('.setting-tooltip.is-error');
        if (!tip?.textContent?.trim()) throw new Error('Expected error tooltip on red dot hover');
        const box = tip.getBoundingClientRect();
        if (box.right > innerWidth || box.left < 0) throw new Error('Error tooltip clipped horizontally');
        return true;
    })()`
    );
    await browser("mouse", "move", "0", "0");
    await browser("wait", "--fn", "!document.querySelector('.setting-tooltip.is-error')");
    await browser("click", "[id='settings/nanika.chat/field/chat.codex.executable'] button.setting-error-trigger");
    await browser("wait", ".setting-tooltip.is-error");
    await browser("mouse", "move", "0", "0");

    // Collapse while error already exists on CLI path, trigger held failure on second advanced field, and verify auto-reopen.
    await browser("fill", "input[aria-label='Codex Proxy']", "http://127.0.0.1:9999");
    await browser("eval", "window.failNextSettingsWrite('rejected', true); true");
    await browser("press", "Tab");
    await browser("wait", "--fn", "Number(document.documentElement.dataset.settingsWrites) >= 2");
    await browser("click", "button.advanced-summary[aria-label='Codex Advanced']");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('button.advanced-summary[aria-label=\"Codex Advanced\"]')?.getAttribute('aria-expanded') === 'false'"
    );
    await browser("eval", "window.releaseSettingsWrite(); true");
    await browser("wait", "[id='settings/nanika.chat/field/chat.codex.proxy'] .setting-error-indicator");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('button.advanced-summary[aria-label=\"Codex Advanced\"]')?.getAttribute('aria-expanded') === 'true'"
    );

    // Now persist global proxy + both overrides cleanly and verify saved badge count = 2.
    await browser("fill", "input[aria-label='Default proxy']", "http://127.0.0.1:7890");
    await browser("fill", "input[aria-label='Codex CLI path']", "/Example/CLI 工具/codex");
    await browser("fill", "input[aria-label='Codex Proxy']", "http://127.0.0.1:8888");
    await browser("press", "Tab");
    await browser("wait", "--fn", "Number(document.documentElement.dataset.settingsWrites) >= 5");
    await browser(
        "eval",
        `(() => {
        const testButton = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] button.inline-property-action');
        if (!testButton) throw new Error('Missing embedded inline proxy play button');
        if (testButton.hasAttribute('disabled')) {
            throw new Error('Inline proxy play button must enable once Default proxy is filled');
        }
        if (testButton.textContent?.trim()) {
            throw new Error('Inline proxy play button must be icon-only, got: ' + testButton.textContent);
        }
        const svg = testButton.querySelector('svg');
        if (!svg || getComputedStyle(svg).fill !== 'none') {
            throw new Error('Inline proxy test icon must use Lucide outline stroke geometry');
        }
        const proxyInput = document.querySelector('input[aria-label="Default proxy"]');
        const cliInput = document.querySelector('input[aria-label="Codex CLI path"]');
        if (proxyInput && cliInput) {
            const diff = Math.abs(proxyInput.getBoundingClientRect().right - cliInput.getBoundingClientRect().right);
            if (diff > 1) {
                throw new Error('Proxy input right edge misaligned from sibling string inputs: ' + diff);
            }
        }
        const summary = document.querySelector('.advanced-disclosure.open button.advanced-summary');
        if (summary) {
            const style = getComputedStyle(summary);
            if (style.borderBottomLeftRadius !== '0px' || style.borderBottomRightRadius !== '0px') {
                throw new Error('Open Advanced summary must keep square bottom corners: ' + style.borderBottomLeftRadius);
            }
        }
        const hintTrigger = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] button.setting-hint-trigger');
        if (!hintTrigger) {
            throw new Error('Expected setting hint (i) trigger next to Default proxy');
        }
        if (document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] .property-copy p')) {
            throw new Error('Static property descriptions must live inside (i) tooltip instead of inline <p>');
        }
        window.__proxyRowHeightBefore = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"]')?.getBoundingClientRect().height ?? 0;
        window.failNextProxyTest(true);
        return true;
    })()`
    );
    await browser("click", "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action");
    await browser(
        "wait",
        "[id='settings/nanika.chat/field/chat.proxy'] .setting-error-indicator .setting-error-dot"
    );
    await browser("wait", "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action.is-error");
    await browser(
        "eval",
        `(() => {
        const proxyRowHeightAfter = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"]')?.getBoundingClientRect().height ?? 0;
        if (Math.abs(proxyRowHeightAfter - window.__proxyRowHeightBefore) > 0.5) {
            throw new Error('Proxy test failure caused layout shift: ' + window.__proxyRowHeightBefore + ' -> ' + proxyRowHeightAfter);
        }
        return true;
    })()`
    );
    await browser("click", "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action");
    await browser(
        "wait",
        "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action[data-status='success']"
    );
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] .setting-error-indicator')) {
            throw new Error('Successful proxy check must not render a verbose status paragraph');
        }
        const status = document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] [role="status"]');
        if (!status?.textContent?.trim()) {
            throw new Error('Successful proxy check must expose an accessible role=status announcement');
        }
        return true;
    })()`
    );
    // Move pointer off the button before clicking again so hovering opens the fresh success tooltip reliably.
    await browser("hover", "input[aria-label='Default proxy']");
    await browser("click", "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action");
    await browser(
        "wait",
        "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action[data-status='success']"
    );
    await browser("hover", "input[aria-label='Default proxy']");
    await browser(
        "hover",
        "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action[data-status='success']"
    );
    await browser("wait", ".setting-tooltip.is-success");
    await browser(
        "eval",
        `(() => {
        const successTip = document.querySelector('.setting-tooltip.is-success');
        if (!successTip?.textContent?.trim()) {
            throw new Error('Successful proxy check must show success tooltip label');
        }
        document.querySelector('[id="settings/nanika.chat/field/chat.proxy"] button.inline-property-action')?.focus();
        return true;
    })()`
    );
    // Keyboard Enter activates the inline action and dismisses the active tooltip.
    await browser(
        "wait",
        "--fn",
        "document.activeElement === document.querySelector('[id=\"settings/nanika.chat/field/chat.proxy\"] button.inline-property-action')"
    );
    await browser("press", "Enter");
    await browser("wait", "--fn", "!document.querySelector('.setting-tooltip')");
    await browser(
        "wait",
        "[id='settings/nanika.chat/field/chat.proxy'] button.inline-property-action[data-status='success']"
    );
    await browser("mouse", "move", "0", "0");
    await browser("click", "[id='settings/nanika.chat/field/chat.proxy'] button.setting-hint-trigger");
    await browser("wait", ".setting-tooltip:not(.is-error)");
    await browser(
        "eval",
        `(() => {
        const tooltip = document.querySelector('.setting-tooltip:not(.is-error)');
        if (!tooltip?.textContent?.trim()) throw new Error('Expected SettingHint tooltip text on hover/click');
        const tipBox = tooltip.getBoundingClientRect();
        if (tipBox.right > innerWidth || tipBox.left < 0) throw new Error('SettingHint tooltip clipped horizontally');
        const btn = document.querySelector('.advanced-disclosure.open button.advanced-summary');
        const badge = document.querySelector('.advanced-disclosure.open .advanced-badge');
        const badgeText = badge?.textContent.trim();
        if (!badgeText?.includes('2')) throw new Error('Expected customized count badge 2, got: ' + badgeText);
        if (!badge?.id || btn?.getAttribute('aria-describedby') !== badge.id) {
            throw new Error('Expected advanced-summary aria-describedby to reference badge id');
        }
        return true;
    })()`
    );

    // Verify reduced-motion suppresses open Advanced transition as well as close.
    await browser("set", "media", "dark", "reduced-motion");
    await browser(
        "eval",
        `(() => {
        const panel = document.querySelector('.advanced-disclosure.open .advanced-panel');
        const style = panel ? getComputedStyle(panel) : null;
        if (!style || (style.transitionProperty !== 'none' && !style.transitionDuration.split(',').every(d => d.trim() === '0s'))) {
            throw new Error('Expected reduced motion to disable open Advanced transition, got: ' + style?.transitionProperty + ' / ' + style?.transitionDuration);
        }
        return true;
    })()`
    );
    await browser("set", "media", "light", "no-preference");
    await browser("screenshot", join(output, "chat-settings-light.png"));
    await browser("set", "media", "dark", "no-preference");
    await browser("set", "viewport", "620", "680");
    await browser(
        "eval",
        "if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chat settings overflow horizontally at 620px'); true"
    );
    await browser("set", "viewport", "920", "680");

    await browser("eval", "window.changeSettingsLanguage('zh-Hans'); true");
    await browser("wait", "input[aria-label='Codex CLI 路径']");
    await browser(
        "eval",
        `(() => {
        const globalProxy = document.querySelector('input[aria-label="默认代理"]');
        const cli = document.querySelector('input[aria-label="Codex CLI 路径"]');
        const proxy = document.querySelector('input[aria-label="Codex 代理地址"]');
        if (globalProxy?.value !== 'http://127.0.0.1:7890') throw new Error('Language change discarded global proxy');
        if (cli?.value !== '/Example/CLI 工具/codex') throw new Error('Language change discarded CLI override');
        if (proxy?.value !== 'http://127.0.0.1:8888') throw new Error('Language change discarded Proxy');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chat settings overflow horizontally');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "chat-settings-zh.png"));
    await browser("eval", "location.search = '?surface=settings'; true");
}
