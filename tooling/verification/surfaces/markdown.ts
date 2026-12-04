import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Verify real Markdown components, safe content and stable streamed nodes.
 * @param browser Owned headless Chromium session
 * @param output Screenshot directory
 */
export async function verifyMarkdown(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("wait", ".markdown-body h1");
    await browser(
        "eval",
        String.raw`(() => {
        if (!document.querySelector('table') || !document.querySelector('strong') || !document.querySelector('blockquote')) throw Error('Missing Markdown structure');
        if (window.markdownExecuted || document.querySelector('.markdown-body script')) throw Error('HTML executed');
        if ([...document.querySelectorAll('.markdown-body a')].some(a => a.href.startsWith('javascript:'))) throw Error('Unsafe link');
        if (!document.querySelector('.markdown-body').textContent.includes('& entities.')) throw Error('Entities are not decoded');
        if (![...document.querySelectorAll('strong')].some(node => node.textContent.trim() === '开服前检查 PoB 的装备依赖。')) throw Error('CJK emphasis regression');
        if (document.querySelectorAll('.markdown-body input[type=checkbox]').length !== 2 || !document.querySelector('del') || !document.querySelector('ol') || !document.querySelector('ul')) throw Error('Missing coverage structure');
        window.imageRect = document.querySelector('.message-image').getBoundingClientRect().toJSON();
        return true;
    })()`
    );
    await browser(
        "eval",
        "window.linkWeight = getComputedStyle(document.querySelector('.markdown-body a')).fontWeight; true"
    );
    await browser("hover", ".markdown-body a");
    await browser(
        "eval",
        "const linkStyle = getComputedStyle(document.querySelector('.markdown-body a')); if (linkStyle.textDecorationThickness !== '1px' || linkStyle.fontWeight !== window.linkWeight) throw Error('Link hover became heavier'); true"
    );
    await browser("eval", "document.querySelector('.message-image').scrollIntoView(); true");
    await browser(
        "wait",
        "--fn",
        "document.querySelector('.message-image img')?.complete && document.querySelector('.message-image img')?.naturalWidth > 0"
    );
    await browser(
        "eval",
        String.raw`(() => {
        const rect = document.querySelector('.message-image').getBoundingClientRect();
        if (Math.abs(rect.height - window.imageRect.height) > .5) throw Error('Image changed reserved height');
        document.querySelector('.message-image img').dispatchEvent(new Event('error'));
        return true;
    })()`
    );
    await browser("wait", "--fn", "!document.querySelector('.message-image').querySelector('img')");
    await browser(
        "eval",
        String.raw`(() => {
        if (Math.abs(document.querySelector('.message-image').getBoundingClientRect().height - window.imageRect.height) > .5) throw Error('Failed image shifted layout');
        window.setMarkdown('# Stable heading\n\nSelected paragraph.\n\nStreaming **partial', true);
        return true;
    })()`
    );
    await browser("wait", "--text", "Selected paragraph.");
    await browser(
        "eval",
        String.raw`(() => {
        window.stableHeading = document.querySelector('h1');
        window.stableParagraph = document.querySelector('.markdown-body p');
        const range = document.createRange(); range.selectNodeContents(window.stableParagraph);
        getSelection().removeAllRanges(); getSelection().addRange(range);
        window.markdownSelection = getSelection().toString();
        if (!window.markdownSelection.includes("Selected paragraph.")) throw Error("Selection fixture failed");
        window.appendMarkdown(' text**\n\nMore content.'); return true;
    })()`
    );
    await browser("wait", "--text", "More content.");
    await browser(
        "eval",
        String.raw`(() => {
        if (document.querySelector('h1') !== window.stableHeading || document.querySelector('.markdown-body p') !== window.stableParagraph) throw Error('Completed nodes replaced');
        if (getSelection().toString() !== window.markdownSelection) throw Error('Streaming lost text selection: ' + JSON.stringify({before:window.markdownSelection,after:getSelection().toString()}));
        window.setMarkdown('# Long reply\n\n' + 'A stable paragraph.\n\n'.repeat(1500) + 'END_OF_LONG_REPLY'); return true;
    })()`
    );
    await browser("wait", "--text", "Long reply");
    for (let index = 0; index < 5; index++)
    {
        await browser("eval", "document.querySelector('.fixture-scroll').scrollTop = 1e8; true");
        await browser("wait", "200");
    }
    await browser("wait", "--text", "END_OF_LONG_REPLY");
    await browser(
        "eval",
        String.raw`(async () => {
        Object.defineProperty(document, 'visibilityState', {configurable:true, value:'hidden'});
        document.dispatchEvent(new Event('visibilitychange'));
        await new Promise(resolve => setTimeout(resolve, 100));
        const post = Worker.prototype.postMessage; let requests = 0;
        Worker.prototype.postMessage = function(...args) { requests++; return post.apply(this,args); };
        try {
            for(let index=0;index<30;index++) {
                window.setMarkdown('# Hidden update ' + index, true);
                await new Promise(resolve => setTimeout(resolve, 8));
            }
            if(requests) throw Error('Hidden UI continued worker requests: ' + requests);
        } finally {
            Worker.prototype.postMessage = post;
            delete document.visibilityState;
            document.dispatchEvent(new Event('visibilitychange'));
        }
        return true;
    })()`
    );
    await browser("wait", "--text", "Hidden update 29");

    await browser(
        "eval",
        `window.setMarkdown(${
            JSON.stringify(
                "| 补丁 | 主要改动 | 实际影响 |\n|---|---|---|\n| **3.30.0b** | Covetous Shrine 不再让玩家承受额外伤害；修复传送门、聊天等问题 | 移掉一个额外受伤来源，没有全面提升掉落 |\n| **Hotfix 1** | 修复 Damage taken Recouped as Life 完全不恢复生命；修复宝石效果 | 依赖 Recoup 的角色之前确实存在防御失效 |"
            )
        }); true`
    );
    await browser("wait", "--text", "Hotfix 1");
    for (const width of [720, 360])
    {
        await browser("set", "viewport", String(width), "640");
        await browser(
            "eval",
            `(() => {
            for (const cell of document.querySelectorAll('tbody tr td:first-child')) {
                const text = document.createTreeWalker(cell.querySelector('strong'), NodeFilter.SHOW_TEXT).nextNode();
                const word = text.textContent.split(' ')[0];
                const range = document.createRange();
                range.setStart(text, 0); range.setEnd(text, word.length);
                if (range.getClientRects().length !== 1) throw Error('Table identifier split across lines: ' + word);
            }
            if (document.documentElement.scrollWidth > innerWidth) throw Error('Table overflows page');
            return true;
        })()`
        );
        await browser("screenshot", join(output, `markdown-table-${width}.png`));
    }

    await browser("eval", "window.testMarkdownFailure(true); true");
    await browser("wait", "--text", "FAILED_RAW_TEXT");
    await browser(
        "eval",
        "if (!document.body.textContent.includes('BEFORE_FAILURE') || !document.body.textContent.includes('AFTER_FAILURE')) throw Error('Renderer failure hid neighboring content'); true"
    );
    await browser("eval", "window.testMarkdownFailure(false); true");
    await browser("wait", "--text", "RECOVERED_NODE");

    await browser(
        "eval",
        "window.setMarkdown('# Markdown 中文\\n\\nA **bold** paragraph.\\n\\n| Name | Value |\\n|---|---|\\n| Alpha | 42 |\\n\\n```ts\\nconst answer = 42;\\n```'); true"
    );
    await browser("wait", "table");
    await browser("eval", "document.querySelector('.fixture-scroll').scrollTop = 0; true");
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        await browser("screenshot", join(output, `markdown-${theme}.png`));
    }
    await browser("set", "viewport", "360", "640");
    await browser(
        "eval",
        "if(document.documentElement.scrollWidth > innerWidth) throw Error('Markdown overflows viewport'); true"
    );
    await browser("screenshot", join(output, "markdown-narrow.png"));
}
