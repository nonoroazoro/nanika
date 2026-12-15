import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/** Verify stable geometry and source identities while scrolling and navigating complete history. */
export async function verifyContinuousTranscript(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("set", "viewport", "1280", "900");
    await browser("set", "media", "light", "no-preference");
    const captures: Array<{ items: unknown[]; name: string; }> = [{
        name: "dense-history",
        items: Array.from({ length: 800 }, (_, index) => ({
            id: `continuous-${index}`,
            role: ["user", ...Array(78).fill("tool"), "assistant"][index % 80],
            text: index % 80 === 0
                ? `Question ${index}`
                : `## Record ${index}\n\n${"Continuous Markdown paragraph. ".repeat(20)}`,
            details: {
                activity: index % 80 !== 0 && index % 80 !== 79,
                turnId: `turn-${Math.floor(index / 80)}`,
                timestamp: null,
                durationMs: null,
                turnDurationMs: null,
                summary: null,
                attachments: []
            }
        }))
    }];
    captures.push({
        name: "wide-outline",
        items: Array.from({ length: 2_000 }, (_, index) =>
        {
            if (index % 2 !== 0)
            {
                return { id: `wide-${index}`, role: "assistant", text: `Answer ${index / 2}` };
            }
            const questionNumber = index / 2;
            const suffix = questionNumber % 2 === 0 && questionNumber !== 999
                ? " 补充长中文问题文本用于验证多行高度估算与高亮对齐"
                : "";
            return {
                id: `wide-${index}`,
                role: "user",
                text: `Unique question ${questionNumber}${suffix}`
            };
        })
    });
    for (const [index, capture] of (process.env.NANIKA_BROWSER_FIXTURES ?? "").split(":").filter(Boolean).entries())
    {
        captures.push({ name: `native-${index}`, items: await Bun.file(capture).json() });
    }
    for (const { name, items } of captures)
    {
        // Finish the previous dataset's deliberate jump before replacing its source.
        await browser("wait", "400");
        await browser("eval", "window.captureSource = ''; true");
        const serialized = JSON.stringify(items);
        for (let offset = 0; offset < serialized.length; offset += 32_000)
        {
            await browser(
                "eval",
                `window.captureSource += ${JSON.stringify(serialized.slice(offset, offset + 32_000))}; true`
            );
        }
        await browser(
            "eval",
            `(async () => {
                window.publishContinuousTranscript(JSON.parse(window.captureSource));
                delete window.captureSource;
                const gaps=[];
                const geometry=[];
                for(let frame=0;frame<90;frame++) {
                    await new Promise(resolve=>requestAnimationFrame(()=>setTimeout(resolve,0)));
                    const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
                    gaps.push(Math.round(viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop));
                    if(frame<5) geometry.push({top:viewport.scrollTop,height:viewport.scrollHeight,client:viewport.clientHeight,
                        rows:[...document.querySelectorAll('.message-log > .virtual-list > .virtual-row')].map(row=>({key:row.dataset.rowKey,min:row.style.minHeight,height:row.getBoundingClientRect().height,content:row.firstElementChild.getBoundingClientRect().height})),
                        loading:document.querySelectorAll('[data-source-loading=true]').length});
                }
                if(gaps.slice(1).some(gap=>Math.abs(gap)>2)) throw Error('Entry repeatedly lost its bottom anchor: '+JSON.stringify({gaps,geometry}));
                return JSON.stringify({entryGaps:gaps});
            })()`
        );
        if (process.env.NANIKA_TRANSCRIPT_ENTRY_ONLY === "1")
        {
            continue;
        }
        // Revealing the current question must survive virtual row measurements on opening.
        await browser("click", ".question-rail");
        await browser("wait", ".question-filter");
        await browser("wait", "400");
        await browser(
            "eval",
            `(() => {
            const row = document.querySelector('.question-entry[data-highlighted="true"]');
            const currentRow = document.querySelector('.question-entry[aria-current="location"]');
            const viewport = document.querySelector('.question-list .scroll-viewport').getBoundingClientRect();
            const input = document.querySelector('.question-filter').getBoundingClientRect();
            const bounds = row?.getBoundingClientRect();
            if (!row || row !== currentRow || !bounds || bounds.top < input.bottom - 1 || bounds.bottom > viewport.bottom + 1)
                throw Error('Opening outline did not fully reveal the current question');
            const highlight = document.querySelector('.question-directory .selection-highlight');
            const hRect = highlight?.getBoundingClientRect();
            const opacity = highlight ? Number(getComputedStyle(highlight).opacity) : 0;
            if (
                !hRect || opacity < 0.99
                || Math.abs(hRect.left - bounds.left) > 1.5
                || Math.abs(hRect.top - bounds.top) > 1.5
                || Math.abs(hRect.width - bounds.width) > 1.5
                || Math.abs(hRect.height - bounds.height) > 1.5
            )
                throw Error('Opening outline selection highlight misaligned: ' + JSON.stringify({ bounds, hRect, opacity }));
            return true;
        })()`
        );
        await browser("press", "Escape");
        await browser("wait", "200");
        await browser("wait", "--fn", "document.querySelectorAll('.message-body .markdown-body').length > 0");
        await browser(
            "eval",
            `(async () => {
            const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
            let height = 0, stable = 0;
            for (let frame = 0; frame < 600 && stable < 30; frame++) {
                await new Promise(requestAnimationFrame);
                stable = viewport.scrollHeight === height ? stable + 1 : 0;
                height = viewport.scrollHeight;
            }
            if(stable < 30) throw Error('Transcript never settled');
            window.continuousNodes = [...document.querySelectorAll('article[data-message-id]')];
            window.continuousRail = document.querySelectorAll('.rail-mark').length;
            window.continuousHeight = viewport.scrollHeight;
            return true;
        })()`
        );
        await browser(
            "eval",
            `(async () => {
                const conversation=document.querySelector('.conversation');
                const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
                const width=conversation.getBoundingClientRect().width;
                for(let step=0;step<=12;step++) {
                    conversation.style.width=(width-180*Math.sin(step/12*Math.PI))+'px';
                    await new Promise(requestAnimationFrame);
                    await new Promise(requestAnimationFrame);
                    const gap=viewport.scrollHeight-viewport.clientHeight-viewport.scrollTop;
                    if(Math.abs(gap)>2) throw Error('Resize lost bottom anchor: '+gap);
                }
                conversation.style.width='';
                return true;
            })()`
        );
        await browser(
            "eval",
            `JSON.stringify({capture: ${
                JSON.stringify(name)
            }, records: ${items.length}, mountedMessages: document.querySelectorAll('article[data-message-id]').length, elements: document.querySelector('.message-log').querySelectorAll('*').length})`
        );
        if (process.env.NANIKA_TRANSCRIPT_MEASURE_ONLY === "1")
        {
            return;
        }
        if (name === "dense-history")
        {
            // Slowly scroll upward through unmeasured Markdown rows and verify above-anchor
            // height settlements compensate scrollTop in the same frame without visual jumps.
            await browser("mouse", "move", "640", "450");
            for (let step = 0; step < 12; step++)
            {
                await browser(
                    "eval",
                    `(() => {
                    const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
                    if (!viewport) throw new Error('Missing transcript viewport');
                    const vpRect = viewport.getBoundingClientRect();
                    const visible = [...viewport.querySelectorAll('article[data-message-id]')]
                        .map(node => ({ id: node.dataset.messageId, box: node.getBoundingClientRect() }))
                        .filter(entry => entry.box.height > 0 && entry.box.bottom > vpRect.top + 4 && entry.box.top < vpRect.bottom - 4);
                    if (visible.length === 0) {
                        throw new Error('Missing visible Markdown anchor before upward scroll on step ${step}');
                    }
                    window.slowScrollAnchor = { id: visible[0].id, beforeTop: visible[0].box.top, beforeScrollTop: viewport.scrollTop };
                    return true;
                })()`
                );
                await browser("mouse", "wheel", "-180");
                await browser(
                    "eval",
                    `(async () => {
                    const anchor = window.slowScrollAnchor;
                    const tops = [];
                    for (let frame = 0; frame < 10; frame++) {
                        await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
                        const node = anchor?.id
                            ? document.querySelector('article[data-message-id="' + anchor.id + '"]')
                            : null;
                        if (node) tops.push(node.getBoundingClientRect().top);
                    }
                    if (tops.length === 0) {
                        throw new Error('Visible Markdown anchor missing after upward scroll on step ${step}: ' + JSON.stringify(anchor));
                    }
                    for (let index = 1; index < tops.length; index++) {
                        if (Math.abs(tops[index] - tops[index - 1]) > 2) {
                            throw Error('Visible Markdown jumped between frames during upward scroll: ' + JSON.stringify({ step: ${step}, anchor, tops }));
                        }
                    }
                    if (anchor && anchor.beforeScrollTop >= 180) {
                        const expected = anchor.beforeTop + 180;
                        const finalTop = tops.at(-1);
                        if (Math.abs(finalTop - expected) > 2) {
                            throw Error('Visible Markdown drifted uncompensated during upward scroll: ' + JSON.stringify({ step: ${step}, anchor, expected, finalTop, tops }));
                        }
                    }
                    return true;
                })()`
                );
            }
        }
        for (const fraction of [0, 0.25, 0.75, 1, 0.5, 0, 1, 0.4, 0.8, 0.2])
        {
            await browser(
                "eval",
                `(async () => {
                const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
                viewport.dispatchEvent(new WheelEvent('wheel', {deltaY: -100, bubbles: true}));
                viewport.scrollTop = (viewport.scrollHeight - viewport.clientHeight) * ${fraction};
                for(let frame=0;frame<45;frame++) await new Promise(requestAnimationFrame);
                const top = viewport.scrollTop;
                for(let frame=0; frame<12; frame++) {
                    await new Promise(requestAnimationFrame);
                    if(Math.abs(viewport.scrollTop-top)>1) throw Error('Scroll position moved without input');
                    if(document.querySelectorAll('article[data-message-id]').length > 80) throw Error('Viewport DOM exceeded bounded residency');
                    if(document.querySelectorAll('.rail-mark').length !== window.continuousRail) throw Error('Scrolling changed outline');
                    const nodes=[...document.querySelectorAll('article[data-message-id]')];
                    if(!nodes.length) throw Error('Viewport lost all messages');
                }
                return true;
            })()`
            );
        }
        if (process.env.NANIKA_NAVIGATION_RECORD === "1" && name !== "native-1")
        {
            for (const theme of ["light", "dark"])
            {
                await browser("set", "media", theme, "no-preference");
                await browser("record", "start", join(output, `navigation-${name}-${theme}.mp4`), "--fps", "60");
                await browser("mouse", "move", "700", "400");
                for (const delta of [180, 180, 180, 180, -180, -180, -180, -180, 1600, -1200, 1800, -1800])
                {
                    await browser("mouse", "wheel", String(delta));
                    await browser("wait", Math.abs(delta) < 1000 ? "180" : "40");
                }
                await browser(
                    "eval",
                    `(async () => {
                    const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
                    const initial=viewport.scrollTop;
                    let previous=initial;
                    let moved=0;
                    for(const direction of [1,-1,1,-1]) {
                        for(let frame=0;frame<60;frame++) {
                            viewport.dispatchEvent(new WheelEvent('wheel',{deltaY:direction*120,bubbles:true}));
                            viewport.scrollTop+=direction*120;
                            await new Promise(requestAnimationFrame);
                            moved+=Math.abs(viewport.scrollTop-previous);
                            previous=viewport.scrollTop;
                        }
                    }
                    if(moved<1000) throw Error('Recorded scenario did not actually scroll');
                    return JSON.stringify({recordedTravel:moved});
                })()`
                );
                await browser("wait", "350");
                await browser("screenshot", join(output, `navigation-${name}-${theme}.png`));
                await browser("record", "stop");
                await browser("set", "viewport", "920", "680");
                await browser("screenshot", join(output, `navigation-${name}-${theme}-narrow.png`));
                await browser("set", "viewport", "1280", "900");
            }
            await browser("set", "media", "light", "no-preference");
        }
        if (name === "native-0" || name === "dense-history")
        {
            await browser(
                "eval",
                `(async () => {
                const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
                const positions=new Map([...document.querySelectorAll('.rail-mark')].map(mark=>[mark.dataset.questionId,mark.getBoundingClientRect().top]));
                let maximumMovement=0;
                for(const direction of [1,-1]) {
                    for(let frame=0;frame<120;frame++) {
                        viewport.dispatchEvent(new WheelEvent('wheel',{deltaY:direction*180,bubbles:true}));
                        viewport.scrollTop+=direction*180;
                        await new Promise(requestAnimationFrame);
                        for(const mark of document.querySelectorAll('.rail-mark')) {
                            const original=positions.get(mark.dataset.questionId);
                            if(original===undefined) throw Error('Short conversation replaced a gray mark');
                            maximumMovement=Math.max(maximumMovement,Math.abs(mark.getBoundingClientRect().top-original));
                        }
                    }
                }
                if(maximumMovement>.01) throw Error('Short conversation gray rail moved while scrolling: '+maximumMovement);
                return JSON.stringify({grayRailMaximumMovement:maximumMovement,marks:positions.size});
            })()`
            );
        }
        if (name === "wide-outline")
        {
            await browser(
                "eval",
                `(async () => {
                const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
                const edge = viewport.getBoundingClientRect().top;
                const questions = [...document.querySelectorAll('article[data-role="user"]')]
                    .filter(node => node.getBoundingClientRect().top > edge + 50).slice(0, 4);
                if (questions.length < 4) throw Error('Missing consecutive question fixture');
                let previous = null;
                let previousPosition = -Infinity;
                const selected = [];
                for (const question of questions) {
                    const id = question.dataset.messageId;
                    const original = document.querySelector('.rail-mark[data-question-id="'+id+'"]');
                    if (original && new DOMMatrix(getComputedStyle(original).transform).m11 > 1.01) throw Error("Upcoming gray mark is already expanded");

                    viewport.dispatchEvent(new WheelEvent('wheel', {deltaY: 100, bubbles: true}));
                    viewport.scrollTop += question.getBoundingClientRect().top - edge - 31;
                    let priorLocal = new Map();
                    for (let frame = 0; frame < 25; frame++) {
                        await new Promise(requestAnimationFrame);
                        const nextLocal=new Map();
                        const selectedIndex=Number(id.slice(5))/2;
                        for(const mark of document.querySelectorAll('.rail-mark')) {
                            const question=Number(mark.dataset.questionId.slice(5))/2;
                            if(Math.abs(question-selectedIndex)>4) continue;
                            const y=mark.getBoundingClientRect().top;
                            const prior=priorLocal.get(question);
                            if(prior!==undefined && y>prior+.1) throw Error('Local gray mark reversed during forward selection: '+JSON.stringify({question,prior,y}));
                            nextLocal.set(question,y);
                        }
                        priorLocal=nextLocal;
                    }
                    const marker = document.querySelector('.rail-mark.current');
                    if (!marker || marker.dataset.questionId !== id) throw Error('Rail selected a different question: '+id);
                    if (original && marker !== original) throw Error('Rail slot was replaced instead of animated');
                    if (Math.abs(new DOMMatrix(getComputedStyle(marker).transform).m11 - 1.5) > 0.01) throw Error('Active gray mark did not expand');
                    if (Number(getComputedStyle(marker, '::after').opacity) < 0.99) throw Error('Active gray mark did not turn blue');
                    if (previous && previous !== marker && previous.isConnected && new DOMMatrix(getComputedStyle(previous).transform).m11 > 1.01) throw Error('Previous mark did not contract');
                    if (document.querySelectorAll('.rail-mark').length !== 48 || document.querySelector('.rail-current')) throw Error('Unexpected independent or unbounded rail');
                    const index = Number(id.slice(5)) / 2;
                    for (let nearby = index - 4; nearby <= index + 4; nearby++) {
                        if (!document.querySelector('.rail-mark[data-question-id="wide-'+nearby*2+'"]')) throw Error('Local question was compressed');
                    }
                    const localMarks = [...document.querySelectorAll('.rail-mark')].filter(mark => Math.abs(Number(mark.dataset.questionId.slice(5))/2-index)<=4);
                    for(let local=1;local<localMarks.length;local++) {
                        const gap=localMarks[local].getBoundingClientRect().top-localMarks[local-1].getBoundingClientRect().top;
                        if(Math.abs(gap-8)>.1) throw Error('Nearby marks changed their full spacing: '+gap);
                    }
                    if (previous && marker.getBoundingClientRect().top <= previousPosition) throw Error("Advancing question did not advance blue position");
                    previousPosition = marker.getBoundingClientRect().top;
                    selected.push(id);
                    previous = marker;
                }
                const fastScroll = [];
                for (const direction of [1, -1]) {
                    for(let settle=0;settle<25;settle++) await new Promise(requestAnimationFrame);
                    let previousIndex = Number(document.querySelector('.rail-mark.current').dataset.questionId.slice(5)) / 2;

                    const blueCenter=()=>{
                        const marks=[...document.querySelectorAll('.rail-mark')].map(mark=>({top:mark.getBoundingClientRect().top,opacity:Number(getComputedStyle(mark,'::after').opacity)}));
                        const total=marks.reduce((sum,mark)=>sum+mark.opacity,0);
                        return total ? marks.reduce((sum,mark)=>sum+mark.top*mark.opacity,0)/total : null;
                    };
                    let previousBlue=blueCenter();
                    for (let frame = 0; frame < 60; frame++) {
                        viewport.dispatchEvent(new WheelEvent('wheel', {deltaY: direction * 260, bubbles: true}));
                        viewport.scrollTop += direction * 260;
                        await new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
                        const marker = document.querySelector('.rail-mark.current');
                        const index = Number(marker.dataset.questionId.slice(5)) / 2;
                        const top = marker.getBoundingClientRect().top;
                        if (direction * (index - previousIndex) < 0) throw Error('Current question reversed during fast scroll: '+JSON.stringify({direction,frame,index,previousIndex}));

                        const blue=blueCenter();
                        if(blue!==null && previousBlue!==null && direction*(blue-previousBlue)<-.5) throw Error('Visible blue trail reversed: '+JSON.stringify({direction,frame,blue,previousBlue,index,previousIndex,top}));
                        previousBlue=blue;
                        previousIndex = index;

                    }
                    fastScroll.push({direction,lastQuestion:previousIndex});
                }
                return JSON.stringify({consecutiveGrayMarks: selected,fastScroll});
            })()`
            );
        }
        await browser("screenshot", join(output, `rail-${name}.png`));
        await browser("click", ".question-rail");
        await browser("wait", ".question-entry");
        for (const index of [0, 3, 1, 5, 2])
        {
            await browser(
                "eval",
                `(async () => {
                const entries=[...document.querySelectorAll('.question-entry')];
                const entry=entries[Math.min(${index}, entries.length-1)];
                const text=entry.textContent.trim();
                const viewport=document.querySelector('.conversation-scroll .scroll-viewport');
                const initial=viewport.scrollTop;
                const positions=[initial];
                entry.click();
                for(let frame=0;frame<35;frame++) {
                    await new Promise(requestAnimationFrame);
                    positions.push(viewport.scrollTop);
                }
                const final=positions.at(-1);
                if(Math.abs(final-initial)>100) {
                    const intermediate=new Set(positions.filter(value=>Math.abs(value-initial)>1 && Math.abs(value-final)>1).map(Math.round));
                    if(intermediate.size<3) throw Error('Navigation teleported instead of animating: '+JSON.stringify(positions));
                }
                const target=document.querySelector('article.question-highlight');
                if (!target) throw Error('Navigation destination did not mount or highlight');
                const box=target.getBoundingClientRect();
                const visible=viewport.getBoundingClientRect();
                if(box.bottom<=visible.top || box.top>=visible.bottom) throw Error('Navigation destination is outside the viewport');
                const selected=document.querySelector('.question-entry[aria-current="location"]');
                if(!selected || selected.textContent.trim()!==text) throw Error('Navigation selected a different question: ' + JSON.stringify({expected: text, actual: selected?.textContent?.trim(), mounted:[...document.querySelectorAll('article[data-role="user"]')].map(node=>node.dataset.messageId)}));
                if(document.querySelectorAll('.rail-mark').length!==window.continuousRail) throw Error('Navigation changed outline');
                if(!document.querySelector('article[data-message-id]')) throw Error('Navigation left an empty viewport');
                return true;
            })()`
            );
        }
        if (name === "wide-outline")
        {
            await browser(
                "eval",
                "if (document.querySelectorAll('.question-entry').length > 80) throw Error('Outline DOM is not bounded'); true"
            );
            await browser("fill", ".question-filter", "Unique question 999");
            await browser("wait", "--fn", "document.querySelectorAll('.question-entry').length === 1");
            await browser("wait", "400");
            await browser("click", ".question-entry");
            await browser(
                "wait",
                "--fn",
                "document.querySelector('article.question-highlight')?.textContent.includes('Unique question 999')"
            );
            await browser("fill", ".question-filter", "");
            await browser("wait", "100");
            await browser(
                "eval",
                "if (document.querySelectorAll('.question-entry').length > 80) throw Error('Clearing search mounted the entire outline'); true"
            );
            // Leave a non-bottom destination for the shared latest-message check.
            await browser("eval", "document.querySelector('.question-entry').click(); true");
            await browser("wait", "400");
        }
        await browser("screenshot", join(output, `continuous-${name}.png`));
        await browser("press", "Escape");
        if (name === "wide-outline")
        {
            await browser("wait", "--fn", "!document.querySelector('.question-directory')");
            await browser(
                "eval",
                `(async () => {
                const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
                viewport.scrollTop = Math.round((viewport.scrollHeight - viewport.clientHeight) * 0.75);
                viewport.dispatchEvent(new Event('scroll'));
                for (let frame = 0; frame < 15; frame++) await new Promise(requestAnimationFrame);
                window.hoverScrollTops = [];
                return true;
            })()`
            );
            await browser("hover", "[data-composer]");
            await browser("wait", "100");
            for (let cycle = 0; cycle < 3; cycle++)
            {
                await browser("hover", ".question-rail");
                await browser("wait", ".question-directory");
                await browser("wait", "350");
                await browser(
                    "eval",
                    `(() => {
                    const row = document.querySelector('.question-entry[data-highlighted="true"]');
                    const currentRow = document.querySelector('.question-entry[aria-current="location"]');
                    const viewportEl = document.querySelector('.question-list .scroll-viewport');
                    const viewport = viewportEl.getBoundingClientRect();
                    const input = document.querySelector('.question-filter').getBoundingClientRect();
                    const bounds = row?.getBoundingClientRect();
                    if (!row || row !== currentRow || !bounds || bounds.top < input.bottom - 1 || bounds.bottom > viewport.bottom + 1)
                        throw Error('Repeated hover cycle ${cycle} missed or clipped active question: ' + JSON.stringify({ hasRow: Boolean(row), same: row === currentRow, bounds, inputBottom: input.bottom, viewportBottom: viewport.bottom }));
                    const highlight = document.querySelector('.question-directory .selection-highlight');
                    const hRect = highlight?.getBoundingClientRect();
                    const opacity = highlight ? Number(getComputedStyle(highlight).opacity) : 0;
                    if (
                        !hRect || opacity < 0.99
                        || Math.abs(hRect.left - bounds.left) > 1.5
                        || Math.abs(hRect.top - bounds.top) > 1.5
                        || Math.abs(hRect.width - bounds.width) > 1.5
                        || Math.abs(hRect.height - bounds.height) > 1.5
                    )
                        throw Error('Repeated hover cycle ${cycle} selection highlight misaligned: ' + JSON.stringify({ bounds, hRect, opacity }));
                    window.hoverScrollTops.push(viewportEl.scrollTop);
                    return true;
                })()`
                );
                await browser("hover", "[data-composer]");
                await browser("wait", "--fn", "!document.querySelector('.question-directory')");
                await browser("wait", "100");
            }
            await browser(
                "eval",
                `(() => {
                const tops = window.hoverScrollTops;
                const drift = Math.max(...tops) - Math.min(...tops);
                if (!tops || tops.length !== 3 || drift > 2)
                    throw Error('Repeated hover drifted directory scrollTop: ' + JSON.stringify(tops));
                return true;
            })()`
            );
        }
        await browser("click", ".latest-message");
        await browser(
            "wait",
            "--fn",
            `(() => {
            const viewport = document.querySelector('.conversation-scroll .scroll-viewport');
            return viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 2 && !document.querySelector('.latest-message');
        })()`
        );
    }
    await browser(
        "eval",
        "if (window.verificationErrors.length) throw Error(window.verificationErrors.join('\\n')); true"
    );
    await browser("eval", "location.search = '?surface=launcher&state=conversation-loading'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("eval", "window.publishConversationStatus('writer'); true");
    await browser("wait", "--text", "open elsewhere");
    await browser(
        "eval",
        "if (document.querySelector('.conversation').textContent.includes('Reopen the view')) throw Error('Navigation emitted an unrelated host error'); true"
    );
}
