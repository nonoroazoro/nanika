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

    await browser(
        "eval",
        `window.setMarkdown(${
            JSON.stringify(
                "| 优先级 | 接下来做什么 | 为什么适合你 |\n|---|---|---|\n| **1. 主刷穿越，做备用六连胸** | 留能穿、能配色的六连，进腐败之地赌 +2 插槽中持续时间宝石等级。保留身上这件，候选胸先在 PoB 里换上检查防御。 | 你的胸甲同时插了 21 级腐化潮和 21 级收割·屠戮，两颗都吃这条 +2。但旧胸还给了 +2% 最大火抗、三抗、7% 攻击格挡，一件底子太差的 +2 胸可能只适合打王换装。 |\n| **2. 副手练赋予，目标 4 级** | 胸里现在是 3 级，副手已有一颗 1 级。把副手那颗练到 3 级再瓦，有多余副本就替换副手重复练的雷霆之捷。 | 这是最干净的伤害升级：同一孔位让两个主技能各升一级，不动抗性、保留或格挡。你主技能本身已经是 21 级，胸甲和赋予才是下一档宝石等级的来源。 |"
            )
        }); true`
    );
    await browser("wait", "--text", "为什么适合你");
    await browser("set", "viewport", "720", "640");
    await browser(
        "eval",
        `(() => {
        const scroll = document.querySelector('.table-scroll');
        const table = scroll.querySelector('table');
        const firstCell = table.querySelector('tbody tr td:first-child').getBoundingClientRect();
        if (firstCell.width < 120) throw new Error('CJK priority column was crushed: ' + firstCell.width);
        if (table.scrollWidth > scroll.clientWidth + 1) throw new Error('Weighted 3-column table overflowed wrapper at 720px: ' + table.scrollWidth + ' > ' + scroll.clientWidth);
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('CJK table overflows page');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "markdown-cjk-table-720.png"));

    await browser(
        "eval",
        `window.setMarkdown(${
            JSON.stringify(
                "| 地区 | 图表整体 WAU | 图表事件中 `tool_name` 含 `replay` 的 UV | 客户端执行过 `tea replay` 的 UV |\n| :--- | ---: | ---: | ---: |\n| CN | 3,359 | 0 | **30** |\n| SG | 975 | 0 | **22** |"
            )
        }); true`
    );
    await browser("wait", "--text", "tea replay");
    await browser("set", "viewport", "768", "640");
    await browser(
        "eval",
        `(() => {
        const scroll = document.querySelector('.table-scroll');
        const table = scroll.querySelector('table');
        const codes = [...table.querySelectorAll('th code')].map(node => node.textContent);
        if (JSON.stringify(codes) !== JSON.stringify(['tool_name', 'replay', 'tea replay'])) {
            throw new Error('Header code nodes contain stray whitespace: ' + JSON.stringify(codes));
        }
        const headerHeights = [...table.querySelectorAll('th')].map(node => node.getBoundingClientRect().height);
        const maxHeight = Math.max(...headerHeights);
        const minHeight = Math.min(...headerHeights);
        if (maxHeight > 40 || maxHeight - minHeight > 1) {
            throw new Error('Metric table headers wrapped or misaligned at 768px: ' + JSON.stringify(headerHeights));
        }
        if (table.scrollWidth > scroll.clientWidth + 1) throw new Error('Metric table overflowed wrapper at 768px: ' + table.scrollWidth + ' > ' + scroll.clientWidth);
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Metric table overflows page at 768px');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "markdown-metric-table-768.png"));

    await browser("set", "viewport", "560", "640");
    await browser(
        "eval",
        `(() => {
        const table = document.querySelector('.table-scroll table');
        const headerHeights = [...table.querySelectorAll('th')].map(node => node.getBoundingClientRect().height);
        if (Math.max(...headerHeights) <= 40) {
            throw new Error('Expected metric table headers to wrap at 560px: ' + JSON.stringify(headerHeights));
        }
        if (getComputedStyle(table.querySelector('th')).verticalAlign !== 'bottom') {
            throw new Error('Expected bottom-aligned wrapped table headers');
        }
        if (document.documentElement.scrollWidth > innerWidth) throw new Error('Metric table overflows page at 560px');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "markdown-metric-table-560.png"));
    await browser("set", "viewport", "720", "640");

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
