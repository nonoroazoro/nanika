import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";
import { verifyScrollGutters } from "../../scroll-area.ts";
import { verifyListLayout } from "../list-layout.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verify localized list items, filter state preservation, detail metadata, and scrollbar boundaries.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyLocalizedList(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=localized-list",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "input[placeholder='Search clipboard history']");
    await browser(
        "eval",
        `(() => {
        const text = document.querySelector('.extension-view').textContent.replace(/[\\u2068\\u2069]/g, '');
        if (!text.includes('Image 1920 × 1080') || !text.includes('报告.txt and 2 more')) throw new Error('Generated Clipboard labels did not format in English');
        return true;
    })()`
    );
    await browser("fill", "input[placeholder='Search clipboard history']", "retained query");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'false'"
    );
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('.extension-view input');
        input.setSelectionRange(2, 6);
        const pane = document.querySelector('.extension-viewport');
        pane.scrollTop = 300;
        window.retainedView = { input, pane, row: document.querySelector('[role=option][aria-selected=true]'),
            document: document.querySelector('.text-preview'), filter: document.querySelector('.filter [role=radio][aria-checked=true]'),
            reads: document.documentElement.dataset.localizationReads, events: document.documentElement.dataset.viewEventCount };
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "input[placeholder='搜索剪贴板历史']");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedView;
        const input = document.querySelector('.extension-view input');
        if (input !== kept.input || document.activeElement !== input || input.value !== 'retained query'
            || input.selectionStart !== 2 || input.selectionEnd !== 6) throw new Error('View input state changed with language');
        if (document.querySelector('[role=option][aria-selected=true]') !== kept.row
            || !kept.row.textContent.includes('文本') || !kept.row.textContent.includes('内容类型')) throw new Error('Selected row identity or labels changed incorrectly');
        if (document.querySelector('.extension-viewport') !== kept.pane || kept.pane.scrollTop !== 300) throw new Error('View scroll anchor changed with language');
        if (document.querySelector('.filter [role=radio][aria-checked=true]') !== kept.filter || kept.filter.textContent.trim() !== '所有类型') throw new Error('Filter identity changed');
        if (!kept.document || document.querySelector('.text-preview') !== kept.document) throw new Error('Language change replaced the text document');
        if (!document.querySelector('.detail-pane').textContent.includes('内容类型')
            || !document.querySelector('.detail-pane').textContent.includes("const original = '内容';")
            || !document.querySelector('.detail-pane').textContent.includes('大小')
            || !document.querySelector('.detail-pane').textContent.includes('1.5 KiB')) throw new Error('Detail metadata or original document changed');
        if (document.documentElement.dataset.localizationReads !== kept.reads || document.documentElement.dataset.viewEventCount !== kept.events) throw new Error('Language change caused a resource read or view event');
        const text = document.querySelector('.extension-view').textContent.replace(/[\\u2068\\u2069]/g, '');
        if (!text.includes('图片 1920 × 1080') || !text.includes('报告.txt和另外 2 个文件')) throw new Error('Generated Clipboard facts did not translate');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("hover", ".extension-viewport [role=option][aria-selected=true]");
    await verifyScrollGutters(browser);
    await verifyListLayout(browser, ".extension-viewport");
    await browser("screenshot", join(output, "extension-list-chinese.png"));
    await browser("eval", "document.querySelector('.extension-viewport').scrollTop = 0; true");
    await browser("screenshot", join(output, "clipboard-facts-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "input[placeholder='Search clipboard history']");
    await browser("screenshot", join(output, "clipboard-facts-english.png"));
}

/**
 * Verify file-collection detail presentation translates metadata labels without mutating paths.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyLocalizedFiles(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=localized-files",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", ".file-paths");
    await browser(
        "eval",
        `(() => {
        const detail = document.querySelector('.detail-pane');
        window.retainedFiles = { detail, paths: [...detail.querySelectorAll('.file-paths span')].slice(0, 5).map(node => [node, node.textContent]),
            reads: document.documentElement.dataset.localizationReads, events: document.documentElement.dataset.viewEventCount };
        if (!detail.querySelector('[aria-label="File collection"]') || !detail.textContent.includes('more files')) throw new Error('English file collection labels missing');
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "[aria-label='文件集合']");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedFiles;
        const detail = document.querySelector('.detail-pane');
        const plain = detail.textContent.replace(/[\\u2068\\u2069]/g, '');
        if (detail !== kept.detail || !plain.includes('7 个项目') || !plain.includes('还有 2 个文件') || !plain.includes('路径')) throw new Error('File facts did not translate in place');
        for (const [node, value] of kept.paths) if (!node.isConnected || node.textContent !== value) throw new Error('Language switching rewrote a file path');
        if (document.documentElement.dataset.localizationReads !== kept.reads || document.documentElement.dataset.viewEventCount !== kept.events) throw new Error('File presentation change performed business work');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('File collection overflowed');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "file-collection-chinese.png"));
}

/**
 * Verify bidi-isolated search highlighting keeps tokens contiguous across locale switches.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyIsolatedTitle(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=isolated-title",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "shortcut42");
    await browser("wait", "[role=option] mark");
    await browser(
        "eval",
        `(() => {
        const title = document.querySelector('[role=option] .title');
        if (title.textContent !== 'shortcut\\u206842\\u2069') throw new Error('Highlighting rewrote bidi output');
        if ([...title.querySelectorAll('mark')].map(mark => mark.textContent).join('').replace(/[\\u2066-\\u2069]/gu, '') !== 'shortcut42') throw new Error('Isolates split the highlighted token');
        window.retainedIsolatedTitle = title;
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "input[aria-label='搜索应用和命令']");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('[role=option] .title') !== window.retainedIsolatedTitle) throw new Error('Language replaced literal content');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-isolated-title.png"));
}

/**
 * Verify long translated filter and metadata labels fit without overflow in compact viewports.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyLongLabels(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=launcher&state=long-labels");
    await browser("set", "viewport", "460", "360");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", ".extension-view .filter");
    for (const locale of ["en", "zh-Hans"])
    {
        await browser("eval", `window.changeLauncherLanguage('${locale}')`);
        await browser("wait", "--fn", `document.documentElement.lang === '${locale}'`);
        await browser(
            "eval",
            `(() => {
            const header = document.querySelector('.extension-view header');
            const query = header.querySelector('input');
            const filter = header.querySelector('.filter');
            const bad = [...document.querySelectorAll('.detail-pane dt,.detail-pane dd')]
                .filter(element => element.scrollWidth > element.clientWidth + 1)
                .map(element => ({tag:element.tagName, width:element.clientWidth, scroll:element.scrollWidth}));
            if (query.clientWidth < 120 || filter.getBoundingClientRect().right > innerWidth || bad.length)
                throw new Error('Long translated view text displaced content: ' + JSON.stringify({query:query.clientWidth, filter:filter.getBoundingClientRect().toJSON(), bad}));
            return true;
        })()`
        );
        await browser("screenshot", join(output, `view-long-labels-${locale}.png`));
        await browser("click", ".filter [role=radio]:last-of-type");
        await browser("wait", ".filter [role=radio]:last-of-type[aria-checked=true]");
        await browser("hover", ".extension-view header input");
        await browser("hover", ".filter [role=radio]:last-of-type");
        await browser("wait", "[role=tooltip]");
        await browser(
            "eval",
            `(() => {
            const button = document.querySelector('.filter [role=radio]:last-of-type');
            const tooltip = document.querySelector('[role=tooltip]');
            const bounds = tooltip.getBoundingClientRect();
            if (tooltip.textContent.trim() !== button.textContent.trim() || bounds.left < 0 || bounds.right > innerWidth)
                throw new Error('Truncated filter did not expose its full label within the window');
            return true;
        })()`
        );
        await browser("press", "Escape");
        await browser("wait", "--fn", "!document.querySelector('[role=tooltip]')");
        await browser("click", ".filter [role=radio]:first-of-type");
        await browser("wait", ".filter [role=radio]:first-of-type[aria-checked=true]");
    }
    await openSurface(browser, "?surface=launcher");
    await browser("set", "viewport", "920", "680");
    await browser("wait", "input[aria-label='Search for apps and commands']");
}

/**
 * Verify virtualized list scrollbars, overflow gutter symmetry, and narrowing back to zero-overflow reuse.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyScrollLayout(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=launcher&state=scroll-layout");
    await browser("set", "viewport", "460", "360");
    await browser("wait", ".root-viewport [role=option]");
    await browser("hover", ".root-viewport [role=option][aria-selected=true]");
    await browser(
        "eval",
        `(() => {
        const viewport = document.querySelector('.root-viewport');
        const area = viewport.closest('.scroll-area');
        const track = area.querySelector(':scope > .scroll-track');
        const row = viewport.querySelector('[role=option][aria-selected=true]');
        const edge = track.getBoundingClientRect().left;
        if (viewport.scrollHeight <= viewport.clientHeight) throw new Error('Root scrollbar fixture does not overflow');
        if (row.getBoundingClientRect().right > edge - 3) throw new Error('Root selection overlaps scrollbar: ' + JSON.stringify({row:row.getBoundingClientRect().toJSON(), track:track.getBoundingClientRect().toJSON()}));
        window.scrollLayout = {viewport, row, width:row.getBoundingClientRect().width};
        return true;
    })()`
    );
    await verifyScrollGutters(browser);
    await verifyListLayout(browser, ".root-viewport");
    await browser("screenshot", join(output, "root-scrollbar-gutter.png"));
    await browser("hover", ".collection-header input");
    await browser(
        "wait",
        "--fn",
        "getComputedStyle(document.querySelector('.root-viewport').closest('.scroll-area').querySelector('.scroll-track')).opacity === '0'"
    );
    await browser(
        "eval",
        `(() => {
        const state = window.scrollLayout;
        if (state.row.getBoundingClientRect().width !== state.width) throw new Error('Scrollbar visibility moved content');
        state.viewport.scrollTop = 100;
        return true;
    })()`
    );
    await browser("wait", ".scroll-area[data-revealed]");
    await browser("drag", ".results .scroll-thumb", ".results .scroll-track");
    await browser(
        "eval",
        `(() => {
        const state = window.scrollLayout;
        if (state.viewport.scrollTop <= 100) throw new Error('Dragging the reserved scrollbar did not scroll');
        if (!document.activeElement.matches('.collection-header input')) throw new Error('Scrollbar drag stole search focus');
        return true;
    })()`
    );
    await browser("fill", ".collection-header input", "Application 29");
    await browser("wait", "--fn", "document.querySelectorAll('.root-viewport [role=option]').length === 1");
    await browser(
        "eval",
        `(() => {
        const state = window.scrollLayout;
        if (document.querySelector('.root-viewport') !== state.viewport || state.viewport.scrollHeight > state.viewport.clientHeight)
            throw new Error('Short results did not reuse the viewport without overflow');
        if (document.querySelector('.root-viewport [role=option]').getBoundingClientRect().width !== state.width)
            throw new Error('Overflow removal changed result width');
        return true;
    })()`
    );
    await verifyScrollGutters(browser);
    await openSurface(browser, "?surface=launcher");
    await browser("set", "viewport", "920", "680");
    await browser("wait", "input[aria-label='Search for apps and commands']");
}

/**
 * Verify external-action keyboard shortcuts, context-menu hints, confirmation, and view isolation.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyActionShortcuts(browser: BrowserCommand, output: string): Promise<void>
{
    const search = "input[aria-label='Search for apps and commands']";
    for (const platform of ["macos", "windows"])
    {
        await openSurface(browser, `?surface=launcher&state=shortcuts&platform=${platform}`, search);
        await browser("fill", search, "long application");
        await browser("wait", "[role=option][aria-selected=true]");
        await browser(
            "eval",
            `(() => {
            window.shortcutEvent = { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true,
                ${platform === "macos" ? "metaKey" : "ctrlKey"}: true };
            const input = document.querySelector('[role=combobox]');
            for (const patch of [{repeat:true}, {isComposing:true}, {keyCode:229}, {altKey:true},
                {metaKey:${platform !== "macos"}, ctrlKey:${platform !== "windows"}}]) {
                input.dispatchEvent(new KeyboardEvent('keydown', {...window.shortcutEvent, ...patch}));
            }
            if (document.documentElement.dataset.shortcutInvocations) throw new Error('Unrelated or repeated key invoked an action');
            document.documentElement.dataset.shortcutPaused = 'true';
            for (let i = 0; i < 3; i++) input.dispatchEvent(new KeyboardEvent('keydown', window.shortcutEvent));
            if (document.documentElement.dataset.shortcutInvocations !== '1') throw new Error('Repeated input was not bounded');
            document.documentElement.dataset.shortcutPaused = 'false';
        })()`
        );
        await browser("wait", "--fn", "document.querySelector('.results').getAttribute('aria-busy') === 'false'");
        await browser(
            "eval",
            `(() => {
            const request = JSON.parse(document.documentElement.dataset.shortcutRequest);
            if (request.extensionId !== 'external.shortcuts' || request.actionId !== 'custom.location'
                || request.invocation !== 'explicit') throw new Error('Host did not forward the declared external action');
            if (document.querySelector('[role=menu]')) throw new Error('Shortcut flashed a menu');
        })()`
        );
        await _dispatchActionShortcut(browser, { key: "K", code: "KeyK", keyCode: 75, shiftKey: true });
        await browser(
            "wait",
            "--fn",
            "JSON.parse(document.documentElement.dataset.shortcutRequest).actionId === 'custom.inspect'"
        );
        await _dispatchActionShortcut(browser, { key: "9", code: "Digit9", keyCode: 57 });
        await browser(
            "eval",
            "if (document.documentElement.dataset.shortcutInvocations !== '2') throw new Error('Disabled action was invoked');"
        );
        await browser("hover", "[role=option][aria-selected=true]");
        await browser("mouse", "down", "right");
        await browser("mouse", "up", "right");
        await browser("wait", "[role=menuitem]");
        await browser("wait", "--fn", "getComputedStyle(document.querySelector('[role=menu]')).opacity === '1'");
        await browser(
            "eval",
            `(() => {
            const menu = document.querySelector('[role=menu]');
            const inspect = [...menu.querySelectorAll('[role=menuitem]')].find(item => item.textContent.includes('Inspect'));
            if (inspect?.querySelector('.shortcut-keys kbd:last-child')?.textContent.trim() !== 'T') {
                throw new Error('Physical shortcut label did not use the native layout');
            }
            for (const label of menu.querySelectorAll('kbd .key-label')) {
                if (label.getBoundingClientRect().height > parseFloat(getComputedStyle(label).lineHeight) + 1) throw new Error('Shortcut key wrapped');
            }
            if (menu.scrollWidth > menu.clientWidth) throw new Error('Shortcut menu overflowed');
            if (!menu.textContent.includes('${
                platform === "macos" ? "⌘" : "Ctrl"
            }') || !menu.querySelector('kbd svg')) throw new Error('Menu omitted shortcut hints');
        })()`
        );
        await browser("screenshot", join(output, `action-shortcuts-${platform}.png`));
        await browser("press", "Escape");
        await browser("wait", "--fn", "!document.querySelector('[role=menu]')");
        await _dispatchActionShortcut(browser, { shiftKey: true });
        await browser("wait", "[role=alertdialog]");
        await browser("press", "Escape");
        await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
        await browser(
            "eval",
            "if (document.documentElement.dataset.shortcutInvocations !== '2') throw new Error('Cancelled action was invoked');"
        );
        await _dispatchActionShortcut(browser, { shiftKey: true });
        await browser("wait", "[role=alertdialog]");
        await browser("find", "role", "button", "click", "--name", "Confirm action", "--exact");
        await browser(
            "wait",
            "--fn",
            "JSON.parse(document.documentElement.dataset.shortcutRequest).invocation === 'confirmed'"
        );
        await browser("fill", search, "Clipboard");
        await browser("wait", "--text", "Clipboard History");
        await _dispatchActionShortcut(browser);
        await browser(
            "eval",
            "if (document.documentElement.dataset.shortcutInvocations !== '3' || !document.querySelector('.launcher')) throw new Error('Item without a binding reacted');"
        );
        await browser("press", "Enter");
        await browser("wait", "--text", "Code preview");
        await browser(
            "eval",
            `(() => {
                document.activeElement.dispatchEvent(new KeyboardEvent('keydown', window.shortcutEvent));
                if (document.documentElement.dataset.shortcutInvocations !== '3') throw new Error('Root shortcut leaked into extension view');
            })()`
        );
        await browser("press", "Escape");
        await browser("wait", search);
        await browser("fill", search, "long application");
        await browser("wait", "[role=option][aria-selected=true]");
        await browser("eval", "document.documentElement.dataset.shortcutFailure = 'true'");
        await _dispatchActionShortcut(browser);
        await browser("wait", ".operation-failure");
        await browser(
            "eval",
            "if (document.querySelector('[role=combobox]').value !== 'long application') throw new Error('Action failure discarded query');"
        );
    }
}

async function _dispatchActionShortcut(
    browser: BrowserCommand,
    changes: { code?: string; key?: string; keyCode?: number; shiftKey?: boolean; } = {}
): Promise<void>
{
    await browser(
        "eval",
        `document.activeElement.dispatchEvent(new KeyboardEvent('keydown', {
            ...window.shortcutEvent, ...${JSON.stringify(changes)}
        }))`
    );
}
