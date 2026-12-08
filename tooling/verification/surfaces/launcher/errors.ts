import { join } from "node:path";

import { openSurface } from "../../browser-assertions.ts";

import type { BrowserCommand } from "../../BrowserCommand.ts";

/**
 * Verify extension-view error localization, scroll/selection preservation, and Back retry semantics.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyViewFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=view-error",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "input[placeholder='Search clipboard history']");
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
        input.focus(); input.setSelectionRange(2, 6);
        const pane = document.querySelector('.extension-viewport'); pane.scrollTop = 300;
        window.retainedFailedView = { input, pane, row: document.querySelector('[role=option][aria-selected=true]'),
            source: document.querySelector('.text-preview'), reads: document.documentElement.dataset.localizationReads };
        return true;
    })()`
    );
    await browser("find", "role", "radio", "click", "--name", "Text", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'true'"
    );
    await browser(
        "eval",
        "window.retainedViewEvents = document.documentElement.dataset.viewEventCount; window.changeLauncherLanguage('zh-Hans'); true"
    );
    await browser("wait", "input[placeholder='搜索剪贴板历史']");
    await browser("eval", "window.completeViewFailure(); true");
    await browser("wait", "--text", "无法更新剪贴板历史");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedFailedView;
        if (document.querySelector('.text-preview') !== kept.source || document.querySelector('[role=option][aria-selected=true]') !== kept.row) throw new Error('Rejected view replaced resident content');
        if (document.activeElement !== kept.input || kept.input.value !== 'retained query' || kept.input.selectionStart !== 2 || kept.input.selectionEnd !== 6) throw new Error('Rejected view reset query editing');
        if (kept.pane.scrollTop !== 300 || !document.querySelector('.filter [role=radio][aria-checked=true]').textContent.includes('所有类型')) throw new Error('Rejected view changed scroll or filter');
        if (!document.querySelector('.extension-view .error').textContent.includes('EACCES: /Example/历史.db')) throw new Error('View diagnostic lost');
        window.changeLauncherLanguage('en'); return true;
    })()`
    );
    await browser("wait", "--text", "Clipboard History could not be updated.");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.viewEventCount !== window.retainedViewEvents || document.documentElement.dataset.localizationReads !== window.retainedFailedView.reads) throw new Error('Error translation repeated a view request');
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "--text", "无法更新剪贴板历史");
    await browser("screenshot", join(output, "view-error-chinese.png"));
    await browser("find", "role", "radio", "click", "--name", "文本", "--exact");
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('.extension-view .error') && document.querySelector('.filter [role=radio][aria-checked=true]')?.textContent.trim() === '文本'"
    );
    await browser("click", ".extension-view button.back");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.extension-view .content')?.getAttribute('aria-busy') === 'true'"
    );
    await browser("eval", "window.completeViewFailure(); true");
    await browser("wait", "--text", "释放新视图也失败了：");
    await browser(
        "eval",
        `(() => {
        const error = document.querySelector('.extension-view .error');
        if (!error.textContent.includes('打开的视图过多') || !error.textContent.includes('无法关闭剪贴板历史') || !error.textContent.includes('EACCES: /Example/历史.db')) throw new Error('Cleanup discarded one of its failures');
        if (document.querySelector('.text-preview') !== window.retainedFailedView.source) throw new Error('Failed close discarded current view');
        const view = document.querySelector('.extension-view');
        if (error.scrollHeight <= error.clientHeight || error.clientHeight > view.clientHeight * 0.4) throw new Error('Long diagnostic escaped its scrollable error area');
        const back = view.querySelector('button.back').getBoundingClientRect();
        if (back.top < 0 || back.bottom > innerHeight || view.querySelector('button.back').disabled) throw new Error('Error obscured recovery');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "view-cleanup-error-chinese.png"));
    await browser("click", ".extension-view button.back");
    await browser("wait", "input[aria-label='搜索应用和命令']");
    await browser(
        "eval",
        "if (document.querySelector('.extension-view')) throw new Error('Explicit close retry did not leave view'); true"
    );
}

/**
 * Verify Root Search candidate invocation failures and unconfirmed host-service outcomes.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 * @param hostService Whether to simulate a closed host-service unconfirmed outcome
 */
export async function verifyInvocationFailure(
    browser: BrowserCommand,
    output: string,
    hostService = false
): Promise<void>
{
    const state = hostService ? "host-service-error" : "invocation-error";
    const english = hostService
        ? "Nanika could not confirm whether the history item was copied."
        : "Clipboard History could not be opened.";
    const chinese = hostService ? "Nanika 无法确认历史条目是否已复制" : "无法打开剪贴板历史";
    const detail = hostService ? "host service closed before replying" : "EACCES: /Example/历史.db";
    if (hostService)
    {
        await browser("set", "viewport", "460", "360");
    }
    await openSurface(browser, `?surface=launcher&state=${state}`, "input[aria-label='Search for apps and commands']");
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", "--fn", "document.documentElement.dataset.actionAttempts === '1'");
    await browser(
        "eval",
        `(() => {
        window.retainedActionRow = document.querySelector('[role=option][aria-selected=true]');
        window.retainedActionInput = document.querySelector('.launcher input');
        window.retainedActionReads = document.documentElement.dataset.localizationReads;
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "input[aria-label='搜索应用和命令']");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.actionAttempts !== '1') throw new Error('Language resubmitted accepted action');
        window.finishInvocationFailure(); return true;
    })()`
    );
    await browser("wait", "--text", chinese);
    await browser(
        "eval",
        `(() => {
        const row = document.querySelector('[role=option][aria-selected=true]');
        const input = document.querySelector('.launcher input');
        if (row !== window.retainedActionRow || input !== window.retainedActionInput || input.value !== 'Clipboard') throw new Error('Failure replaced search state');
        if (!document.querySelector('.operation-failure').textContent.includes(${
            JSON.stringify(detail)
        })) throw new Error('Action diagnostic lost');
        window.retainedActionError = document.querySelector('.operation-failure');
        window.changeLauncherLanguage('en'); return true;
    })()`
    );
    await browser("wait", "--text", english);
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.operation-failure') !== window.retainedActionError) throw new Error('Language replaced action error');
        if (document.documentElement.dataset.localizationReads !== window.retainedActionReads || document.documentElement.dataset.actionAttempts !== '1') throw new Error('Error translation performed backend work');
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "--text", chinese);
    await browser(
        "screenshot",
        join(
            output,
            hostService ? "launcher-host-service-unconfirmed-chinese.png" : "launcher-action-error-chinese.png"
        )
    );
    if (hostService)
    {
        await browser(
            "eval",
            `(() => {
            const failure = document.querySelector('.operation-failure');
            const bounds = failure.getBoundingClientRect();
            if (bounds.left < 0 || bounds.right > innerWidth || bounds.bottom > innerHeight || failure.scrollWidth > failure.clientWidth + 1) throw new Error('Host service failure overflows narrow launcher');
            if (!failure.textContent.includes('请先检查剪贴板内容')) throw new Error('Unconfirmed outcome lost recovery guidance');
            return true;
        })()`
        );
    }
    await browser("focus", "input[aria-label='搜索应用和命令']");
    await browser("press", "Enter");
    await browser("wait", ".extension-view");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.actionAttempts !== '2' || document.querySelector('.operation-failure')) throw new Error('Explicit retry did not recover');
        return true;
    })()`
    );
    if (hostService)
    {
        await browser("set", "viewport", "920", "680");
    }
}

/**
 * Verify detail text chunk load failure, language translation without refetching, and retry recovery.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyTextReadFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=text-read-error",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "Clipboard");
    await browser("wait", ".results[aria-busy=false] [role=option][aria-selected=true]");
    await browser("press", "Enter");
    await browser("wait", ".text-document");
    await browser(
        "eval",
        "document.querySelector('.detail-pane .scroll-viewport').scrollTop = document.querySelector('.detail-pane .scroll-viewport').scrollHeight; true"
    );
    await browser("wait", "--text", "Clipboard text could not be loaded.");
    await browser(
        "eval",
        `(() => {
        window.retainedText = document.querySelector('.text-document');
        window.retainedTextContent = window.retainedText.textContent;
        window.retainedText.focus({preventScroll:true});
        const walker = document.createTreeWalker(window.retainedText, NodeFilter.SHOW_TEXT);
        let node = walker.nextNode(); while (node && node.textContent.length < 12) node = walker.nextNode();
        if (!node) throw new Error('Missing source text node');
        const range = document.createRange(); range.setStart(node, 2); range.setEnd(node, 12);
        getSelection().removeAllRanges(); getSelection().addRange(range);
        window.retainedTextSelection = getSelection().toString();
        window.retainedTextScroll = document.querySelector('.detail-pane .scroll-viewport').scrollTop;
        window.retainedTextReads = document.documentElement.dataset.textReads;
        window.retainedResourceReads = document.documentElement.dataset.localizationReads;
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "--text", "无法加载剪贴板文本");
    await browser(
        "eval",
        `(() => {
        const text = document.querySelector('.text-document');
        if (text !== window.retainedText || text.textContent !== window.retainedTextContent || document.activeElement !== text || getSelection().toString() !== window.retainedTextSelection) throw new Error('Error translation reset native text state');
        if (Math.abs(document.querySelector('.detail-pane .scroll-viewport').scrollTop - window.retainedTextScroll) > 1) throw new Error('Error translation reset scroll');
        if (document.documentElement.dataset.textReads !== window.retainedTextReads || document.documentElement.dataset.localizationReads !== window.retainedResourceReads) throw new Error('Error translation performed backend work');
        if (!document.querySelector('.text-preview [role=status]').textContent.includes('EACCES: /Example/私密文件.txt')) throw new Error('Original diagnostic was lost');
        return true;
    })()`
    );
    await browser(
        "eval",
        "document.querySelector('.text-preview [role=status]').scrollIntoView({block:'end'}); true"
    );
    await browser("screenshot", join(output, "text-read-error-chinese.png"));
    await browser("eval", "window.allowTextRead(); true");
    await browser("find", "role", "button", "click", "--name", "重试", "--exact");
    await browser("wait", "--fn", "!document.querySelector('.text-preview [role=status]')");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.text-document') !== window.retainedText || window.retainedText.textContent !== window.retainedTextContent + 'B') throw new Error('Retry replaced resident text');
        if (Number(document.documentElement.dataset.textReads) !== Number(window.retainedTextReads) + 1) throw new Error('Retry did not issue exactly one read');
        return true;
    })()`
    );
}

/**
 * Verify extension configuration toggle write failures and bilingual error presentation.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyConfigurationFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "window.failNextConfigurationSave()");
    await browser("find", "role", "menuitemcheckbox", "click", "--name", "Syntax highlighting", "--exact");
    await browser("wait", "--text", "The change could not be saved and was not applied.");
    await browser(
        "eval",
        `(() => {
        window.retainedConfigurationError = document.querySelector('[role=alert]');
        window.retainedConfigurationContent = document.querySelector('article');
        window.changeLauncherLanguage('zh-Hans');
        return true;
    })()`
    );
    await browser("wait", "--text", "更改无法保存，尚未应用。");
    await browser(
        "eval",
        `(() => {
        const alert = document.querySelector('[role=alert]');
        if (alert !== window.retainedConfigurationError || !alert.textContent.includes('fixture disk is read-only')) throw new Error('Language changed the operation error or diagnostic');
        if (!window.retainedConfigurationContent || document.querySelector('article') !== window.retainedConfigurationContent) throw new Error('Error translation replaced the view');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "configuration-error-chinese.png"));
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "--text", "The change could not be saved and was not applied.");
    await browser("wait", "--fn", "!document.querySelector('[role=menu]')");
    await browser("find", "role", "button", "click", "--name", "\u2068Clipboard History\u2069 menu", "--exact");
    await browser("wait", "[role=menuitemcheckbox][aria-checked=false]");
}

/**
 * Verify launcher startup failure banner and explicit on-demand startup diagnostic loading.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyStartupFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(browser, "?surface=launcher&state=startup-failure");
    await browser("wait", "--text", "Nanika could not open or update its database.");
    await browser(
        "eval",
        `(() => {
        if (document.body.textContent.includes('SQLITE_CANTOPEN') || document.documentElement.dataset.startupDiagnosticReads) throw new Error('Startup leaked diagnostics before explicit request');
        if ([...document.querySelectorAll('button')].some(button => button.textContent.includes('Try again'))) throw new Error('WebView reload cannot retry runtime startup');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-startup-failure-english.png"));
    await browser("find", "role", "button", "click", "--name", "Show diagnostics", "--exact");
    await browser("wait", "textarea[aria-label='Startup diagnostics']");
    await browser(
        "eval",
        `(() => {
        const diagnostic = document.querySelector('#startup-diagnostic textarea');
        diagnostic.focus(); diagnostic.scrollTop = 120;
        diagnostic.setSelectionRange(0, 15);
        window.retainedStartup = { diagnostic, text: diagnostic.value, scroll: diagnostic.scrollTop, selection: diagnostic.value.slice(diagnostic.selectionStart, diagnostic.selectionEnd), queries: document.documentElement.dataset.queryCount, resources: document.documentElement.dataset.localizationReads };
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "--text", "Nanika 无法打开或更新数据库。");
    await browser(
        "eval",
        `(() => {
        const kept = window.retainedStartup; const diagnostic = document.querySelector('#startup-diagnostic textarea');
        if (diagnostic !== kept.diagnostic || diagnostic.value !== kept.text) throw new Error('Language replaced startup diagnostics');
        if (document.activeElement !== diagnostic || diagnostic.value.slice(diagnostic.selectionStart, diagnostic.selectionEnd) !== kept.selection || diagnostic.scrollTop !== kept.scroll) throw new Error('Language moved diagnostic focus, selection or scroll');
        if (document.documentElement.dataset.startupDiagnosticReads !== '1' || document.documentElement.dataset.queryCount !== kept.queries || document.documentElement.dataset.localizationReads !== kept.resources) throw new Error('Language retried startup or fetched data');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-startup-diagnostic-chinese.png"));
    await browser("set", "viewport", "460", "360");
    await browser(
        "eval",
        `(() => {
        const pane = document.querySelector('.launcher-failure');
        if (pane.scrollWidth > pane.clientWidth + 1) throw new Error('Startup presentation overflows narrow window');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-startup-narrow.png"));
    await browser("find", "role", "button", "click", "--name", "隐藏诊断", "--exact");
    await browser("find", "role", "button", "click", "--name", "查看诊断", "--exact");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.startupDiagnosticReads !== '1') throw new Error('Reopening refetched retained diagnostic');
        window.changeLauncherLanguage('en'); return true;
    })()`
    );
    await browser("wait", "--text", "Nanika could not open or update its database.");
    await browser("set", "viewport", "920", "680");
}

/**
 * Verify retry recovery when reading startup diagnostics itself initially fails.
 * @param browser Headless browser command runner
 */
export async function verifyStartupDiagnosticFailure(browser: BrowserCommand): Promise<void>
{
    await openSurface(browser, "?surface=launcher&state=startup-diagnostic-error");
    await browser("wait", "--text", "Nanika could not open or update its database.");
    await browser("find", "role", "button", "click", "--name", "Show diagnostics", "--exact");
    await browser("wait", "--text", "Startup diagnostics are unavailable.");
    await browser("eval", "window.changeLauncherLanguage('zh-Hans'); true");
    await browser("wait", "--text", "启动诊断不可用。");
    await browser(
        "eval",
        `(() => {
        if (!document.querySelector('.explanation').textContent.includes('Nanika 无法打开或更新数据库。')) throw new Error('Diagnostic read replaced the original startup cause');
        if (document.documentElement.dataset.startupDiagnosticReads !== '1') throw new Error('Language retried the failed diagnostic read');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "隐藏诊断", "--exact");
    await browser("find", "role", "button", "click", "--name", "查看诊断", "--exact");
    await browser("wait", "textarea[aria-label='启动诊断']");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.startupDiagnosticReads !== '2' || !document.querySelector('textarea').value.includes('SQLITE_CANTOPEN')) throw new Error('Explicit diagnostic retry did not recover');
        return true;
    })()`
    );
}

/**
 * Verify host query rejection and oversized query bound errors in bilingual UI states.
 * @param browser Headless browser command runner
 * @param output Screenshot artifact directory
 */
export async function verifyQueryFailure(browser: BrowserCommand, output: string): Promise<void>
{
    await openSurface(
        browser,
        "?surface=launcher&state=query-error",
        "input[aria-label='Search for apps and commands']"
    );
    await browser("fill", "input[aria-label='Search for apps and commands']", "app");
    await browser("wait", "--text", "Search could not be updated.");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input');
        input.focus(); input.setSelectionRange(1, 2);
        window.queryFailureInput = input;
        window.queryFailureNode = document.querySelector('#query-error');
        window.failedQueryCount = document.documentElement.dataset.queryCount;
        window.changeLauncherLanguage('zh-Hans'); return true;
    })()`
    );
    await browser("wait", "--text", "无法更新搜索");
    await browser(
        "eval",
        `(() => {
        const input = window.queryFailureInput;
        if (document.activeElement !== input || input.value !== 'app' || input.selectionStart !== 1 || input.selectionEnd !== 2) throw new Error('Query failure lost input state');
        if (document.querySelector('#query-error') !== window.queryFailureNode || !window.queryFailureNode.textContent.includes('Original query <diagnostic>')) throw new Error('Query diagnostic was replaced');
        if (document.documentElement.dataset.queryCount !== window.failedQueryCount) throw new Error('Language resubmitted the query');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "launcher-query-error-chinese.png"));
    await browser("fill", "input[aria-label='搜索应用和命令']", "apple");
    await browser("wait", "--fn", "!document.querySelector('#query-error')");
    await browser("fill", "input[aria-label='搜索应用和命令']", "界".repeat(1025));
    await browser("wait", "--text", "搜索最多支持");
    await browser(
        "eval",
        `(() => {
        window.queryFailureInput = document.querySelector('input');
        window.queryFailureInput.setSelectionRange(1020, 1025);
        window.invalidQueryCount = document.documentElement.dataset.queryCount;
        window.changeLauncherLanguage('en'); return true;
    })()`
    );
    await browser("wait", "--text", "Search supports up to");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('input');
        if (input !== window.queryFailureInput || input.value !== '界'.repeat(1025) || input.selectionStart !== 1020 || input.selectionEnd !== 1025) throw new Error('Length error changed the invalid draft');
        if (document.documentElement.dataset.maximumQueryLength !== '5') throw new Error('Oversized input reached the backend');
        if (document.documentElement.dataset.queryCount !== window.invalidQueryCount) throw new Error('Language resubmitted invalid input');
        if (!document.querySelector('#query-error').textContent.includes('1024')) throw new Error('Length error lost its bound');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; '));
        return true;
    })()`
    );
}
