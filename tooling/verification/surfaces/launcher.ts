import { join } from "node:path";

import {
    verifyConfirmationExit,
    verifyConfirmationInterruption,
    verifyConfirmationSkipOption
} from "./launcher/confirmation.ts";
import {
    verifyConfigurationFailure,
    verifyInvocationFailure,
    verifyQueryFailure,
    verifyStartupDiagnosticFailure,
    verifyStartupFailure,
    verifyTextReadFailure,
    verifyViewFailure
} from "./launcher/errors.ts";
import {
    verifyActionShortcuts,
    verifyIsolatedTitle,
    verifyLocalizedFiles,
    verifyLocalizedList,
    verifyLongLabels,
    verifyScrollLayout
} from "./launcher/layout.ts";
import { verifyScrollGutters } from "../scroll-area.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercises the real launcher surface with deterministic bridge fixtures.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyLauncher(browser: BrowserCommand, output: string): Promise<void>
{
    await verifyScrollLayout(browser, output);
    await verifyLongLabels(browser, output);
    const search = "input[aria-label='Search for apps and commands']";
    await browser("fill", search, "Empty");
    await browser("wait", "[role=option][aria-selected=true]");
    await browser("eval", "window.setCatalogWarning(true)");
    await browser("wait", "--text", "Could not refresh the app list.");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector("input[aria-label='Search for apps and commands']");
        input.setSelectionRange(1, 4);
        window.retainedRootInput = input;
        window.retainedRootRow = document.querySelector('[role=option][aria-selected=true]');
        window.retainedQueryCount = document.documentElement.dataset.queryCount;
        window.retainedResourceReads = document.documentElement.dataset.localizationReads;
        window.retainedWarning = document.querySelector('.warning[role=status]');
        window.retainedWarning.scrollTop = 80;
        window.retainedWarningDetail = window.retainedWarning.textContent.split('EACCES:')[1];
        window.retainedRootScroll = document.querySelector('.root-viewport').scrollTop;
        if (window.retainedRootRow.querySelector('mark')?.textContent !== 'Empty') throw new Error('English title match was not highlighted');
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "--text", "清倒废纸篓");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector("input[aria-label='搜索应用和命令']");
        const row = document.querySelector('[role=option][aria-selected=true]');
        if (input?.placeholder !== '搜索应用和命令' || !document.querySelector('main[aria-label="Nanika 启动器"]')) throw new Error('Launcher accessibility labels did not translate');
        if (input !== window.retainedRootInput || document.activeElement !== input || input.value !== 'Empty' || input.selectionStart !== 1 || input.selectionEnd !== 4) throw new Error('Language change reset root input state');
        if (row !== window.retainedRootRow || row.querySelector('.collection-title').textContent !== '清倒废纸篓' || row.querySelector('.subtitle').textContent !== '系统') throw new Error('Root candidate translation lost row identity');
        if (row.querySelector('mark')) throw new Error('English alias offsets were applied to Chinese title');
        if (document.documentElement.dataset.queryCount !== window.retainedQueryCount || document.documentElement.dataset.localizationReads !== window.retainedResourceReads) throw new Error('Warm root language change queried or loaded resources');
        const warning = document.querySelector('.warning[role=status]');
        if (warning !== window.retainedWarning || !warning.textContent.includes('无法刷新应用列表。') || !warning.textContent.includes('系统服务不可用')) throw new Error('Retained catalog warning did not translate');
        if (warning.textContent.split('EACCES:')[1] !== window.retainedWarningDetail) throw new Error('Translation changed original diagnostic');
        if (warning.scrollTop !== 80) throw new Error('Translation changed diagnostic scroll to ' + warning.scrollTop);
        if (warning.getBoundingClientRect().height > innerHeight * .25 + 1 || warning.scrollHeight <= warning.clientHeight || row.getBoundingClientRect().bottom > innerHeight) throw new Error('Catalog diagnostic displaced usable results');
        if (document.querySelector('.root-viewport').scrollTop !== window.retainedRootScroll) throw new Error('Warning translation reset scroll');
        warning.scrollTop = 0;
        return true;
    })()`
    );
    await browser("screenshot", join(output, "root-candidate-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "--text", "Empty Trash");
    await browser("wait", "--text", "Could not refresh the app list.");
    await browser("eval", "window.setCatalogWarning(false)");
    await browser(
        "eval",
        `(async () => {
        const search = document.querySelector("input[aria-label='Search for apps and commands']");
        for (const composition of [{ isComposing: true }, { keyCode: 229 }]) {
            const tab = new KeyboardEvent('keydown', {
                key: 'Tab', code: 'Tab', bubbles: true, cancelable: true, ...composition
            });
            search.dispatchEvent(tab);
            if (tab.defaultPrevented) throw new Error('Launcher intercepted an IME-owned Tab');
            if (document.activeElement !== search) throw new Error('IME Tab changed launcher focus');
        }
        search.dispatchEvent(new KeyboardEvent('keydown', {
            key: 'Enter', code: 'Enter', keyCode: 229, isComposing: false, bubbles: true, cancelable: true
        }));
        await new Promise(requestAnimationFrame);
        if (document.querySelector('[role=alertdialog]')) throw new Error('IME Enter invoked a search result');
        return true;
    })()`
    );
    await browser("press", "Enter");
    await browser("wait", "[role=alertdialog]");
    await browser("screenshot", join(output, "system-confirmation.png"));
    await browser(
        "eval",
        `(() => {
        window.retainedConfirmation = document.querySelector('[role=alertdialog]');
        window.retainedConfirmationFocus = document.activeElement;
        window.retainedResourceReads = document.documentElement.dataset.localizationReads;
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "--text", "清倒废纸篓？");
    await browser(
        "eval",
        `(() => {
        const dialog = document.querySelector('[role=alertdialog]');
        if (dialog !== window.retainedConfirmation || document.activeElement !== window.retainedConfirmationFocus) throw new Error('Root confirmation lost identity or focus');
        if (![...dialog.querySelectorAll('button')].some(button => button.textContent.trim() === '取消')) throw new Error('Confirmation cancel did not translate');
        if (!dialog.textContent.includes('废纸篓中的所有项目将被永久删除。此操作无法撤销。')) throw new Error('Root confirmation consequences did not translate');
        if (!dialog.textContent.includes('不再询问')) throw new Error('Root confirmation skip checkbox did not translate');
        if (![...dialog.querySelectorAll('button')].some(button => button.textContent.trim() === '清倒废纸篓')) throw new Error('Root confirmation action title did not translate');
        if (document.documentElement.dataset.localizationReads !== window.retainedResourceReads) throw new Error('Root confirmation language change fetched resources');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "system-confirmation-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "--text", "Empty Trash?");
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    for (const reduced of [false, true])
    {
        await browser("set", "media", "dark", ...(reduced ? ["reduced-motion"] : ["no-preference"]));
        await verifyConfirmationExit(browser, true, reduced);
        await verifyConfirmationExit(browser, false, reduced);
    }
    await browser("set", "media", "dark", "no-preference");
    await verifyConfirmationInterruption(browser);
    await verifyConfirmationSkipOption(browser);
    await browser("fill", search, "Clipboard");
    await browser(
        "eval",
        `(() => {
        window.retainedRootInput = document.querySelector("input[aria-label='Search for apps and commands']");
        window.failNextLocalizationRead();
        return true;
    })()`
    );
    await browser("press", "Enter");
    await browser("wait", "--text", "Translations belong to a different package.");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector("input[aria-label='Search for apps and commands']");
        if (input !== window.retainedRootInput || input.value !== 'Clipboard') throw new Error('A failed resource read discarded the last coherent UI');
        input.focus(); input.setSelectionRange(1, 4);
        window.retainedResourceFailure = document.querySelector('.operation-failure');
        window.failedResourceReadCount = document.documentElement.dataset.localizationReads;
        window.failedResourceQueryCount = document.documentElement.dataset.queryCount;
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "--text", "翻译属于其他扩展包");
    await browser(
        "eval",
        `(() => {
        const error = document.querySelector('.operation-failure');
        const input = window.retainedRootInput;
        if (error !== window.retainedResourceFailure || !error.textContent.includes('Original resource <diagnostic>')) throw new Error('Language replaced the resource failure');
        if (document.activeElement !== input || input.value !== 'Clipboard' || input.selectionStart !== 1 || input.selectionEnd !== 4) throw new Error('Resource error translation changed input');
        if (document.documentElement.dataset.localizationReads !== window.failedResourceReadCount || document.documentElement.dataset.queryCount !== window.failedResourceQueryCount) throw new Error('Language retried a resource failure');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-resource-error-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "--text", "Translations belong to a different package.");
    await browser("find", "role", "button", "click", "--name", "Try again", "--exact");
    await browser("wait", "--text", "Code preview");
    await browser("screenshot", join(output, "extension.png"));
    await browser("find", "role", "button", "click", "--name", "\u2068Clipboard History\u2069 menu", "--exact");
    await browser("wait", "[role=menu]");
    await verifyScrollGutters(browser);
    await browser("screenshot", join(output, "extension-menu.png"));
    await browser(
        "eval",
        `(() => {
        window.retainedResourceReads = document.documentElement.dataset.localizationReads;
        window.retainedExtensionMenu = document.querySelector('[role=menu]');
        window.retainedMenuFocus = document.activeElement;
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "button[aria-label='\u2068剪贴板历史\u2069菜单']");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.localizationReads !== window.retainedResourceReads) throw new Error('Warm locale change fetched resources');
        if (document.querySelector('[role=menu]') !== window.retainedExtensionMenu) throw new Error('Locale replaced the open menu');
        if (document.activeElement !== window.retainedMenuFocus) throw new Error('Locale moved menu focus');
        if (![...document.querySelectorAll('[role=menuitem]')].some(item => item.textContent.trim().startsWith('设置'))) throw new Error('Host Settings action did not translate inside the package menu');
        if (!document.querySelector('[role=menu]').textContent.includes('外观') || !document.querySelector('[role=menuitemcheckbox]').textContent.includes('语法高亮')) throw new Error('Configuration menu text did not translate');
        if (!document.querySelector('[role=menu]').textContent.includes('清空历史记录')) throw new Error('The shared action label did not translate');
        if (!document.querySelector('.extension-menu-identity').textContent.includes('剪贴板历史')) throw new Error('Package menu identity did not translate');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "extension-menu-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "button[aria-label='\u2068Clipboard History\u2069 menu']");
    await browser("find", "role", "menuitemcheckbox", "click", "--name", "Syntax highlighting", "--exact");
    await browser("wait", "--fn", "!document.querySelector('[role=menu]')");
    await browser("find", "role", "button", "click", "--name", "\u2068Clipboard History\u2069 menu", "--exact");
    await browser("wait", "[role=menuitemcheckbox][aria-checked=false]");
    await verifyConfigurationFailure(browser, output);
    await browser("find", "role", "menuitem", "click", "--name", "Settings", "--exact");
    await browser("wait", "input[aria-label='Maximum entries']");
    await browser("screenshot", join(output, "extension-settings.png"));
    await verifyLocalizedList(browser, output);
    await verifyLocalizedFiles(browser, output);
    await verifyTextReadFailure(browser, output);
    await verifyInvocationFailure(browser, output);
    await verifyInvocationFailure(browser, output, true);
    await verifyViewFailure(browser, output);
    await verifyStartupFailure(browser, output);
    await verifyStartupDiagnosticFailure(browser);
    await verifyIsolatedTitle(browser, output);
    await verifyQueryFailure(browser, output);
    await verifyActionShortcuts(browser, output);
}
