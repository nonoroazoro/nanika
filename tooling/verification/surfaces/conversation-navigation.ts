import { join } from "node:path";

import { verifyContinuousTranscript } from "./conversation-transcript.ts";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify real conversation anchors, non-modal reading and stable layout across navigation states.
 * @param browser Owned headless browser session
 * @param output Screenshot directory
 */
export async function verifyConversationNavigation(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("eval", "window.publishConversationFeedback(true); true");
    await browser("wait", "--text", "Recent prompt 中文");
    await browser("wait", ".question-rail");
    await browser("click", ".question-rail");
    await browser("wait", ".question-directory");
    await browser("eval", "document.querySelectorAll('.question-entry')[0].click(); true");
    await browser("wait", "article.question-highlight");
    await browser("wait", "300");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        await browser("eval", "document.querySelectorAll('.question-entry')[0].click(); true");
        await browser("wait", "200");
        await browser(
            "eval",
            `(() => {
            const body = document.querySelector('article.question-highlight > .message-body');
            if (!body || !body.textContent.trim()) throw Error('Highlighted message lost text');
            if (getComputedStyle(body).isolation !== 'isolate' || getComputedStyle(body, '::after').zIndex !== '-1') throw Error('Opaque highlight can cover message content');
            if (getComputedStyle(body, '::after').opacity !== '1') throw Error('Highlight screenshot missed visible state');
            return true;
        })()`
        );
        await browser("screenshot", join(output, `question-bubble-highlight-${theme}.png`));
    }
    await browser("set", "media", "light");
    await browser("eval", "document.querySelectorAll('.question-entry')[0].click(); true");
    await browser("wait", "300");
    await browser(
        "eval",
        `(() => {
        const first = document.querySelector('.question-entry');
        window.selectedTextColor = getComputedStyle(first).color;
        window.unselectedTextColor = getComputedStyle(document.querySelectorAll('.question-entry')[2]).color;
        window.hoverColors = [];
        let frames = 0;
        const sample = () => {
            window.hoverColors.push(getComputedStyle(first).color);
            if (++frames < 45) requestAnimationFrame(sample);
        };
        requestAnimationFrame(sample);
        return true;
    })()`
    );
    await browser("hover", ".question-entry[id$='-result-2']");
    await browser("wait", "300");
    await browser(
        "eval",
        `(async () => {
        if (window.hoverColors.some(color => color !== window.selectedTextColor)) throw Error('Selected text flickered during hover');
        const entries = Array.from(document.querySelectorAll('.question-entry'));
        if (getComputedStyle(entries[2]).color === window.unselectedTextColor) throw Error('Hover lacks foreground feedback');
        if (getComputedStyle(entries[2]).backgroundColor !== 'rgba(0, 0, 0, 0)' || getComputedStyle(entries[2], '::before').content !== 'none') throw Error('Hover painted a second background');
        const surface = document.querySelector('.question-directory .selection-highlight');
        if (!surface) throw Error('Outline does not use the shared Settings selection surface');
        const bubble = document.querySelector('article.question-highlight > .message-body');
        if (!bubble || getComputedStyle(bubble, '::after').backgroundColor !== getComputedStyle(surface).backgroundColor) throw Error('Message and navigation highlight colors differ');
        const samples = [];
        entries[2].click();
        for (let frame = 0; frame < 40; frame++) {
            await new Promise(requestAnimationFrame);
            if (getComputedStyle(entries[2]).backgroundColor !== 'rgba(0, 0, 0, 0)') throw Error('Hover background overlaps selection sweep');
            samples.push({ y: new DOMMatrix(getComputedStyle(surface).transform).m42,
                selected: entries.findIndex(entry => entry.getAttribute('aria-current') === 'location') });
        }
        if (samples.some(sample => sample.selected === 1)) throw Error('Jump retargeted the intermediate question');
        if (new Set(samples.map(sample => Math.round(sample.y))).size < 3) throw Error('Selection did not sweep continuously');
        for (let i = 1; i < samples.length; i++) {
            if (samples[i].y + .5 < samples[i - 1].y) throw Error('Selection reversed during the sweep');
        }
        if (samples.at(-1).selected !== 2) throw Error('Selection did not reach the third question');
        return true;
    })()`
    );
    await browser(
        "eval",
        `(async () => {
        const target = document.querySelectorAll('.question-entry')[1];
        target.click();
        await new Promise(resolve => setTimeout(resolve, 500));
        if (target.getAttribute('aria-selected') !== 'true') throw new Error('Settled jump selected a neighboring question');
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        viewport.dispatchEvent(new Event('scroll'));
        await new Promise(requestAnimationFrame);
        if (target.getAttribute('aria-selected') !== 'true') throw new Error('Zero-distance scroll replaced the explicit question');
        return true;
    })()`
    );
    await browser("press", "Escape");
    await browser("click", ".question-rail");
    await browser("wait", ".question-filter");
    await browser("fill", ".question-filter", "prompt");
    await browser(
        "eval",
        "window.beforeKeyboardJump=document.querySelector('.conversation-scroll .scroll-viewport').scrollTop; true"
    );
    await browser("press", "ArrowUp");
    await browser("press", "ArrowUp");
    await browser(
        "eval",
        "if(document.activeElement !== document.querySelector('.question-filter') || document.querySelector('.question-entry[aria-selected=true]') !== document.querySelector('.question-entry')) throw Error('Arrow keys did not select the first result while retaining input focus'); if(document.querySelector('.conversation-scroll .scroll-viewport').scrollTop !== window.beforeKeyboardJump) throw Error('Arrow key navigated before Enter'); true"
    );
    await browser("press", "Enter");
    await browser("wait", "article.question-highlight");
    await browser(
        "eval",
        "if(!document.querySelector('.question-directory') || document.activeElement !== document.querySelector('.question-filter')) throw Error('Enter closed the outline or moved input focus'); true"
    );
    await browser("fill", ".question-filter", "NO_MATCH_KEYBOARD");
    await browser("press", "ArrowDown");
    await browser("press", "Enter");
    await browser(
        "eval",
        "if(document.querySelector('.question-filter').getAttribute('aria-activedescendant')) throw Error('Empty results retain a keyboard target'); true"
    );
    await browser("fill", ".question-filter", "");
    await browser(
        "eval",
        `(() => {
        const input=document.querySelector('.question-filter');
        for(const properties of [{key:'Enter',isComposing:true},{key:'ArrowDown',ctrlKey:true},{key:'ArrowUp',shiftKey:true}]) {
            const event=new KeyboardEvent('keydown',{...properties,bubbles:true,cancelable:true});
            input.dispatchEvent(event);
            if(event.defaultPrevented)throw Error('Outline intercepted IME or native editing modifiers');
        }
        document.querySelector('[data-composer]').focus();
        window.outsideKeyboardSelection=document.querySelector('.question-entry[aria-selected=true]')?.id;
        return true;
    })()`
    );
    await browser(
        "eval",
        `(() => {
        const options = [...document.querySelectorAll('.question-entry')];
        const atEnd = options.at(-1)?.id === window.outsideKeyboardSelection;
        document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: atEnd ? 'ArrowUp' : 'ArrowDown', bubbles: true, cancelable: true }));
        return true;
    })()`
    );
    await browser(
        "eval",
        "if(document.querySelector('.question-entry[aria-selected=true]')?.id === window.outsideKeyboardSelection)throw Error('Open outline ignored keys outside search focus'); true"
    );
    await browser("eval", "document.querySelector('.question-entry').focus(); true");
    await browser("press", "ArrowUp");
    await browser("press", "Enter");
    await browser("wait", "article.question-highlight");
    await browser(
        "eval",
        "if(!document.querySelector('.question-directory'))throw Error('Result-focused Enter closed the outline'); true"
    );
    await browser("click", "[data-composer]");
    await browser("wait", "--fn", "!document.querySelector('.question-directory')");
    await browser(
        "eval",
        `(() => {
        const event=new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true,cancelable:true});
        document.querySelector('[data-composer]').dispatchEvent(event);
        if(event.defaultPrevented)throw Error('Closed outline still intercepts keys');
        return true;
    })()`
    );
    await browser("wait", ".latest-message");
    await browser(
        "eval",
        `(async () => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        const button = document.querySelector('.latest-message');
        const start = viewport.scrollTop;
        button.click();
        const positions = new Set();
        const deadline = performance.now() + 650;
        while (performance.now() < deadline) {
            await new Promise(requestAnimationFrame);
            const remaining = viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop;
            positions.add(Math.round(viewport.scrollTop));
            if (remaining > 2 && (!button.isConnected || Number(getComputedStyle(button.parentElement).opacity) < .95))
                throw Error('Latest arrow disappeared before reaching the bottom');
        }
        if (positions.size < 4 || viewport.scrollTop <= start) throw Error('Latest jump did not animate');
        if (viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop > 2 || document.querySelector('.latest-message'))
            throw Error('Latest arrow did not hide at the bottom');
        viewport.dispatchEvent(new WheelEvent('wheel', {deltaY: -100, bubbles: true}));
        viewport.scrollTop = 0;
        return true;
    })()`
    );
    await browser("wait", ".latest-message");
    await browser("wait", "200");
    await browser(
        "eval",
        `(async () => {
        const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
        document.querySelector('.latest-message').click();
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
        viewport.dispatchEvent(new WheelEvent('wheel', {deltaY: -100, bubbles: true}));
        const stopped = viewport.scrollTop;
        await new Promise(resolve => setTimeout(resolve, 300));
        if (Math.abs(viewport.scrollTop - stopped) > 2 || !document.querySelector('.latest-message'))
            throw Error('Wheel interruption did not retain the reading position and arrow');
        return true;
    })()`
    );
    await browser("click", ".latest-message");
    await browser("wait", "--fn", "!document.querySelector('.latest-message')");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        await browser("set", "viewport", "1000", "760");
        await browser(
            "eval",
            `(() => {
            const reading = document.querySelector('.messages').getBoundingClientRect();
            const composer = document.querySelector('footer').getBoundingClientRect();
            if (Math.abs(reading.left - composer.left - 6) > .5 || Math.abs(composer.right - reading.right - 6) > .5)
                throw Error('Composer lost optical width compensation');
            document.querySelector('[data-composer]').focus();
            window.navigationRects = ['.conversation-scroll', '.composer-row', '.messages'].map(selector => {
                const { x, y, width, height } = document.querySelector(selector).getBoundingClientRect();
                return { x, y, width, height };
            });
            return true;
        })()`
        );
        await browser("hover", ".question-rail");
        await browser("wait", ".question-directory");
        await browser(
            "eval",
            `(async () => {
            for (let frame = 0; frame < 24; frame++) {
                await new Promise(requestAnimationFrame);
                ['.conversation-scroll', '.composer-row', '.messages'].forEach((selector, index) => {
                    const rect = document.querySelector(selector).getBoundingClientRect();
                    for (const key of ['x', 'y', 'width', 'height']) {
                        if (Math.abs(rect[key] - window.navigationRects[index][key]) > .5) throw new Error('Navigation shifted ' + selector + ' ' + key);
                    }
                });
            }
            if (document.activeElement !== document.querySelector('[data-composer]')) throw new Error('Hover stole editing focus');
            if (document.querySelectorAll('.question-entry').length !== 3) throw new Error('Question directory omitted entries');
            return true;
        })()`
        );
        await browser("hover", ".question-entry[id$='-result-1']");
        await browser(
            "eval",
            `(() => {
            const rows = [...document.querySelectorAll('.question-entry')];
            const filter = document.querySelector('.question-filter');
            const bounds = filter.getBoundingClientRect();
            const scroll = document.querySelector('.question-list .scroll-viewport');
            if (Math.abs(scroll.getBoundingClientRect().top - bounds.top) > 1) throw Error('List does not extend underneath floating search');
            const panel = document.querySelector('.question-directory');
            const railRect = document.querySelector('.question-rail').getBoundingClientRect();
            const panelRect = panel.getBoundingClientRect();
            const expectedTop = Math.max(16, Math.min(railRect.top + (railRect.height - panelRect.height) / 2, innerHeight - panelRect.height - 16));
            if (Math.abs(panelRect.top - expectedTop) > 2) throw Error('Navigation panel is not vertically centered on the rail: ' + JSON.stringify({ top: panelRect.top, expectedTop }));
            const surface = getComputedStyle(panel).backgroundColor;
            const expected = matchMedia('(prefers-color-scheme: dark)').matches ? 'rgb(30, 30, 30)' : 'rgb(252, 252, 252)';
            if (surface !== expected) throw Error('Navigation panel does not use the theme window surface: ' + surface);
            const search = document.querySelector('.question-search');
            const cover = document.elementFromPoint(bounds.left + bounds.width / 2, bounds.top + bounds.height / 2);
            if (!search.contains(cover)) throw Error('Scrolling rows cover the search field');

            for (const row of rows) {
                const rect = row.getBoundingClientRect();
                if (Math.abs(rect.left-bounds.left)>1 || Math.abs(rect.right-bounds.right)>1) throw Error('Question rows and search field have different horizontal bounds');
            }
            const filterLeft = filter.getBoundingClientRect().left + parseFloat(getComputedStyle(filter).paddingLeft) + parseFloat(getComputedStyle(filter).borderLeftWidth);
            const textLeft = rows[0].querySelector('.question-excerpt').getBoundingClientRect().left;
            if (Math.abs(textLeft-filterLeft) > 1.5) throw Error('Question text does not align with Find');
            rows.forEach((row, index) => {

                const text = row.querySelector('.question-excerpt');
                const rect = text.getBoundingClientRect();
                if (Math.abs(rect.left-textLeft) > .5) throw Error('Question columns are misaligned');
                if (rect.height > parseFloat(getComputedStyle(text).lineHeight)*2+.5) throw Error('Question exceeds two lines');
                if (index && row.getBoundingClientRect().top - rows[index-1].getBoundingClientRect().bottom < 1.5) throw Error('Question hover surfaces touch');
            });
            return true;
        })()`
        );
        await browser("screenshot", join(output, `questions-${theme}.png`));
        await browser(
            "eval",
            `window.fullDirectoryHeight = document.querySelector('.question-directory').offsetHeight; window.searchHeights=[]; window.searchTops=[]; window.measureSearch=true; (() => { const sample=()=>{window.searchHeights.push(document.querySelector('.question-directory').getBoundingClientRect().height); window.searchTops.push(document.querySelector('.question-filter').getBoundingClientRect().top); if(window.measureSearch)requestAnimationFrame(sample);};requestAnimationFrame(sample);})(); true`
        );
        let capturedEmpty = false;
        for (const value of Array.from({ length: 8 }, () => ["asd", "Earlier", "", "asd", ""]).flat())
        {
            await browser("fill", ".question-filter", value);
            await browser("wait", "300");
            if (value === "")
            {
                await browser(
                    "eval",
                    "if(document.querySelector('.question-list .scroll-viewport').scrollTop !== 0 || document.querySelectorAll('.question-entry').length !== 3) throw Error('Clearing search did not restore the complete list at its start'); if(Math.abs(document.querySelector('.question-directory').offsetHeight-window.fullDirectoryHeight)>1)throw Error('Clearing search retained filtered height'); true"
                );
            }
            if (value === "asd")
            {
                await browser(
                    "eval",
                    "(() => { if(!document.querySelector('.question-results .empty-state .empty-icon svg')) throw Error('Outline does not reuse the shared empty state'); const viewport=document.querySelector('.question-list .scroll-viewport'); if(viewport.scrollHeight > viewport.clientHeight+1) throw Error('Empty results retain phantom scroll height'); const region=document.querySelector('.question-results .scroll-viewport').getBoundingClientRect(); const empty=document.querySelector('.question-results .empty-state').getBoundingClientRect(); if(Math.abs((region.top+parseFloat(getComputedStyle(document.querySelector('.question-options')).paddingTop)+region.bottom-empty.top-empty.bottom)/2)>1 || Math.abs((region.left+region.right-empty.left-empty.right)/2)>1) throw Error('Empty content is not centered in the results area'); return true; })()"
                );
                if (!capturedEmpty)
                {
                    await browser("screenshot", join(output, `questions-empty-${theme}.png`));
                    capturedEmpty = true;
                }
            }
        }
        await browser(
            "eval",
            "window.measureSearch = false; if(Math.max(...window.searchTops)-Math.min(...window.searchTops)>1)throw Error('Search field moved during filtering'); if(new Set(window.searchHeights.map(Math.round)).size<4)throw Error('Natural height changes did not animate'); true"
        );
        await browser("fill", ".question-filter", "Earlier");
        await browser("wait", "--fn", "document.querySelectorAll('.question-entry').length === 1");
        await browser(
            "eval",
            `window.jumpSamples = []; window.railSamples = []; window.sampleJump = true; (() => { const sample = () => { window.jumpSamples.push(document.querySelector('.conversation-scroll .scroll-viewport').scrollTop); document.querySelectorAll('.rail-mark').forEach(mark => window.railSamples.push(new DOMMatrixReadOnly(getComputedStyle(mark).transform).a)); if (window.sampleJump) requestAnimationFrame(sample); }; requestAnimationFrame(sample); })(); true`
        );
        await browser("click", ".question-entry");
        await browser("wait", "article.question-highlight");
        await browser(
            "eval",
            "window.sampleJump=false; if(new Set(window.jumpSamples.map(Math.round)).size < 3) throw Error('Question jump teleported instead of scrolling'); if(!window.railSamples.some(scale => scale > 1.01 && scale < 1.49)) throw Error('Rail selection did not animate'); true"
        );
        await browser(
            "eval",
            `(() => {
            const target = document.querySelector('article[data-message-id="prompt-old"]');
            const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
            if (Math.abs(target.getBoundingClientRect().top - viewport.getBoundingClientRect().top - 20) > 2) throw new Error('Wrong question position');
            if (!document.querySelector('.question-directory')) throw new Error('Question directory closed after selection');
            if (!target.classList.contains('question-highlight')) throw new Error('Jump did not highlight its question');
            target.focus({preventScroll:true});
            if (getComputedStyle(target).outlineStyle !== 'none') throw new Error('Message focus draws a border');
            const arrow = document.querySelector('.latest-message').getBoundingClientRect();
            const scrollBox = viewport.getBoundingClientRect();
            if (arrow.width > 36 || arrow.height > 36 || Math.abs((arrow.left + arrow.right) / 2 - innerWidth / 2) > 1) throw new Error('Latest arrow is not a small centered overlay');
            if (arrow.bottom > scrollBox.bottom || arrow.top < scrollBox.top) throw new Error('Latest arrow consumes a separate row');
            return true;
        })()`
        );
        await browser(
            "eval",
            `(async () => {
            const target = document.querySelector('article[data-message-id="prompt-old"]');
            const opacity = () => Number(getComputedStyle(target.querySelector('.message-body'), '::after').opacity);
            const until = performance.now() + 2500;
            while (target.classList.contains('question-highlight') && performance.now() < until) await new Promise(requestAnimationFrame);
            if (target.classList.contains('question-highlight')) throw Error('Highlight did not expire');
            await new Promise(resolve => setTimeout(resolve, 80));
            const fading = opacity();
            if (fading < .65 || fading >= 1) throw Error('Highlight disappeared abruptly: ' + fading);
            document.querySelector('.question-entry').click();
            let minimum = fading;
            const end = performance.now() + 450;
            while (performance.now() < end) { await new Promise(requestAnimationFrame); minimum = Math.min(minimum, opacity()); }
            if (minimum < fading - .05 || opacity() < .95) throw Error('Repeated navigation reset the highlight');
            return true;
        })()`
        );
        await browser("press", "Escape");
        await browser("wait", "--fn", "!document.querySelector('article.question-highlight')");
        await browser("hover", ".latest-message");
        await browser("wait", "200");
        await browser(
            "eval",
            `(() => {
            const button = document.querySelector('.latest-message');
            const surface = getComputedStyle(button.parentElement);
            if (surface.backgroundColor === 'transparent' || /rgba\\([^)]*,\\s*0(?:\\.\\d+)?\\)$/.test(surface.backgroundColor)) throw new Error('Latest surface became translucent');
            if (getComputedStyle(button).borderTopWidth !== '0px') throw new Error('Latest hover introduced a border');
            const reference = document.createElement('span');
            reference.style.backgroundColor = 'var(--surface-hovered)';
            button.parentElement.append(reference);
            const expected = getComputedStyle(reference).backgroundColor;
            reference.remove();
            if (getComputedStyle(button).backgroundColor !== expected) throw Error('Latest hover differs from shared button surface');
            return true;
        })()`
        );
        await browser("eval", "window.publishConversationFeedback(true); true");
        await browser("wait", "100");
        await browser(
            "eval",
            "if (document.querySelector('.conversation-scroll .scroll-viewport').scrollTop > 100) throw new Error('Streaming stole reading position'); true"
        );
        await browser("click", ".latest-message");
        await browser("wait", "--fn", "!document.querySelector('.latest-message')");
    }
    await browser("set", "viewport", "520", "520");
    await browser("click", ".question-rail");
    await browser("wait", ".question-directory");
    await browser(
        "eval",
        `(() => {
        const rect = document.querySelector('.question-directory').getBoundingClientRect();
        if (rect.left < 0 || rect.right > innerWidth || rect.top < 0 || rect.bottom > innerHeight) throw new Error('Directory outside narrow viewport');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "questions-narrow.png"));
    await browser("press", "Escape");
    await browser("wait", "--fn", "!document.querySelector('.question-directory')");
    await browser(
        "eval",
        "if (!document.querySelector('.conversation')) throw new Error('Closing directory navigated away'); true"
    );
    await browser("hover", "[data-composer]");
    await browser(
        "eval",
        "window.backRest = getComputedStyle(document.querySelector('button.back')).backgroundColor; true"
    );
    await browser("hover", "button.back");
    await browser("wait", "250");
    await browser(
        "eval",
        "if (getComputedStyle(document.querySelector('button.back')).backgroundColor === window.backRest) throw new Error('Back has no hover feedback'); true"
    );
    await browser("set", "media", "light", "reduced-motion");
    await browser("click", ".question-rail");
    await browser("wait", ".question-directory");
    await browser("fill", ".question-filter", "Earlier");
    await browser("click", ".question-entry");
    await browser("wait", ".latest-message");
    await browser("hover", ".latest-message");
    await browser(
        "eval",
        "if (!matchMedia('(prefers-reduced-motion: reduce)').matches) throw new Error('Reduced motion was not applied live'); if (document.querySelector('.latest-surface').getAnimations({subtree:true}).some(animation => animation.playState === 'running')) throw new Error('Latest motion continues under reduced motion'); true"
    );
    await browser("press", "Escape");
    await browser("set", "media", "light", "no-preference");
    await verifyContinuousTranscript(browser, output);
}
