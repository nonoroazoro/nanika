import { join } from "node:path";

import type { BrowserCommand } from "../BrowserCommand.ts";

/**
 * Exercise the actual conversation read lane across streaming revisions and transport chunks.
 * @param browser Owned browser session
 * @param output Screenshot directory
 */
export async function verifyConversationMarkdown(browser: BrowserCommand, output: string): Promise<void>
{
    await browser("eval", "location.search = '?surface=launcher&state=conversation'; true");
    await browser("wait", "input[aria-label='Search for apps and commands']");
    await browser("press", "Enter");
    await browser("wait", "[data-composer]");
    await browser("wait", "--text", "How can I help?");
    await browser(
        "eval",
        `(() => {
        if (!document.querySelector('article[data-role=assistant] .markdown-body p')) throw Error('Assistant not rendered through Markdown');
        window.chatMarkdownNode = document.querySelector('article[data-role=assistant] .markdown-body p');
        return true;
    })()`
    );
    await browser("fill", "[data-composer]", "Long reply");
    await browser("press", "Enter");
    await browser("wait", "--text", "LONG_REPLY_READY");
    await browser(
        "eval",
        "if (window.chatMarkdownNode !== document.querySelector('article[data-role=assistant] .markdown-body p')) throw Error('Streaming replaced the first paragraph'); true"
    );
    await browser("fill", "[data-composer]", "Continue long reply");
    await browser("press", "Enter");
    await browser("wait", "--text", "LONG_REPLY_EXTENDED");
    await browser(
        "eval",
        `(() => {
        if (window.chatMarkdownNode !== document.querySelector('article[data-role=assistant] .markdown-body p')) throw Error('Streaming revision replaced the first paragraph');
        if (document.querySelector('.markdown-body [role=status]')) throw Error('Streaming leaked a stale source error');
        if (document.querySelector('[data-composer]').getAttribute('contenteditable') !== 'true') throw Error('Markdown blocked composer');
        return true;
    })()`
    );
    await browser("screenshot", join(output, "conversation-markdown.png"));
}
