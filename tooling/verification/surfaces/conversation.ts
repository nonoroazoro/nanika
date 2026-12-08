import { join } from "node:path";

import { verifyChatProviders } from "./chat-providers.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercise the App conversation branch using the same bridge and component tree as the launcher.
 * @param browser Owned browser session
 * @param output Screenshot directory
 */
export async function verifyConversation(browser: BrowserCommand, output: string): Promise<void>
{
    await _verifyOnboarding(browser, output);
    await verifyChatProviders(browser, output);
    await browser("eval", "location.search = '?surface=launcher&state=conversation'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("wait", "--text", "How can I help?");
    await browser(
        "eval",
        "if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Conversation did not autofocus on entry'); if (!document.querySelector('.conversation-status-bar [role=combobox]') || !document.querySelector('footer [role=combobox]')) throw new Error('Model switch must live inside the composer'); true"
    );
    await browser(
        "eval",
        `(() => {
        const segment = new window.TextSegment(0, 'seed');
        const first = segment.element.firstChild;
        const range = document.createRange();
        range.setStart(first, 1); range.setEnd(first, 3);
        for (let index = 0; index < 100; index++) { segment.append('x'); segment.paint(null); }
        segment.append(''); segment.paint(null);
        if (segment.element.firstChild !== first || segment.element.childNodes.length !== 1 || range.toString() !== 'ee') throw new Error('Plain streaming replaces source nodes or corrupts selection');
        segment.paint(new Uint32Array([0, 4, 1]), 0, 4);
        segment.paint(null);
        if (segment.element.textContent !== 'seed' + 'x'.repeat(100) || segment.element.querySelector('span')) throw new Error('Removing decoration loses source text');
        return true;
    })()`
    );
    await browser("wait", "--text", "Message read unavailable");
    await browser("find", "role", "button", "click", "--name", "Try again", "--exact");
    await browser("wait", "--text", "Hello there!");
    await browser(
        "eval",
        "window.permissionDetails = document.querySelector('.permission-description').textContent; window.changeLauncherLanguage('zh-Hans'); true"
    );
    await browser("wait", "--text", "Codex 请求执行命令");
    await browser("wait", "--text", "仅允许此次");
    await browser(
        "eval",
        "if (document.querySelector('.permission-description').textContent !== window.permissionDetails) throw new Error('Locale change modified native consent details'); true"
    );
    await browser("screenshot", join(output, "conversation-permission-zh.png"));
    await browser("eval", "window.changeLauncherLanguage('en'); true");
    await browser("wait", "--text", "Codex requests command approval");

    await browser("fill", "[data-composer]", "Draft survives model choice 中文");
    await browser("find", "role", "combobox", "click", "--name", "Model", "--exact");
    await browser("find", "role", "option", "click", "--name", "GPT-5.3", "--exact");
    await browser("wait", "--fn", "document.querySelector('[role=combobox]')?.textContent.includes('GPT-5.3')");
    await browser(
        "eval",
        "if (document.querySelector('[data-composer]').textContent !== 'Draft survives model choice 中文') throw new Error('Model choice lost the draft'); true"
    );

    await browser(
        "eval",
        `(() => {
        window.verificationVisibility = Object.getOwnPropertyDescriptor(document, 'visibilityState');
        Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
        document.dispatchEvent(new Event('visibilitychange'));
        return true;
    })()`
    );
    await browser("wait", "--fn", "document.documentElement.dataset.uiActive === 'false'");
    await browser(
        "eval",
        `(() => {
        if (window.verificationVisibility) Object.defineProperty(document, 'visibilityState', window.verificationVisibility);
        else delete document.visibilityState;
        document.dispatchEvent(new Event('visibilitychange'));
        return true;
    })()`
    );
    await browser("wait", "--fn", "document.activeElement === document.querySelector('[data-composer]')");
    await browser("find", "role", "button", "click", "--name", "Switch provider", "--exact");
    await browser("wait", "--text", "1.2.3");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser(
        "eval",
        "if (document.querySelector('[data-composer]').textContent !== 'Draft survives model choice 中文') throw new Error('Provider switch lost parent draft'); if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Returning from provider list did not autofocus'); true"
    );
    await browser(
        "eval",
        `(() => {
        const bar = document.querySelector('.conversation-status-bar');
        const entries = [...bar.querySelectorAll('.conversation-summary > div')];
        if (!entries.length || entries.some(entry => !entry.querySelector('.select-trigger'))) {
            throw new Error('Conversation summary must contain only selectors');
        }
        if (bar.querySelector('.conversation-summary').getBoundingClientRect().height > 30) throw new Error('Conversation summary takes more than one line');
        if (bar.textContent.includes('~/') || bar.textContent.includes('/Users/') || bar.textContent.includes('example@example.com')) throw new Error('Full metadata leaked into the compact summary');
        if (document.querySelector('.conversation-details')) throw new Error('Details are expanded on entry');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "Keep this draft while reading context 中文");
    await browser("hover", "button[aria-label=Details]");
    await browser("wait", ".conversation-details");
    await browser(
        "eval",
        `(() => {
        const panel = document.querySelector('.conversation-details');
        if (getComputedStyle(document.querySelector('.context-details-trigger')).cursor !== 'pointer') throw new Error('Details trigger is missing pointer cursor');
        if (panel.querySelectorAll('dl > div').length !== 6 || !panel.textContent.includes('/Users/Example/Workspace/Project with spaces')) throw new Error('Details lost the complete execution context');
        const bounds = panel.getBoundingClientRect();
        if (bounds.left < 0 || bounds.right > innerWidth || bounds.bottom > innerHeight) throw new Error('Details exceed the window');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-details.png"));
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.conversation-details')");
    await browser(
        "eval",
        `(() => {
        if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Hover details stole composer focus');
        if (document.querySelector('[data-composer]').textContent !== 'Keep this draft while reading context 中文') throw new Error('Details changed the composer draft');
        return true;
    })()`
    );
    await browser("focus", "[data-composer]");
    await browser("fill", "[data-composer]", "Keep this draft while choosing a session 中文");
    await browser("find", "role", "button", "click", "--name", "History", "--exact");
    await browser("wait", "--text", "No previous conversations");
    await browser("press", "Escape");
    await browser("wait", "[data-composer]");
    await browser(
        "eval",
        "(() => { if (document.querySelector('[data-composer]').textContent !== 'Keep this draft while choosing a session 中文') throw new Error('Child navigation lost the composer draft'); return true; })()"
    );
    await browser("fill", "[data-composer]", "");
    await browser("press", "Shift+Tab");
    await browser(
        "eval",
        "if (!document.activeElement.matches('.permission-options button:last-child')) throw new Error('Native Tab navigation cannot reach permission choices'); true"
    );
    await browser("press", "Tab");
    await browser(
        "eval",
        "if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Native Tab navigation did not return to the composer'); true"
    );
    // Resize real transcript content to exercise late text delivery without a second UI implementation.
    await browser("eval", "document.querySelector('.messages').style.paddingBottom = '1200px'; true");
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return v.scrollTop > 0 && Math.abs(v.scrollHeight - v.clientHeight - v.scrollTop) <= 2; })()"
    );
    await browser(
        "eval",
        "document.querySelector('.conversation-scroll .scroll-viewport').scrollTop -= 100; document.querySelector('.messages').style.paddingBottom = '1400px'; true"
    );
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return Math.abs(v.scrollHeight - v.clientHeight - v.scrollTop) <= 2 && !document.querySelector('button.latest-message'); })()"
    );
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); v.dispatchEvent(new WheelEvent('wheel', {deltaY:-100, bubbles:true})); v.scrollTop = 40; return true; })()"
    );
    await browser("wait", "button.latest-message");
    await browser(
        "eval",
        `(async () => {
        document.querySelector('.messages').style.paddingBottom = '1800px';
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const v = document.querySelector('.conversation-scroll .scroll-viewport');
        if (Math.abs(v.scrollTop - 40) > 2) throw new Error('New content moved the reader away from earlier messages');
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "Latest messages", "--exact");
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return Math.abs(v.scrollHeight - v.clientHeight - v.scrollTop) <= 2; })()"
    );
    await browser("eval", "document.querySelector('.messages').style.removeProperty('padding-bottom'); true");

    await browser(
        "eval",
        `(() => {
        for (const element of [document.documentElement, document.body, document.querySelector('#app')]) {
            element.scrollTop = 150;
            if (element.scrollTop !== 0) throw new Error('Window root remains scrollable');
        }
        return true;
    })()`
    );
    await browser(
        "fill",
        "[data-composer]",
        Array.from({ length: 24 }, (_, index) => `Long line ${index} 中文`).join("\n")
    );
    // The shared scrollbar measures overflowing content through ResizeObserver.
    await browser("wait", "--fn", "!!document.querySelector('.composer-scroll .scroll-thumb')");
    await browser(
        "eval",
        "(() => { const input = document.querySelector('[data-composer]'); const viewport = input.closest('.composer-scroll').querySelector('.scroll-viewport'); if (viewport.clientHeight > Math.min(192, innerHeight * .28) + 2 || viewport.scrollHeight <= viewport.clientHeight) throw new Error('Composer does not bound long drafts'); if (!input.closest('.composer-scroll').querySelector('.scroll-thumb')) throw new Error('Composer bypasses the shared scrollbar: ' + JSON.stringify({scrollHeight: input.scrollHeight, clientHeight: input.clientHeight, overflow: getComputedStyle(input).overflowY, thumb: !!input.closest('.composer-scroll').querySelector('.scroll-thumb')})); return true; })()"
    );
    await browser("press", "Control+End");
    await browser("press", "Control+Enter");
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.composer-scroll .scroll-viewport'); return v.scrollTop > 0 && v.scrollHeight - v.clientHeight - v.scrollTop < 30; })()"
    );
    await browser("fill", "[data-composer]", "Keep this native draft 中文");
    await browser("press", "End");
    await browser("press", "Control+Enter");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('[data-composer]');
        if (!window.readComposerText().includes('\\n')) throw new Error('Modified Enter did not insert a newline');
        const before = document.documentElement.dataset.viewEventCount;
        input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', ctrlKey:true, isComposing:true, bubbles:true, cancelable:true}));
        input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', ctrlKey:true, repeat:true, bubbles:true, cancelable:true}));
        if (document.documentElement.dataset.viewEventCount !== before) throw new Error('Composition or repeated Enter dispatched');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "Keep this native draft 中文");
    await browser(
        "eval",
        "(() => { const input = document.querySelector('[data-composer]'); if (input.clientHeight > 70) throw new Error('Composer did not shrink after editing'); return true; })()"
    );
    await browser(
        "eval",
        `(() => {
        const bounds = document.querySelector('.conversation').getBoundingClientRect();
        const header = document.querySelector('.conversation header').getBoundingClientRect();
        if (Math.abs(bounds.top) > 1 || Math.abs(bounds.bottom - innerHeight) > 1 || header.top < 0) {
            throw new Error('Composer editing displaced the window surface or header');
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-draft.png"));
    await browser("set", "media", "light");
    await browser("screenshot", join(output, "conversation-light.png"));
    await browser("set", "viewport", "460", "420");
    await browser(
        "eval",
        "if (document.documentElement.scrollWidth > innerWidth) throw new Error('Narrow conversation overflows'); true"
    );
    await browser("focus", ".permission-options button:last-child");
    await browser(
        "eval",
        `(() => {
        const panel = document.querySelector('.permissions');
        const button = document.activeElement;
        const bounds = button.getBoundingClientRect();
        const visible = panel.getBoundingClientRect();
        if (bounds.top < visible.top - 1 || bounds.bottom > visible.bottom + 1) {
            throw new Error('Keyboard focus cannot reveal the last permission choice');
        }
        const composer = document.querySelector('.composer-row').getBoundingClientRect();
        const transcript = document.querySelector('.transcript').getBoundingClientRect();
        if (bounds.top < 0 || bounds.bottom > innerHeight || composer.bottom > innerHeight || transcript.height < 24) {
            throw new Error('Permission panel or composer displaced the transcript outside the window');
        }
        if (panel.scrollWidth > panel.clientWidth || scrollY !== 0) throw new Error('Permission details overflow the window');
        if (!panel.textContent.includes('permission-allowed.txt') || panel.querySelectorAll('button').length !== 3) {
            throw new Error('Permission scope or choices were omitted');
        }
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-narrow.png"));
    await browser("hover", "button[aria-label=Details]");
    await browser("wait", ".conversation-details");
    await browser("set", "media", "dark", "reduced-motion");
    await browser(
        "eval",
        `(async () => {
        await new Promise(resolve => requestAnimationFrame(resolve));
        const panel = document.querySelector('.conversation-details');
        const bounds = panel.getBoundingClientRect();
        if (bounds.left < 0 || bounds.right > innerWidth || bounds.top < 0 || bounds.bottom > innerHeight) throw new Error('Narrow details exceed the window');
        if (panel.getAnimations().some(animation => animation.playState === 'running')) throw new Error('Details ignore live reduced motion');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-details-narrow.png"));
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.conversation-details')");
    await browser("set", "viewport", "920", "680");
    await browser("set", "media", "dark");
    await browser("find", "role", "button", "click", "--name", "Rename conversation", "--exact");
    await browser("wait", "input[aria-label='Conversation title']");
    await browser("set", "media", "dark", "reduced-motion");
    await browser(
        "eval",
        "(() => { if (!document.querySelector('.conversation > header .title-editor')) throw new Error('Rename input is not in the title header'); return true; })()"
    );
    await browser("press", "Escape");
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('.title-editor') && document.activeElement.getAttribute('aria-label') === 'Rename conversation'"
    );
    await browser("focus", "[data-composer]");

    await browser(
        "eval",
        `(() => {
        const article = document.querySelector('article[data-role="assistant"]');
        const text = article.querySelector('.markdown-body');
        const segment = text.firstChild;
        const composer = document.querySelector('[data-composer]');
        document.documentElement.dataset.conversationDispatchBaseline = document.documentElement.dataset.viewEventCount ?? '0';
        delete document.documentElement.dataset.sawWorkingIndicator;
        const observer = new MutationObserver(() => {
            if (document.querySelector('.working-indicator')) document.documentElement.dataset.sawWorkingIndicator = 'true';
            if (article.querySelector('.markdown-body') !== text || text.firstChild !== segment
                || !text.textContent.startsWith('How can I help?')
                || document.querySelector('[data-composer]') !== composer) {
                document.documentElement.dataset.streamingUnstable = 'true';
            }
        });
        observer.observe(document.querySelector('.conversation'), {subtree:true, childList:true, characterData:true});
        return true;
    })()`
    );
    await browser("press", "Enter");
    await browser("wait", "--text", "How can I help? More text here");
    await browser("wait", "--fn", "!document.querySelector('.working-indicator')");
    await browser(
        "eval",
        "if (document.documentElement.dataset.sawWorkingIndicator !== 'true') throw new Error('Working indicator did not appear during submission'); if (document.documentElement.dataset.streamingUnstable) throw new Error('Streaming replaced visible text nodes or composer'); true"
    );
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === ''");
    await browser("find", "role", "button", "click", "--name", "Rename conversation", "--exact");
    await browser("fill", "input[aria-label='Conversation title']", "Renamed conversation");
    await browser("press", "Enter");
    await browser("wait", "--text", "Renamed conversation");
    await browser("wait", "--fn", "!document.querySelector('.title-editor')");
    await browser("eval", "document.querySelector('.messages').style.paddingBottom = '1200px'; true");
    await browser("wait", "--fn", "document.querySelector('.conversation-scroll .scroll-viewport').scrollTop > 100");
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); v.dispatchEvent(new WheelEvent('wheel', {deltaY:-100, bubbles:true})); v.scrollTop = 40; return true; })()"
    );
    await browser("wait", "button.latest-message");
    await browser("screenshot", join(output, "conversation-reading.png"));
    await browser("find", "role", "button", "click", "--name", "Deny", "--exact");
    await browser("wait", "--fn", "!document.querySelector('fieldset')");
    await browser(
        "eval",
        `(async () => {
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        if (Math.abs(viewport.scrollTop - 40) > 2 || !document.querySelector('button.latest-message')) {
            throw new Error('Publication update reset the retained reading position');
        }
        return true;
    })()`
    );
    await browser("find", "role", "button", "click", "--name", "Latest messages", "--exact");
    await browser("eval", "document.querySelector('.messages').style.removeProperty('padding-bottom'); true");

    await browser(
        "eval",
        `(() => {
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Conversation overflows horizontally');
        if (getComputedStyle(document.querySelector('article[data-role="user"]')).marginInlineStart !== '0px') throw new Error('User text still uses an offset bubble');
        const surface = getComputedStyle(document.querySelector('.conversation'));
        if (surface.backgroundColor === 'rgba(0, 0, 0, 0)' || surface.backgroundColor === 'transparent') throw new Error('Conversation window has no background');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
        const expected = Number(document.documentElement.dataset.conversationDispatchBaseline) + 3;
        if (Number(document.documentElement.dataset.viewEventCount) !== expected) throw new Error('Send, rename or permission choice dispatched more than once');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-submitted.png"));
    await browser("fill", "[data-composer]", "Long reply");
    await browser("press", "Enter");
    await browser("wait", "--text", "LONG_REPLY_READY");
    await browser(
        "eval",
        `(() => {
        const text = document.querySelector('article[data-role="assistant"] .markdown-body');
        const length = text.textContent.length;
        const first = text.firstChild;
        new MutationObserver(() => {
            if (text.textContent.length < length || text.firstChild !== first || !text.isConnected) {
                document.documentElement.dataset.longStreamUnstable = 'true';
            }
        }).observe(text, {subtree:true, childList:true, characterData:true});
        return true;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        const transcript = document.querySelector('.messages');
        const text = transcript.querySelector('article[data-role="assistant"] .markdown-body');
        window.streamTextNode = text.firstChild?.firstChild;
        new MutationObserver(records => {
            for (const record of records) for (const node of record.addedNodes) {
                if (/source.*changed|reopen|unavailable|载入失败/i.test(node.textContent ?? '')) document.documentElement.dataset.streamTransientError = 'true';
            }
        }).observe(transcript, { subtree:true, childList:true });
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "Continue long reply");
    await browser("press", "Enter");
    await browser("wait", "--text", "LONG_REPLY_EXTENDED");
    await browser("wait", "--fn", "!document.querySelector('.working-indicator')");
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.streamTransientError) throw new Error('Expected streaming invalidation displayed an error');
        if (window.streamTextNode !== document.querySelector('article[data-role="assistant"] .markdown-body')?.firstChild?.firstChild) throw new Error('Streaming replaced an existing text node');
        if ([...document.querySelectorAll('.message-heading')].some(heading => heading.textContent.trim().length !== 1 || heading.getAttribute('aria-hidden') !== 'true')) throw new Error('Role labels overlap transcript text');
        return true;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        if (document.documentElement.dataset.longStreamUnstable || document.documentElement.dataset.streamingUnstable) {
            throw new Error('Streaming across transport chunks replaced or shortened visible content');
        }
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-long-stream.png"));
    await browser("eval", "location.search = '?surface=launcher'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
}

async function _verifyOnboarding(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=chat-providers-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", ".scan-progress");
    await browser(
        "eval",
        `(() => {
        const scan = document.querySelector('.scan-progress');
        const beam = scan.querySelector('.scan-beam');
        if (!getComputedStyle(beam).animationName.includes('scan-travel')) throw new Error('Missing scan feedback');
        if (scan.getBoundingClientRect().height > 3 || document.querySelector('.discovery-ring')) throw new Error('Loading should not occupy the central content area');
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "(() => { const scan = document.querySelector('.scan-progress'); const beam = scan.querySelector('.scan-beam').getBoundingClientRect(); const track = scan.getBoundingClientRect(); return Number(getComputedStyle(scan).opacity) === 1 && beam.left > track.left && beam.right < track.right; })()"
    );
    await browser("screenshot", join(output, "chat-providers-loading.png"));
    await browser(
        "eval",
        "if (document.querySelector('[role=option]') || document.querySelector('.list-empty button') || document.querySelector('.list-empty').textContent.includes('No agents')) throw new Error('Initial discovery shows a false missing-provider state'); true"
    );
    await browser("eval", "location.search = '?surface=launcher&state=chat-providers-empty'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "--text", "No agents found");
    await browser(
        "eval",
        "if (document.querySelector('[role=option]') || document.querySelector('.split-layout')) throw new Error('Empty providers show placeholder rows or a detail pane'); true"
    );
    await browser("screenshot", join(output, "chat-providers-empty.png"));
    await browser("find", "role", "button", "click", "--name", "Open Chat settings", "--exact");
    await browser("wait", "--fn", "new URLSearchParams(location.search).get('extension') === 'com.nanika.chat'");
    await browser("eval", "location.search = '?surface=launcher&state=conversation-setup'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "--text", "Start a conversation");
    await browser("eval", "delete window.previousSetupGeometry; true");
    // Native entry expands from the 520px launcher preset. Content must not switch
    // structure at that boundary while its centered position tracks window height.
    for (const height of [500, 519, 520, 521, 560, 720, 560, 521, 520, 519, 500])
    {
        await browser("set", "viewport", "960", String(height));
        await browser(
            "eval",
            `(async () => {
            await new Promise(requestAnimationFrame);
            const rect = document.querySelector('.conversation-empty').getBoundingClientRect();
            const previous = window.previousSetupGeometry;
            const next = { height: innerHeight, top: rect.top, contentHeight: rect.height };
            window.previousSetupGeometry = next;
            if (previous && (Math.abs(next.contentHeight - previous.contentHeight) > 1
                || Math.abs(next.top - previous.top - (next.height - previous.height) / 2) > 1))
                throw Error('Onboarding structure jumped during entry resize');
            return true;
        })()`
        );
    }
    await browser("set", "viewport", "1152", "864");
    for (const locale of ["en", "zh-Hans"])
    {
        await browser("eval", `window.changeLauncherLanguage('${locale}')`);
        await browser("wait", "--fn", `document.documentElement.lang === '${locale}'`);
        await browser(
            "eval",
            `(() => {
            if (document.querySelector('.conversation-status-bar, [data-composer], .message-log, .question-navigation')) throw new Error('Setup mounted conversation controls');
            const buttons = [...document.querySelectorAll('.setup-paths button')];
            if (buttons.length !== 2 || buttons.some(button => button.disabled)) throw new Error('Setup choices are unavailable');
            for (const button of buttons) {
                const bounds = button.getBoundingClientRect();
                if (bounds.left < 0 || bounds.right > innerWidth || bounds.bottom > innerHeight) throw new Error('Setup choice exceeds the window');
            }
            if (document.body.textContent.includes('Unknown')) throw new Error('Setup exposes unknown placeholders');
            if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
            return true;
        })()`
        );
        await browser("screenshot", join(output, `conversation-setup-${locale}.png`));
    }
    await browser("eval", "window.changeLauncherLanguage('en')");
    await browser("wait", "--fn", "document.documentElement.lang === 'en'");
    await browser("find", "role", "button", "click", "--name", "New conversation", "--exact");
    await browser(
        "wait",
        "--fn",
        "document.documentElement.dataset.defaultDirectoryChosen === 'true' && !document.querySelector('.setup-start')"
    );
    await browser(
        "eval",
        "if (!document.querySelector('[data-composer]') || !document.querySelector('.message-log')) throw new Error('Default choice did not enter conversation'); true"
    );
}

/**
 * Check entry feedback without native CLI work or replaying the complete conversation suite.
 * @param browser Owned browser session
 * @param output Screenshot directory
 */
export async function verifyConversationEntry(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Tab");
    await browser("wait", "[data-composer]");
    await browser(
        "eval",
        "document.querySelector('[data-composer]').blur(); window.completeConversationRestore(); true"
    );
    await browser(
        "wait",
        "--fn",
        "!document.querySelector('.conversation > header .scan-progress') && document.activeElement === document.querySelector('[data-composer]')"
    );
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Tab");
    await browser("wait", ".conversation > header .scan-progress");
    await browser(
        "eval",
        `(() => {
        const mark = document.querySelector('.conversation > header .scan-beam');
        const header = document.querySelector('.conversation > header').getBoundingClientRect();
        const scan = document.querySelector('.conversation > header .scan-progress').getBoundingClientRect();
        if (Math.abs(scan.bottom - header.bottom) > 2 || Math.abs(scan.width - header.width) > 2) throw new Error('Loading scan is not aligned with the full header bottom edge');
        if (!mark || !getComputedStyle(mark).animationName.includes('scan-travel')) throw new Error('Restore feedback has no motion');
        if (document.querySelectorAll('.composer-row .composer-actions .send-button').length !== 1 || document.querySelector('.composer-row .composer-actions .shortcut-keys')) throw new Error('Composer has duplicate send affordances');
        if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Restore entry did not focus the composer');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "Draft while restoring 中文");
    await browser("screenshot", join(output, "conversation-restoring.png"));
    await browser("set", "media", "dark", "reduced-motion");
    await browser(
        "eval",
        "if (getComputedStyle(document.querySelector('.conversation > header .scan-beam')).animationName !== 'none') throw new Error('Restore motion ignores reduced motion'); true"
    );
    await browser("set", "media", "dark");
    await browser("focus", "button[aria-label='Back to previous view']");
    await browser("eval", "window.completeConversationRestore(); true");
    await browser("wait", "--text", "How can I help?");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('.conversation > header .scan-progress')) throw new Error('Restore indicator did not settle');
        if (!document.activeElement.matches('button[aria-label="Back to previous view"]')) throw new Error('Restore completion stole user-selected focus');
        if (document.querySelector('[data-composer]').textContent !== 'Draft while restoring 中文') throw new Error('Restore lost the draft');
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Restored content overflows');
        if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('\\n'));
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-restored.png"));
    await _verifyLatestMessages(browser, output);
    await _verifyFeedback(browser, output);
    await browser("eval", "window.completeConversationRestore(true); true");
    await browser("wait", "--text", "How can I help?");
    await browser("screenshot", join(output, "conversation-working-alignment.png"));
    await browser(
        "eval",
        `(async () => {
        const descriptor = Object.getOwnPropertyDescriptor(document, 'visibilityState');
        Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
        document.dispatchEvent(new Event('visibilitychange'));
        await new Promise(resolve => setTimeout(resolve, 50));
        let mutations = 0;
        const observer = new MutationObserver(records => { mutations += records.length; });
        observer.observe(document.querySelector('.conversation'), {subtree: true, childList: true, characterData: true, attributes: true});
        for (let index = 0; index < 20; index++) {
            window.publishConversationFeedback(index % 2 === 1);
            await new Promise(resolve => setTimeout(resolve, 10));
        }
        observer.disconnect();
        document.documentElement.dataset.hiddenConversationMutations = String(mutations);
        if (descriptor) Object.defineProperty(document, 'visibilityState', descriptor);
        else delete document.visibilityState;
        document.dispatchEvent(new Event('visibilitychange'));
        return {hiddenConversationMutations: mutations, publications: 20};
    })()`
    );
    await browser("wait", "--text", "Reply started.");
    await browser(
        "eval",
        "if (document.documentElement.dataset.hiddenConversationMutations !== '0') throw new Error('Hidden publications still mutate the conversation DOM'); true"
    );
}

async function _verifyLatestMessages(browser: BrowserCommand, output: string): Promise<void>
{
    await browser(
        "eval",
        `(() => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        if (viewport.scrollHeight > viewport.clientHeight + 2) throw new Error('Short transcript unexpectedly overflows');
        viewport.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true }));
        viewport.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
        return true;
    })()`
    );
    await browser("wait", "--fn", "!document.querySelector('.latest-message')");
    await browser("eval", "document.querySelector('.messages').style.paddingBottom = '1200px'; true");
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return v.scrollHeight > v.clientHeight && Math.abs(v.scrollHeight - v.clientHeight - v.scrollTop) <= 2 && !document.querySelector('.latest-message'); })()"
    );
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); v.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true })); v.scrollTop = 40; return true; })()"
    );
    await browser("wait", ".latest-message");
    await browser("eval", "document.querySelector('.messages').style.removeProperty('padding-bottom'); true");
    await browser("set", "viewport", "960", "720");
    await browser(
        "eval",
        `(() => {
        const transcript = document.querySelector('.transcript').getBoundingClientRect();
        const header = document.querySelector('.conversation header').getBoundingClientRect();
        const composer = document.querySelector('.composer-row').getBoundingClientRect();
        const bar = document.querySelector('.conversation-status-bar').getBoundingClientRect();
        if (Math.abs(transcript.top - header.bottom) > 1 || bar.top < composer.top - 1 || bar.bottom > composer.bottom + 1) throw new Error('Context status bar is not docked inside the composer');
        if (!document.querySelector('.conversation-status-bar [role=combobox]')) throw new Error('Model switch is missing from the bottom status bar');
        const message = document.querySelector('article[data-role=user]');
        if (message.getBoundingClientRect().width > transcript.width * .6) throw new Error('Short user input still fills the transcript width');
        if (getComputedStyle(message.querySelector('.text-document')).fontFamily.includes('monospace')) throw new Error('Conversation prose still uses a code font');
        if (document.querySelector('.messages').getBoundingClientRect().width > 768) throw new Error('Expanded transcript has no reading-width limit');
        return true;
    })()`
    );
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return v.scrollHeight <= v.clientHeight + 2 && !document.querySelector('.latest-message'); })()"
    );
    await browser("eval", "document.querySelector('.messages').style.paddingBottom = '1200px'; true");
    await browser(
        "wait",
        "--fn",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); return v.scrollHeight > v.clientHeight && Math.abs(v.scrollHeight - v.clientHeight - v.scrollTop) <= 2; })()"
    );
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); v.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true })); v.scrollTop = 40; return true; })()"
    );
    await browser("wait", ".latest-message");
    await browser("find", "role", "button", "click", "--name", "Latest messages", "--exact");
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); v.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', shiftKey: true, bubbles: true })); v.scrollTop = 40; return true; })()"
    );
    await browser("wait", ".latest-message");
    await browser("eval", "document.querySelector('.messages').style.paddingBottom = '1400px'; true");
    await browser("wait", "200");
    await browser(
        "eval",
        "(() => { const v = document.querySelector('.conversation-scroll .scroll-viewport'); if (Math.abs(v.scrollTop - 40) > 2) throw new Error('Layout growth interrupted keyboard reading'); return true; })()"
    );
    await browser("find", "role", "button", "click", "--name", "Latest messages", "--exact");
    await browser("wait", "--fn", "!document.querySelector('.latest-message')");
    await browser("eval", "document.querySelector('.messages').style.removeProperty('padding-bottom'); true");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        await browser("screenshot", join(output, `conversation-palette-${theme}.png`));
    }
}

async function _verifyFeedback(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "window.publishConversationFeedback(false); true");
    await browser("wait", ".working-indicator");
    await browser("wait", "--text", "Recent prompt 中文");
    await browser(
        "eval",
        `(() => {
        if (document.querySelector('article[data-role=assistant]')) throw new Error('Empty assistant renders a marker row');
        const mark = getComputedStyle(document.querySelector('.working-mark'));
        if (!mark.animationName.includes('working-breathe') || mark.animationName.includes('spin')) throw new Error('Working does not use breathing feedback');
        const dot = document.querySelector('.working-mark').getBoundingClientRect();
        const label = document.querySelector('.working-label').getBoundingClientRect();
        if (Math.abs(dot.top + dot.height / 2 - label.top - label.height / 2) > .5) throw new Error('Working dot and label are not vertically centered');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "unfinished draft 中文");
    await browser("press", "ArrowUp");
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === 'Recent prompt 中文'");
    await browser("press", "ArrowUp");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[data-composer]').textContent === 'a'.repeat(17000) + 'HISTORY_END'"
    );
    await browser(
        "eval",
        "const input = document.querySelector('[data-composer]'); window.getSelection().collapse(input.querySelector('[data-lexical-text]').firstChild, 0); true"
    );
    await browser("press", "ArrowUp");
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === 'Earlier prompt 中文'");
    await browser("press", "ArrowDown");
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent.endsWith('HISTORY_END')");
    await browser("press", "ArrowDown");
    await browser("wait", "--fn", "document.querySelector('[data-composer]').textContent === 'Recent prompt 中文'");
    await browser("press", "ArrowDown");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('[data-composer]').textContent === 'unfinished draft 中文'"
    );
    await browser("fill", "[data-composer]", "first line\nsecond line");
    await browser("press", "ArrowUp");
    await browser(
        "eval",
        `(() => {
        const input = document.querySelector('[data-composer]');
        if (window.readComposerText() !== 'first line\\nsecond line' || window.getSelection().anchorOffset >= 11) throw new Error('History overrides multiline cursor navigation');
        const node = input.querySelector("[data-lexical-text]").firstChild;
        const range = document.createRange(); range.setStart(node, 0); range.setEnd(node, 4);
        window.getSelection().removeAllRanges(); window.getSelection().addRange(range);
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
        if (window.readComposerText() !== 'first line\\nsecond line') throw new Error('History overrides selected text');
        window.getSelection().collapse(node, 0);
        const composing = new KeyboardEvent('keydown', { key: 'ArrowUp', isComposing: true, bubbles: true, cancelable: true });
        input.dispatchEvent(composing);
        if (composing.defaultPrevented) throw new Error('History takes IME arrow keys');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "unfinished draft 中文");
    await browser("set", "media", "dark", "reduced-motion");
    await browser(
        "eval",
        "if (getComputedStyle(document.querySelector('.working-mark')).animationName !== 'none') throw new Error('Working ignores reduced motion'); true"
    );
    await browser("set", "media", "dark");
    await browser(
        "eval",
        `(() => {
        document.documentElement.dataset.uiActive = 'false';
        if (getComputedStyle(document.querySelector('.working-mark')).animationPlayState !== 'paused') throw new Error('Hidden working feedback keeps animating');
        document.documentElement.dataset.uiActive = 'true';
        window.publishConversationFeedback(true);
        return true;
    })()`
    );
    await browser("wait", "--text", "Reply started.");
    await browser(
        "eval",
        "if (document.querySelectorAll('article[data-role=assistant]').length !== 1) throw new Error('First response text duplicates its row'); true"
    );
    await browser("screenshot", join(output, "conversation-working.png"));
}
