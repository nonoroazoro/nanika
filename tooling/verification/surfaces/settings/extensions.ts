import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verifies extension action progress updates without blocking independent settings controls.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyProgress(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=progress", "[role=progressbar]");
    await browser(
        "eval",
        `(() => {
        const bar = document.querySelector('[role=progressbar]');
        if (!bar.getAttribute('aria-label').includes('Scanning application sources') || bar.getAttribute('aria-valuenow') !== '1'
            || bar.getAttribute('aria-valuemax') !== '3') throw new Error('Progress snapshot was not restored');
        window.retainedProgress = { bar, field: document.querySelector('[aria-label="User applications"]'),
            reads: document.documentElement.dataset.localizationReads };
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[role=progressbar]')?.getAttribute('aria-label').includes('正在扫描应用来源')"
    );
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedProgress;
        const bar = document.querySelector('[role=progressbar]');
        if (bar !== kept.bar || bar.getAttribute('aria-valuenow') !== '1' || bar.getAttribute('aria-valuemax') !== '3') throw new Error('Language changed progress identity or work units');
        if (!kept.field || document.querySelector('[aria-label="用户应用"]') !== kept.field || !kept.field.closest('fieldset').disabled) throw new Error('Language changed the accepted settings operation');
        if (document.documentElement.dataset.localizationReads !== kept.reads) throw new Error('Warm progress translation fetched resources');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-progress-chinese.png"));
    await browser("eval", "window.publishForeignProgress()");
    await browser("wait", "--text", "Progress resources do not belong to the operation owner.");
    await browser(
        "eval",
        `(() => {
        const bar = document.querySelector('[role=progressbar]');
        if (bar !== window.retainedProgress.bar || bar.getAttribute('aria-valuenow') !== '1'
            || !bar.getAttribute('aria-label').includes('正在扫描应用来源')) throw new Error('Invalid progress replaced the last complete presentation');
        return true;
    })()`
    );
    await browser("eval", "window.finishSettingsProgress()");
    await browser("wait", "--fn", "!document.querySelector('[role=progressbar]')");
    await browser(
        "eval",
        `(() => {
        const field = document.querySelector('[aria-label="用户应用"]');
        if (field !== window.retainedProgress.field || field.closest('fieldset').disabled || field.getAttribute('aria-checked') !== 'false') throw new Error('Completion did not preserve the accepted value');
        if (document.documentElement.dataset.progressCompleted !== 'true') throw new Error('Missing terminal delivery');
        return true;
    })()`
    );
}

/**
 * Verifies client-side and host configuration validation messages.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyValidation(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&state=validation", "input[aria-label='Sample count']");
    await browser("fill", "input[aria-label='Sample count']", "-");
    await browser("press", "Tab");
    await browser("wait", "--text", "Enter a whole number.");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Sample count"]');
        input.focus(); input.setSelectionRange(1, 1);
        window.retainedValidation = { input, error: input.closest('.property').querySelector('.setting-error-indicator'), reads: document.documentElement.dataset.localizationReads };
        if (document.querySelector('.toast') || document.querySelector('.settings-banner')) throw new Error('Unexpected floating toast for field validation');
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('input[aria-label=\"Sample count\"]').validationMessage.includes('请输入整数')"
    );
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedValidation;
        const input = document.querySelector('input[aria-label="Sample count"]');
        if (input !== kept.input || input.value !== '-' || input.selectionStart !== 1 || document.activeElement !== input) throw new Error('Locale replaced the invalid draft or caret');
        if (input.getAttribute('aria-invalid') !== 'true' || !input.validity.customError) throw new Error('Locale cleared validation state');
        if (input.closest('.property').querySelector('.setting-error-indicator') !== kept.error || !kept.error.textContent.includes('请输入整数')) throw new Error('Validation notification did not update in place');
        if (Number(document.documentElement.dataset.settingsWrites ?? 0) !== 0) throw new Error('Invalid draft entered the operation queue');
        if (document.documentElement.dataset.localizationReads !== kept.reads) throw new Error('Validation translation fetched resources');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-validation-chinese.png"));
    await browser("hover", '[id="settings/com.nanika.clipboard/field/fixture.count"] button.setting-error-trigger');
    await browser("wait", ".setting-tooltip.is-error");
    await browser(
        "eval",
        `(() => {
        const tip = document.querySelector('.setting-tooltip.is-error');
        if (!tip?.textContent?.includes('请输入整数')) throw new Error('Expected integer error tooltip on hover');
        const box = tip.getBoundingClientRect();
        if (box.right > innerWidth || box.left < 0) throw new Error('Validation tooltip clipped horizontally');
        return true;
    })()`
    );
    await browser("fill", "input[aria-label='Sample count']", "6");
    await browser("press", "Tab");
    await browser("wait", "--fn", "document.documentElement.dataset.settingsWrites === '1'");
    await browser("fill", "input[aria-label='Sample text']", "你好");
    await browser("press", "Tab");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[id=\"settings/com.nanika.clipboard/field/fixture.text\"] .setting-error-indicator')?.textContent.includes('UTF-8')"
    );
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Sample text"]');
        input.focus(); input.setSelectionRange(1, 1);
        window.retainedValidationText = input;
        return window.changeSettingsLanguage('en');
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('input[aria-label=\"Sample text\"]').validationMessage.includes('Enter at most')"
    );
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Sample text"]');
        if (input !== window.retainedValidationText || input.value !== '你好' || input.selectionStart !== 1 || document.activeElement !== input) throw new Error('Language changed the original UTF-8 draft');
        if (document.documentElement.dataset.settingsWrites !== '1') throw new Error('Oversized text entered the operation queue');
        return true;
    })()`
    );
    await browser("fill", "input[aria-label='Sample text']", "ok");
    await browser("press", "Tab");
    await browser("find", "role", "button", "click", "--name", "Show more");
    await browser("wait", "input[id='setting-fixture.options-20-count']");
    await browser("fill", "input[id='setting-fixture.options-20-count']", "0");
    await browser("find", "role", "button", "click", "--name", "Add entry", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[id=\"settings/com.nanika.clipboard/field/fixture.options\"] .setting-error-indicator')?.textContent.includes('Entry')"
    );
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[id="setting-fixture.options-20-count"]');
        input.focus(); input.setSelectionRange(1, 1);
        window.retainedArrayValidation = { input, group: document.querySelector('.array'), writes: document.documentElement.dataset.settingsWrites };
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[id=\"settings/com.nanika.clipboard/field/fixture.options\"] .setting-error-indicator')?.textContent.includes('个条目')"
    );
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedArrayValidation;
        if (document.querySelector('.array') !== kept.group || document.querySelector('input[id="setting-fixture.options-20-count"]') !== kept.input || kept.input.value !== '0') throw new Error('Locale discarded the expanded array draft');
        if (document.activeElement !== kept.input || kept.input.selectionStart !== 1) throw new Error('Locale moved nested field focus');
        const optionsError = document.querySelector('[id="settings/com.nanika.clipboard/field/fixture.options"] .setting-error-indicator');
        if (!optionsError.textContent.includes('21') || !optionsError.textContent.includes('count')) throw new Error('Nested error lost its exact field path');
        if (!kept.group.textContent.includes('添加条目') || !kept.group.textContent.includes('移除') || !kept.group.textContent.includes('包含')) throw new Error('Structured field controls did not translate');
        if (document.documentElement.dataset.settingsWrites !== kept.writes || kept.writes !== '1') throw new Error('Invalid array was saved');
        if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "settings-nested-validation-chinese.png"));
}

/**
 * Verifies host copy actions across extension settings.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyHostCopy(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=settings&platform=windows", "button[aria-label='Minimize']");
    await browser(
        "eval",
        `(async () => {
        const button = document.querySelector('.maximize-window');
        const svg = button.querySelector('svg');
        const path = svg.querySelector('path');
        const initial = path.getAttribute('d');
        const bounds = JSON.stringify(button.getBoundingClientRect().toJSON());
        const frames = new Set();
        button.click();
        for (let i = 0; i < 45; i++) {
            await new Promise(requestAnimationFrame);
            frames.add(path.getAttribute('d'));
        }
        if (button.getAttribute('aria-label') !== 'Restore' || frames.size < 3 || path.getAttribute('d') === initial) throw new Error('Caption icon did not morph to restore');
        button.click();
        await new Promise(requestAnimationFrame);
        button.click();
        await new Promise(requestAnimationFrame);
        button.click();
        for (let i = 0; i < 60; i++) await new Promise(requestAnimationFrame);
        if (button.getAttribute('aria-label') !== 'Maximize') throw new Error('Caption reversal lost latest state');
        if (JSON.stringify(button.getBoundingClientRect().toJSON()) !== bounds) throw new Error('Caption morph shifted layout');
        const style = getComputedStyle(svg);
        if (style.strokeLinecap !== 'butt' || style.strokeLinejoin !== 'miter' || svg.getBoundingClientRect().width !== 16) throw new Error('Windows caption geometry changed');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "General", "--exact");
    await browser("find", "role", "button", "click", "--name", "Open launcher shortcut", "--exact");
    await browser("wait", "--text", "Press keys…");
    await browser(
        "eval",
        `(() => {
        window.retainedRecorder = document.activeElement;
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "请按快捷键…");
    await browser(
        "eval",
        `(() => {
        const recorder = document.querySelector('button[aria-label="打开启动器的快捷键"]');
        if (recorder !== window.retainedRecorder || document.activeElement !== recorder || recorder.getAttribute('aria-pressed') !== 'true') throw new Error('Locale reset shortcut recording');
        for (const label of ['最小化', '最大化', '关闭设置']) if (!document.querySelector('button[aria-label="' + label + '"]')) throw new Error('Window control label missing: ' + label);
        if (document.querySelector('.drag-region').textContent.trim() !== '设置') throw new Error('Caption title did not translate');
        return true;
    })()`
    );
    await browser("press", "Escape");
    await browser("find", "role", "button", "click", "--name", "关于", "--exact");
    await browser("wait", "[aria-label='应用信息']");
    await browser(
        "wait",
        "--fn",
        `(() => {
        const target = document.querySelector('.sidebar button.active')?.getBoundingClientRect();
        const highlight = document.querySelector('.sidebar .selection-highlight')?.getBoundingClientRect();
        return target && highlight && Math.abs(target.top - highlight.top) < 1;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        if (!document.querySelector('.about-page').textContent.includes('版本') || !document.querySelector('.about-page').textContent.includes('管理你的应用、命令和扩展。')) throw new Error('About copy did not translate');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "about-chinese-windows-layout.png"));
    await browser("find", "role", "button", "click", "--name", "剪贴板历史", "--exact");
    await browser("wait", "--text", "运行中");
    await browser("wait", "button[aria-label='移除文件夹']");
    await browser(
        "eval",
        `(() => {
        const remove = document.querySelector('button[aria-label="移除文件夹"]');
        const description = document.getElementById(remove.getAttribute('aria-describedby'));
        if (!description || description.textContent !== '/Example/Clipboard') throw new Error('Localized folder action lost its original path description');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Chinese Settings overflowed');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "folders-chinese.png"));
}

/**
 * Verifies extension enable, disable, and uninstall lifecycle transitions.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyLifecycle(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "window.publishLifecycleFailure('restarting')");
    await browser("wait", "--text", "Restarting automatically…");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input[aria-label="Maximum history entries"]');
        input.focus(); input.setSelectionRange(0, 1);
        const alert = document.querySelector('.lifecycle-error');
        alert.scrollTop = 80;
        window.retainedLifecycle = { input, value: input.value, alert, reads: document.documentElement.dataset.localizationReads,
            writes: document.documentElement.dataset.settingsWrites, changes: document.documentElement.dataset.lifecycleChanges };
        return window.changeSettingsLanguage('zh-Hans');
    })()`
    );
    await browser("wait", "--text", "正在自动重启");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedLifecycle;
        if (document.activeElement !== kept.input || kept.input.value !== kept.value || kept.input.selectionStart !== 0 || kept.input.selectionEnd !== 1) throw new Error('Lifecycle localization lost edit state');
        if (document.querySelector('.lifecycle-error') !== kept.alert || kept.alert.scrollTop !== 80) throw new Error('Lifecycle localization reset diagnostics');
        if (!kept.alert.textContent.includes('剪贴板历史设置无效') || !kept.alert.textContent.includes('stderr: original diagnostic 199')) throw new Error('Lifecycle cause or original output missing');
        if (!document.querySelector('section[aria-labelledby="extension-enabled-title"] [role=switch]').matches(':disabled')) throw new Error('Pending lifecycle control is not disabled');
        if (document.documentElement.dataset.localizationReads !== kept.reads || document.documentElement.dataset.settingsWrites !== kept.writes || document.documentElement.dataset.lifecycleChanges !== kept.changes) throw new Error('Lifecycle localization performed backend work');
        return window.publishLifecycleFailure('restartLimitReached');
    })()`
    );
    await browser("wait", "--text", "扩展重启后再次失败");
    await browser(
        "eval",
        `(() => {
        const alert = document.querySelector('.lifecycle-error');
        alert.scrollTop = 0;
        if (!alert.textContent.includes('first process stderr') || !alert.textContent.includes('重启失败')) throw new Error('Recovery dropped a cause');
        if (alert.getBoundingClientRect().height > innerHeight * .35 + 1 || alert.scrollHeight <= alert.clientHeight) throw new Error('Lifecycle diagnostic is unbounded');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "lifecycle-failure-chinese.png"));
    await browser("click", "section[aria-labelledby='extension-enabled-title'] [role=switch]");
    await browser("eval", "window.changeSettingsLanguage('en')");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.lifecycleChanges !== '1') throw new Error('Language change repeated lifecycle request');
        window.finishLifecycleFailure(); return true;
    })()`
    );
    await browser("wait", "--text", "Could not save the enabled state.");
    await browser("eval", "window.changeSettingsLanguage('zh-Hans')");
    await browser("wait", "--text", "启用设置保存失败");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.toast') || !document.querySelector('.settings-banner').textContent.includes('EACCES: /Example/config.json')) throw new Error('Lifecycle command lost diagnostic');
        if (document.documentElement.dataset.lifecycleChanges !== '1') throw new Error('Retained error retried lifecycle change');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "关闭通知", "--exact");
    await browser("click", "section[aria-labelledby='extension-enabled-title'] [role=switch]");
    await browser("click", "section[aria-labelledby='extension-enabled-title'] [role=switch]");
    await browser("wait", "--text", "运行中");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.lifecycle-error') || document.documentElement.dataset.lifecycleChanges !== '3') throw new Error('Explicit reenable did not recover exactly once');
        return window.changeSettingsLanguage('en');
    })()`
    );
}

/**
 * Verifies invalid configuration submissions are rejected without dropping edited inputs.
 *
 * @param browser Owned headless session
 * @param output Screenshot directory
 */
export async function verifyConfigurationAdmission(browser: BrowserCommand, output: string): Promise<void>
{
    for (const code of ["rejected", "unconfirmed"])
    {
        await openSurface(browser, "?surface=settings", "input[aria-label='Maximum history entries']");
        await browser("eval", `window.failNextSettingsWrite('${code}'); true`);
        await browser("fill", "input[aria-label='Maximum history entries']", "88");
        await browser("click", "input[aria-label='Maximum age in days']");
        await browser("wait", "--text", code === "rejected" ? "Change rejected" : "Could not confirm whether");
        await browser(
            "eval",
            `(() => {
            const input = document.querySelector('input[aria-label="Maximum history entries"]');
            if (input.value !== '88' || input.closest('fieldset').disabled) throw new Error('Failure discarded or disabled the draft');
            input.focus(); input.setSelectionRange(1, 2);
            window.retainedAdmission = { input, error: input.closest('.property').querySelector('.setting-error-indicator'), reads: document.documentElement.dataset.localizationReads };
            if (document.querySelector('.toast') || document.querySelector('.settings-banner')) throw new Error('Unexpected floating toast for field admission error');
            return window.changeSettingsLanguage('zh-Hans');
        })()`
        );
        await browser("wait", "--text", code === "rejected" ? "更改被拒绝" : "更改是否保存或生效未确认");
        await browser(
            "eval",
            `(() => {
            const kept = window.retainedAdmission;
            if (!kept.input.isConnected || kept.input.value !== '88' || kept.input.selectionStart !== 1 || kept.input.selectionEnd !== 2
                || document.activeElement !== kept.input) throw new Error('Language change lost the rejected edit or selection');
            const error = kept.input.closest('.property').querySelector('.setting-error-indicator');
            if (error !== kept.error || !error.textContent.includes('fixture original diagnostic <retained>')) throw new Error('Failure cause was flattened or replaced');
            if (document.documentElement.dataset.settingsWrites !== '1' || document.documentElement.dataset.localizationReads !== kept.reads) throw new Error('Presentation retried configuration work');
            if (!Array.isArray(window.verificationErrors)) throw new Error('Missing verificationErrors');
            if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
            return true;
        })()`
        );
        await browser("screenshot", join(output, `configuration-${code}-chinese.png`));
        await browser("eval", "window.changeSettingsLanguage('en')");
        await browser("wait", "input[aria-label='Maximum history entries']");
        await browser(
            "eval",
            `(() => {
            if (document.documentElement.dataset.settingsWrites !== '1' || window.retainedAdmission.input.value !== '88') throw new Error('Language switch implicitly retried or discarded the draft');
            return true;
        })()`
        );
        await browser("fill", "input[aria-label='Maximum history entries']", "89");
        await browser("click", "input[aria-label='Maximum age in days']");
        await browser("wait", "--fn", "document.documentElement.dataset.settingsWrites === '2'");
        await browser(
            "eval",
            `(() => {
            if (window.retainedAdmission.input.value !== '89' || window.retainedAdmission.input.closest('.property').querySelector('.setting-error-indicator') || document.querySelector('.toast')) throw new Error('Explicit configuration retry failed');
            return true;
        })()`
        );
    }
}
