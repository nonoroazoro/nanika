import { join } from "node:path";

import { verifyChatSettings } from "./chat-settings.ts";
import { verifyCommandsSection } from "./settings/commands.ts";
import {
    verifyAboutSearch,
    verifyLanguageLayout,
    verifyLongSettingsText,
    verifyScrollLayout,
    verifyThemeControl
} from "./settings/controls.ts";
import {
    verifyConfigurationAdmission,
    verifyHostCopy,
    verifyLifecycle,
    verifyProgress,
    verifyValidation
} from "./settings/extensions.ts";
import {
    verifyConfigurationFailure,
    verifyHostFailures,
    verifyInvocationFailure,
    verifyPreferenceFailures,
    verifyResourceFailure,
    verifyShortcutSetup
} from "./settings/failures.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercises the real settings surface with deterministic bridge fixtures.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifySettings(browser: BrowserCommand, output: string): Promise<void>
{
    await verifyShortcutSetup(browser, output);
    await verifyChatSettings(browser, output);
    await verifyScrollLayout(browser, output);
    await verifyLanguageLayout(browser, output);
    await verifyThemeControl(browser, output);
    await verifyLongSettingsText(browser, output);
    await verifyLifecycle(browser, output);
    await browser(
        "eval",
        `(() => {
        const add = document.querySelector('.directory-toolbar button');
        const remove = document.querySelector('.directory-items .remove-folder');
        if (!add || !remove) throw new Error('Directory toolbar or remove button missing');
        const addRight = add.getBoundingClientRect().right;
        const removeRight = remove.getBoundingClientRect().right;
        if (Math.abs(addRight - removeRight) > 4) {
            throw new Error('Directory remove button misaligned from Add folder: ' + JSON.stringify({addRight, removeRight}));
        }
        const configHeading = document.querySelector('.configuration-group > h2');
        const actionGroup = document.querySelector('.action-group');
        const actionHeading = actionGroup?.querySelector('h2');
        if (!configHeading || !actionGroup || !actionHeading) throw new Error('Settings section headings missing');
        for (const heading of [configHeading, actionHeading]) {
            const style = getComputedStyle(heading);
            if (style.fontSize !== '12px' || style.fontWeight !== '500' || style.marginBottom !== '8px') {
                throw new Error('Section heading mismatch: ' + JSON.stringify({fontSize: style.fontSize, fontWeight: style.fontWeight, marginBottom: style.marginBottom}));
            }
        }
        if (getComputedStyle(actionGroup).marginTop !== '0px') {
            throw new Error('Action group still has extra top margin: ' + getComputedStyle(actionGroup).marginTop);
        }
        return true;
    })()`
    );
    await browser("fill", "input[aria-label='Maximum entries']", "75");
    await browser(
        "find",
        "role",
        "button",
        "click",
        "--name",
        "\u2068Maximum entries\u2069: Unlimited",
        "--exact"
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('input[aria-label=\"Maximum entries\"]').readOnly"
    );
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Maximum entries"]');
        if (input.value !== '75') throw new Error('Unlimited discarded the configured value');
        return true;
    })()`
    );
    await browser(
        "find",
        "role",
        "button",
        "click",
        "--name",
        "\u2068Maximum entries\u2069: Use limit \u206875\u2069",
        "--exact"
    );
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('input[aria-label=\"Maximum entries\"]').readOnly"
    );
    await browser("find", "role", "button", "click", "--name", "Add folder", "--exact");
    await browser("wait", "--text", "/Example/Added folder");
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser(
        "eval",
        `(() => {
        const confirm = document.activeElement;
        if (!confirm?.textContent?.includes('Clear history')) throw new Error('Confirm must own initial focus');
        const frame = confirm.closest('.button-focus-frame');
        if (!frame || getComputedStyle(frame).outlineWidth !== '1px') throw new Error('Confirm needs its thin focus frame');
        return { focused: confirm.textContent, outline: getComputedStyle(frame).outlineWidth };
    })()`
    );
    await browser("screenshot", join(output, "confirmation.png"));
    await browser(
        "eval",
        `(async () => {
        window.retainedConfirmation = document.querySelector('[role=alertdialog]');
        window.retainedConfirmationFocus = document.activeElement;
        window.retainedConfirmationReads = document.documentElement.dataset.localizationReads;
        await window.changeSettingsLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "--text", "清空所有剪贴板记录？");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('[role=alertdialog]') !== window.retainedConfirmation) throw new Error('Language replaced the confirmation');
        if (document.activeElement !== window.retainedConfirmationFocus || !document.activeElement.textContent.includes('清空历史记录')) throw new Error('Language changed confirmation focus or left an untranslated action');
        if (document.documentElement.dataset.localizationReads !== window.retainedConfirmationReads) throw new Error('Confirmation language switching fetched resources');
        if (!window.retainedConfirmation.textContent.includes('无法撤销')) throw new Error('Confirmation consequences did not translate');
        if (![...window.retainedConfirmation.querySelectorAll('button')].some(button => button.textContent.trim() === '取消')) throw new Error('Confirmation cancel did not translate');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "confirmation-chinese.png"));
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser("wait", "--text", "Clear all clipboard history?");
    await browser("hover", ".confirmation-actions .button-focus-frame button");
    await browser("mouse", "down");
    await browser(
        "wait",
        "--fn",
        "new DOMMatrix(getComputedStyle(document.querySelector('.button-focus-frame button')).transform).a < 0.99"
    );
    await browser(
        "eval",
        `(() => {
        const frame = document.querySelector('.button-focus-frame');
        if (getComputedStyle(frame).transform !== 'none') throw new Error('The focus frame must not shrink');
        if (getComputedStyle(frame).outlineWidth !== '1px') throw new Error('Pressing must preserve the focus frame');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "confirmation-pressed.png"));
    await browser("mouse", "move", "8", "8");
    await browser("mouse", "up");
    await browser(
        "eval",
        "(() => { if (document.documentElement.dataset.confirmed) throw new Error('Cancelled press confirmed the action'); return true; })()"
    );
    await browser(
        "eval",
        `(() => {
        const dialog = document.querySelector('[role=alertdialog]');
        const frozen = dialog.textContent;
        const deadline = performance.now() + 5000;
        let changed = false;
        let observed = false;
        window.confirmationLocaleExit = new Promise((resolve, reject) => {
            const sample = () => {
                try {
                    if (!dialog.isConnected) {
                        if (!observed) throw new Error('Locale change was not observed during confirmation exit');
                        resolve(true);
                        return;
                    }
                    if (dialog.hasAttribute('data-ending-style')) {
                        if (!changed) { changed = true; window.changeSettingsLanguage('zh-Hans').catch(reject); }
                        observed ||= document.documentElement.lang === 'zh-Hans';
                        if (dialog.textContent !== frozen) throw new Error('Closing confirmation changed its captured text');
                    }
                    if (performance.now() > deadline) throw new Error('Confirmation exit did not finish');
                    requestAnimationFrame(sample);
                } catch (error) { reject(error); }
            };
            requestAnimationFrame(sample);
        });
        return true;
    })()`
    );
    await browser("press", "Escape");
    await browser("eval", "window.confirmationLocaleExit");
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser(
        "eval",
        "(() => { if (document.activeElement?.textContent?.trim() !== 'Clear') throw new Error('Dialog did not restore trigger focus'); return true; })()"
    );
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("mouse", "move", "8", "8");
    await browser("mouse", "down");
    await browser("mouse", "up");
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("press", "Enter");
    await browser("wait", "--fn", "document.documentElement.dataset.confirmed === 'true'");
    await browser("fill", ".sidebar input", "clip");
    await browser("screenshot", join(output, "search-results.png"));
    await browser("set", "media", "dark", "reduced-motion");
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("hover", ".confirmation-actions .button-focus-frame button");
    await browser("mouse", "down");
    await browser(
        "eval",
        `(() => {
        if (!matchMedia('(prefers-reduced-motion: reduce)').matches) throw new Error('Reduced motion is not active');
        for (const element of document.querySelectorAll('.confirmation-dialog, .button-focus-frame button')) {
            if (getComputedStyle(element).transform !== 'none') throw new Error('Reduced motion still changes geometry');
        }
        return true;
    })()`
    );
    await browser("mouse", "move", "8", "8");
    await browser("mouse", "up");
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('[role=alertdialog]')");
    await browser("set", "media", "dark", "no-preference");
    await browser("set", "viewport", "700", "500");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Settings overflows its minimum window width');
        const content = document.querySelector('[aria-label="Settings content"]');
        if (!content || content.getBoundingClientRect().right > innerWidth) throw new Error('Settings content extends outside the window');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-minimum-size.png"));
    await browser("fill", ".sidebar input", "");
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("wait", "[role=combobox][aria-label='Language']");
    await browser(
        "eval",
        `(() => {
        window.languageControl = document.querySelector('[role=combobox][aria-label="Language"]');
        window.generalHeading = document.querySelector('.general-page h1');
        return true;
    })()`
    );
    await browser("find", "role", "combobox", "click", "--name", "Language", "--exact");
    await browser("find", "role", "option", "click", "--name", "简体中文", "--exact");
    await browser("wait", "--fn", "document.documentElement.lang === 'zh-Hans'");
    await browser("wait", "--fn", "!document.querySelector('[role=listbox]')");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.general-page h1') !== window.generalHeading) throw new Error('Locale remounted the page');
        if (window.generalHeading.textContent !== '通用') throw new Error('General heading was not translated');
        const search = document.querySelector('.sidebar input');
        if (search.getAttribute('aria-label') !== '搜索设置' || search.placeholder !== '搜索') throw new Error('Settings search labels did not translate');
        const control = document.querySelector('[role=combobox][aria-label="语言"]');
        if (control !== window.languageControl) throw new Error('Locale recreated the control');
        if (document.activeElement !== control) throw new Error('Language selection lost focus');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chinese settings overflow');
        if (![...document.querySelectorAll('.sidebar button')].some(button => button.textContent.trim() === '剪贴板历史')) {
            throw new Error('The package name did not translate with the host');
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-chinese-minimum-size.png"));
    await verifyAboutSearch(browser, output);
    await browser("find", "role", "button", "click", "--name", "剪贴板历史", "--exact");
    await browser("wait", "--fn", "document.querySelector('.extension-heading h1')?.textContent === '剪贴板历史'");
    await browser("fill", ".sidebar input", "clip");
    await browser("wait", ".result-group");
    await browser(
        "eval",
        `(() => {
        if (!document.querySelector('.result-group h2').textContent.includes('剪贴板历史')) throw new Error('Search lost the package resource scope');
        if (![...document.querySelectorAll('[role=switch]')].some(control => control.getAttribute('aria-label').replace(/[\\u2068\\u2069]/g, '') === '启用剪贴板历史')) throw new Error('The extension enable label was not translated');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "extension-chinese-minimum-size.png"));
    await browser("fill", "input[aria-label='最多保留条数']", "88");
    await browser(
        "eval",
        `(() => {
        window.retainedConfigInput = document.querySelector('input[aria-label="最多保留条数"]');
        window.retainedConfigGroup = window.retainedConfigInput.closest('.configuration-group');
        window.retainedResourceReads = document.documentElement.dataset.localizationReads;
        window.retainedConfigInput.setSelectionRange(1, 1);
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser("wait", "input[aria-label='Maximum entries']");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Maximum entries"]');
        if (input !== window.retainedConfigInput || input.value !== '88' || input.selectionStart !== 1) throw new Error('Locale discarded the configuration edit or caret');
        if (document.activeElement !== input || input.closest('.configuration-group') !== window.retainedConfigGroup) throw new Error('Locale remounted the field group or changed focus');
        if (document.documentElement.dataset.localizationReads !== window.retainedResourceReads) throw new Error('Locale fetched configuration resources again');
        if (document.querySelector('.sidebar input').value !== 'clip') throw new Error('Locale reset the Settings query');
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "input[aria-label='最多保留条数']");
    await browser("fill", ".sidebar input", "");
    await browser("find", "role", "button", "click", "--name", "通用", "--exact");
    await browser("find", "role", "combobox", "click", "--name", "语言", "--exact");
    await browser("find", "role", "option", "click", "--name", "English", "--exact");
    await browser("wait", "--fn", "document.documentElement.lang === 'en'");
    await browser("wait", "--fn", "!document.querySelector('[role=listbox]')");
    await browser("find", "role", "combobox", "click", "--name", "Language", "--exact");
    await browser("find", "role", "option", "click", "--name", "Follow System", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=combobox][aria-label=Language]').textContent.includes('Follow System')"
    );
    await browser("set", "viewport", "920", "680");
    await verifyProgress(browser, output);
    await verifyConfigurationFailure(browser, output);
    await verifyConfigurationAdmission(browser, output);
    await verifyValidation(browser, output);
    await verifyHostCopy(browser, output);
    await verifyInvocationFailure(browser, output);
    await verifyHostFailures(browser, output);
    await verifyPreferenceFailures(browser, output);
    await verifyResourceFailure(browser, output);
    await verifyCommandsSection(browser, output);
}
