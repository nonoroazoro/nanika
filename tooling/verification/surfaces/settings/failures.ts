import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Only Get started commits a shortcut or an explicit tray-only choice.
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyShortcutSetup(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=onboarding&state=shortcut-setup", "#shortcut-heading");
    await browser("screenshot", join(output, "onboarding-shortcut-setup.png"));
    await browser("find", "role", "button", "click", "--name", "Open launcher shortcut", "--exact");
    await browser("wait", "--text", "Press a new shortcut…");
    await browser("press", "Escape");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('#shortcut-heading') && !document.documentElement.dataset.hostShortcutWrite"
    );
    await browser("press", "Escape");
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('#shortcut-heading') && !document.documentElement.dataset.hostShortcutWrite"
    );
    await openSurface(browser, "?surface=onboarding&state=shortcut-setup", "#shortcut-heading");
    await browser("find", "role", "button", "click", "--name", "Get started", "--exact");
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('#shortcut-heading') && document.documentElement.dataset.hostShortcutWrite === 'Alt+Space'"
    );
    await openSurface(browser, "?surface=onboarding&state=shortcut-conflict", "#shortcut-heading");
    await browser("find", "role", "button", "click", "--name", "Get started", "--exact");
    await browser("wait", "--text", "Shortcut unavailable");
    await browser("screenshot", join(output, "onboarding-shortcut-conflict.png"));
    await browser("find", "role", "button", "click", "--name", "Open launcher shortcut", "--exact");
    await browser("wait", "--text", "Press a new shortcut…");
    await browser("wait", "--text", "Press Esc to cancel.");
    await browser("press", "Control+k");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.setup .recorder').innerText.includes('K') && !document.documentElement.dataset.hostShortcutWrite"
    );
    await browser("find", "role", "button", "click", "--name", "Get started", "--exact");
    await browser("wait", "--fn", "document.documentElement.dataset.hostShortcutWrite === 'Ctrl+KeyK'");
    await openSurface(browser, "?surface=onboarding&state=shortcut-setup&locale=zh-Hans", "#shortcut-heading");
    await browser(
        "eval",
        `(() => {
        const nodes = [...document.querySelectorAll(".setup .recorder button, .shortcut-toggle, .shortcut-toggle svg, .setup footer button")];
        if (nodes.length !== 4) throw new Error("Unexpected setup controls");
        const bounds = () => JSON.stringify(nodes.map(node => node.getBoundingClientRect()));
        const initial = bounds();
        window.setupStable = true;
        const measure = () => {
            if (bounds() !== initial) window.setupStable = false;
            if (nodes[0].isConnected) window.setupFrame = requestAnimationFrame(measure);
        };
        measure();
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "打开启动器的快捷键", "--exact");
    await browser("wait", "--text", "按下新的快捷键…");
    await browser("wait", "--text", "按 Esc 取消录制");
    await browser("press", "Control+Alt+Shift+ArrowRight");
    await browser("wait", "--fn", "document.querySelector('.recorder').innerText.includes('ArrowRight')");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector(".shortcut-toggle");
        if (button.title || !button.querySelector("svg")) throw new Error("Expected an icon-only clear button");
        window.shortcutGlyph = button.querySelector("svg").innerHTML;
        window.shortcutStroke = () => parseFloat(getComputedStyle(button.querySelector("path")).strokeWidth);
        window.restingStroke = window.shortcutStroke();
        window.shortcutColor = getComputedStyle(button).color;
        window.shortcutToggle = button;
        window.shortcutBounds = JSON.stringify([button.offsetTop, button.offsetLeft, button.offsetWidth, button.offsetHeight]);
    })()`
    );
    await browser("hover", ".shortcut-toggle");
    await browser("wait", "--fn", "window.shortcutStroke() > window.restingStroke");
    await browser("find", "role", "button", "click", "--name", "清空快捷键", "--exact");
    await browser("wait", "--text", "未设置快捷键");
    await browser("wait", "--text", "菜单栏中的 Nanika 图标");
    await browser(
        "wait",
        "--fn",
        "window.shortcutToggle.querySelector('svg').innerHTML !== window.shortcutGlyph && getComputedStyle(window.shortcutToggle).color !== window.shortcutColor"
    );

    await browser("hover", "#shortcut-heading");
    await browser("wait", "--fn", "window.shortcutStroke() === window.restingStroke");
    await browser("hover", ".shortcut-toggle");
    await browser("wait", "--fn", "window.shortcutStroke() > window.restingStroke");
    await browser("find", "role", "button", "click", "--name", "恢复快捷键", "--exact");
    await browser("wait", "--fn", "document.querySelector('.recorder').innerText.includes('ArrowRight')");
    await browser(
        "eval",
        `(() => {
        const button = document.querySelector(".shortcut-toggle");
        if (button !== window.shortcutToggle || window.shortcutBounds !== JSON.stringify([button.offsetTop, button.offsetLeft, button.offsetWidth, button.offsetHeight])) {
            throw new Error("Clearing the shortcut moved or replaced the morph button");
        }
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "清空快捷键", "--exact");
    await browser("wait", "--text", "未设置快捷键");
    await browser("wait", "--fn", "!document.documentElement.dataset.hostShortcutWrite");
    await browser(
        "eval",
        "cancelAnimationFrame(window.setupFrame); if (!window.setupStable) throw new Error('Setup controls moved'); true"
    );
    await browser("find", "role", "button", "click", "--name", "开始吧", "--exact");
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('#shortcut-heading') && document.documentElement.dataset.hostShortcutWrite === 'disabled'"
    );
}

/**
 * Verifies localized resource read failure banners and retry behavior.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyResourceFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=resource-error");
    await browser("wait", "--text", "正在加载翻译");
    await browser(
        "eval",
        `(() => {
        const error = document.querySelector('.empty-state[role=alert]');
        if (!error.textContent.includes('Original Settings resource <diagnostic>')) throw new Error('Settings resource diagnostic was lost');
        window.settingsResourceFailure = error;
        window.settingsResourceReads = document.documentElement.dataset.hostResources;
        window.settingsMetadataReads = document.documentElement.dataset.hostSettingsRead;
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-initial-resource-error-chinese.png"));
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser("wait", "--text", "Translations are still loading.");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.empty-state[role=alert]') !== window.settingsResourceFailure) throw new Error('Language replaced initial Settings failure');
        if (document.documentElement.dataset.hostResources !== window.settingsResourceReads || document.documentElement.dataset.hostSettingsRead !== window.settingsMetadataReads) throw new Error('Language retried Settings initialization');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "Try again", "--exact");
    await browser("wait", "input[aria-label='Maximum entries']");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.hostSettingsRead !== '2' || document.documentElement.lang !== 'en') throw new Error('Explicit retry lost the latest locale or repeated initialization');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
}

/**
 * Verifies theme, language, and shortcut preference failure recovery.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyPreferenceFailures(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=settings&state=preference-errors",
        "input[aria-label='Maximum entries']"
    );
    await browser("find", "role", "button", "click", "--name", "Add folder", "--exact");
    await browser("wait", "--text", "Selected folder unavailable.");
    await browser(
        "eval",
        `(() => {
        window.failedDirectory = document.querySelector('.directories [role=alert]');
        window.directoryPickCount = document.documentElement.dataset.hostDirectoryPick;
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "所选文件夹不可用");
    await browser(
        "eval",
        `(() => {
        const error = document.querySelector('.directories [role=alert]');
        if (error !== window.failedDirectory || !error.textContent.includes('Original folder <diagnostic>')) throw new Error('Folder failure lost its diagnostic or element');
        if (document.documentElement.dataset.hostDirectoryPick !== window.directoryPickCount) throw new Error('Language reopened folder picker');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-directory-error-chinese.png"));
    await browser("find", "role", "button", "click", "--name", "添加文件夹", "--exact");
    await browser("wait", "--text", "/Example/Added folder");
    await browser("find", "role", "button", "click", "--name", "通用", "--exact");
    await browser("hover", '[id="settings/general/field/launcherShortcut"] button.setting-error-trigger');
    await browser("wait", "--text", "此快捷键不可用，可能已被其他应用占用");
    await browser("find", "role", "button", "click", "--name", "打开启动器的快捷键", "--exact");
    await browser("wait", "--text", "无法切换快捷键录制状态");
    await browser(
        "eval",
        `(() => {
        window.failedRecorder = document.activeElement;
        window.recordingCalls = document.documentElement.dataset.hostRecording;
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser("wait", "--text", "Could not update shortcut recording. Try again.");
    await browser(
        "eval",
        `(() => {
        const recorder = document.querySelector('button[aria-label="Open launcher shortcut"]');
        if (recorder !== window.failedRecorder || document.activeElement !== recorder || recorder.getAttribute('aria-pressed') !== 'false') throw new Error('Recorder failure lost focus or state');
        if (!document.querySelector('#shortcut-help').textContent.includes('Original recording <diagnostic>')) throw new Error('Recorder lost diagnostic');
        if (document.documentElement.dataset.hostRecording !== window.recordingCalls) throw new Error('Language retried recording');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "Open launcher shortcut", "--exact");
    await browser("wait", "--text", "Press a new shortcut…");
    await browser("press", "Control+k");
    await browser("wait", "--text", "Original confirmation <diagnostic>");
    await browser(
        "eval",
        `(() => {
        window.preferenceError = document.querySelector('[id="settings/general/field/launcherShortcut"] .setting-error-indicator');
        window.preferenceRecorder = document.querySelector('button[aria-label="Open launcher shortcut"]');
        window.preferenceDraft = window.preferenceRecorder.textContent;
        window.preferenceRecordingCalls = document.documentElement.dataset.hostRecording;
        if (document.querySelector('.toast') || document.querySelector('.settings-banner')) throw new Error('Unexpected floating toast or banner for field error');
        if (!window.preferenceDraft.includes('K')) throw new Error('Missing unconfirmed shortcut draft');
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "原来的快捷键可能仍然有效");
    await browser(
        "eval",
        `(() => {
        const error = document.querySelector('[id="settings/general/field/launcherShortcut"] .setting-error-indicator');
        const recorder = document.querySelector('button[aria-label="打开启动器的快捷键"]');
        if (error !== window.preferenceError || recorder !== window.preferenceRecorder || recorder.textContent !== window.preferenceDraft) throw new Error('Language replaced transaction failure or draft');
        for (const stage of ['release', 'rollback', 'cleanup', 'confirmation']) if (!error.textContent.includes('Original ' + stage + ' <diagnostic>')) throw new Error('Missing recovery cause: ' + stage);
        if (document.documentElement.dataset.hostShortcutWrite !== '1' || document.documentElement.dataset.hostRecording !== window.preferenceRecordingCalls) throw new Error('Language repeated shortcut work');
        return true;
    })()`
    );
    await browser("set", "viewport", "700", "500");
    await browser("screenshot", join(output, "settings-preferences-recovery-chinese.png"));
    await browser("hover", '[id="settings/general/field/launcherShortcut"] button.setting-error-trigger');
    await browser("wait", ".setting-tooltip.is-error");
    await browser(
        "eval",
        `(() => {
        const tip = document.querySelector('.setting-tooltip.is-error');
        if (!tip || !tip.textContent?.includes('原来的快捷键可能仍然有效')) throw new Error('Expected error tooltip text on hover');
        const box = tip.getBoundingClientRect();
        if (box.right > innerWidth || box.left < 0) throw new Error('Error tooltip clipped horizontally');
        const detail = document.querySelector('[id="settings/general/field/launcherShortcut"] .setting-error-indicator');
        if (!detail || detail.getBoundingClientRect().width > innerWidth) throw new Error('Inline recovery diagnostics overflowed container');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-preferences-recovery-detail-chinese.png"));
    await browser("find", "role", "button", "click", "--name", "打开启动器的快捷键", "--exact");
    await browser("wait", "--text", "按下新的快捷键…");
    await browser("press", "Control+k");
    await browser("wait", "--fn", "document.documentElement.dataset.hostShortcutWrite === '2'");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.setting-error-indicator') || document.querySelector('.toast')) throw new Error('Explicit shortcut retry did not recover cleanly');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("set", "viewport", "920", "680");
}

/**
 * Verifies action invocation failures surface inline without locking navigation.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyInvocationFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=settings&state=invocation-error",
        "input[aria-label='Maximum entries']"
    );
    await browser("find", "role", "button", "click", "--name", "Clear", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("find", "role", "button", "click", "--name", "Clear history", "--exact");
    await browser("wait", "--fn", "document.documentElement.dataset.actionAttempts === '1'");
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "input[aria-label='最多保留条数']");
    await browser("eval", "window.finishInvocationFailure(); true");
    await browser("wait", "--text", "无法清空剪贴板历史");
    await browser(
        "eval",
        `(() => {
        window.retainedActionBanner = document.querySelector('.settings-banner');
        window.retainedActionReads = document.documentElement.dataset.localizationReads;
        document.querySelector('.settings-banner button').focus();
        window.retainedActionFocus = document.activeElement;
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser("wait", "--text", "Could not clear clipboard history.");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.settings-banner') !== window.retainedActionBanner || document.activeElement !== window.retainedActionFocus) throw new Error('Language replaced action banner or focus');
        if (document.querySelector('.toast')) throw new Error('Unexpected floating toast');
        if (!window.retainedActionBanner.textContent.includes('EACCES: /Example/历史.db')) throw new Error('Action diagnostic lost');
        if (document.documentElement.dataset.localizationReads !== window.retainedActionReads || document.documentElement.dataset.actionAttempts !== '1') throw new Error('Error translation resubmitted action or fetched resources');
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "无法清空剪贴板历史");
    await browser("screenshot", join(output, "settings-action-error-chinese.png"));
    await browser("find", "role", "button", "click", "--name", "关闭通知", "--exact");
    await browser("find", "role", "button", "click", "--name", "清空", "--exact");
    await browser("wait", "[role=alertdialog]");
    await browser("find", "role", "button", "click", "--name", "清空历史记录", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.documentElement.dataset.actionAttempts === '2' && document.documentElement.dataset.confirmed === 'true'"
    );
    await browser(
        "eval",
        "if (document.querySelector('.settings-banner') || document.querySelector('.toast')) throw new Error('Retry left a failure notification'); true"
    );
}

/**
 * Verifies configuration save failure preservation and retry behavior.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyConfigurationFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=progress", "[role=progressbar]");
    await browser(
        "eval",
        `window.pendingConfiguration = {
        field: document.querySelector('[aria-label="User applications"]'),
        bar: document.querySelector('[role=progressbar]'),
        writes: document.documentElement.dataset.settingsWrites
    }; window.changeSettingsLanguage('zh-Hans')`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=progressbar]')?.getAttribute('aria-label').includes('正在扫描应用…')"
    );
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=progressbar]')?.getAttribute('aria-label').includes('Scanning for applications…')"
    );
    await browser(
        "eval",
        `(() => {
        const kept = window.pendingConfiguration;
        if (document.querySelector('[role=progressbar]') !== kept.bar || document.querySelector('[aria-label="User applications"]') !== kept.field
            || !kept.field.closest('fieldset').disabled || document.documentElement.dataset.settingsWrites !== kept.writes) throw new Error('Locale changed pending configuration ownership');
        return true;
    })()`
    );
    await browser(
        "eval",
        "window.finishSettingsProgress('applicationFailure')"
    );
    await browser("wait", "--text", "Your change was saved but didn’t take effect.");
    await browser("wait", "--text", "Could not apply application settings.");
    await browser("wait", "--fn", "!document.querySelector('[role=progressbar]')");
    await browser(
        "eval",
        `(() => {
        const field = document.querySelector('[aria-label="User applications"]');
        window.retainedFailure = { error: field.closest('.property').querySelector('.setting-error-indicator'),
            field,
            reads: document.documentElement.dataset.localizationReads, writes: document.documentElement.dataset.settingsWrites };
        if (document.querySelector('.toast') || document.querySelector('.settings-banner')) throw new Error('Field failure rendered a toast or banner');
        field.focus();
        window.retainedFailure.focus = document.activeElement;
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "更改已保存，但未生效。");
    await browser("wait", "--text", "无法更新应用设置。");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedFailure;
        const field = document.querySelector('[aria-label="用户应用"]');
        const error = field.closest('.property').querySelector('.setting-error-indicator');
        if (error !== kept.error || !error.textContent.includes('device permission denied <original>')) throw new Error('Locale replaced the error or diagnostic detail');
        if (field !== kept.field || field.closest('fieldset').disabled || field.getAttribute('aria-checked') !== 'false') throw new Error('Locale changed terminal configuration state');
        if (document.activeElement !== kept.focus) throw new Error('Error translation lost focus');
        if (document.documentElement.dataset.localizationReads !== kept.reads) throw new Error('Error translation fetched extension resources');
        if (document.documentElement.dataset.settingsWrites !== kept.writes) throw new Error('Error translation repeated configuration application');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-error-chinese.png"));
    await browser("find", "role", "switch", "click", "--name", "用户应用", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[aria-label=用户应用]')?.getAttribute('aria-checked') === 'true'"
    );
    await browser(
        "eval",
        `(() => {
        const field = document.querySelector('[aria-label="用户应用"]');
        if (field !== window.retainedFailure.field || field.closest('fieldset').disabled || field.closest('.property').querySelector('.setting-error-indicator') || document.querySelector('.toast')
            || document.documentElement.dataset.settingsWrites !== '1') throw new Error('Explicit edit did not recover exactly once');
        return true;
    })()`
    );
}

/**
 * Verifies host-owned failure paths across extension settings actions.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyHostFailures(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=host-errors&platform=windows");
    await browser("wait", "--text", "Original window update <diagnostic>");
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("wait", "--text", "Original startup read <diagnostic>");
    await browser(
        "eval",
        `(() => {
        window.hostFailureStartup = document.querySelector('[role=switch][aria-label="Launch at login"]');
        window.hostFailureRead = document.querySelector('.startup-error');
        window.hostFailureInitialReads = document.documentElement.dataset.hostStartupRead;
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "无法读取「登录时启动」的状态");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.startup-error') !== window.hostFailureRead || !window.hostFailureRead.textContent.includes('Original startup read <diagnostic>')) throw new Error('Startup read error lost identity or diagnostics');
        if (document.documentElement.dataset.hostStartupRead !== window.hostFailureInitialReads || document.documentElement.dataset.hostReady !== '1') throw new Error('Language retried a host operation');
        return true;
    })()`
    );
    await browser("set", "viewport", "700", "500");
    await browser("scrollintoview", ".startup-error");
    await browser("screenshot", join(output, "settings-host-read-errors-chinese.png"));
    await browser("click", ".window-error button");
    await browser("wait", "button[aria-label='关闭设置']");
    await browser("eval", "window.setStartupReadFailure(false); true");
    await browser("scrollintoview", ".startup-error + button");
    await browser(
        "wait",
        "--fn",
        "(() => { const button = document.querySelector('.startup-error + button'); const box = button.getBoundingClientRect(); return box.top >= 0 && box.bottom <= innerHeight && document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)?.closest('button') === button; })()"
    );
    await browser("click", ".startup-error + button");
    await browser("wait", "--fn", "!document.querySelector('.startup-error')");
    await browser("find", "role", "switch", "click", "--name", "登录时启动", "--exact");
    await browser("wait", "--text", "Original startup write <diagnostic>");
    await browser("wait", "--text", "Original startup read <diagnostic>");
    await browser(
        "eval",
        `(() => {
        window.hostFailureWrite = document.querySelector('[id="settings/general/field/launchAtLogin"] .setting-error-indicator');
        window.hostFailureRead = document.querySelector('.startup-error');
        window.hostFailureWriteReads = document.documentElement.dataset.hostStartupRead;
        if (document.querySelector('.toast') || !window.hostFailureWrite) throw new Error('Expected inline field error on startup row without toast');
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser("wait", "--text", "Could not confirm launch-at-login change");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('[role=switch][aria-label="Launch at login"]');
        if (input !== window.hostFailureStartup || input.getAttribute('aria-checked') !== 'true') throw new Error('Unknown startup outcome lost the draft');
        if (document.querySelector('[id="settings/general/field/launchAtLogin"] .setting-error-indicator') !== window.hostFailureWrite || document.querySelector('.startup-error') !== window.hostFailureRead) throw new Error('Language replaced either startup failure');
        if (document.documentElement.dataset.hostStartupRead !== window.hostFailureWriteReads || document.documentElement.dataset.hostStartupWrite !== '1') throw new Error('Language retried startup work');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-startup-errors.png"));
    await browser("eval", "window.setStartupReadFailure(false); true");
    await browser("scrollintoview", ".startup-error + button");
    await browser(
        "wait",
        "--fn",
        "(() => { const button = document.querySelector('.startup-error + button'); const box = button.getBoundingClientRect(); return box.top >= 0 && box.bottom <= innerHeight && document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)?.closest('button') === button; })()"
    );
    await browser("click", ".startup-error + button");
    await browser("wait", "--fn", "!document.querySelector('.startup-error')");
    await browser("eval", "window.hostFailureRecoveredReads = document.documentElement.dataset.hostStartupRead; true");
    await browser("find", "role", "button", "click", "--name", "Close Settings", "--exact");
    await browser("wait", "--text", "Could not hide window.");
    await browser("fill", "input[aria-label='Search settings']", "clip");
    await browser("wait", "--text", "Could not search settings.");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Search settings"]');
        input.focus(); input.setSelectionRange(1, 3);
        window.hostFailureSearch = input;
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "无法搜索设置");
    await browser(
        "eval",
        `(() => {
        const input = window.hostFailureSearch;
        if (document.activeElement !== input || input.value !== 'clip' || input.selectionStart !== 1 || input.selectionEnd !== 3) throw new Error('Settings failure lost search input state');
        if (!document.querySelector('.window-error').textContent.includes('无法隐藏窗口') || !document.querySelector('.window-error').textContent.includes('Original close <diagnostic>')) throw new Error('Window failure lost translated explanation or diagnostics');
        if (document.documentElement.dataset.hostSearch !== '1' || document.documentElement.dataset.hostWindow !== '1' || document.documentElement.dataset.hostStartupRead !== window.hostFailureRecoveredReads) throw new Error('Language reran a failed host operation');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-window-search-errors-chinese.png"));
    await browser("click", "nav .search-message + button");
    await browser("wait", "--fn", "!document.querySelector('nav .search-message[role=alert]')");
    await browser("set", "viewport", "920", "680");
}
