import type { RootContent } from "hast";

/**
 * Recover readable content without recursive rendering, including image descriptions.
 * @param node The isolated content block that could not render
 */
export function markdownPlainText(node: RootContent): string
{
    const stack = [node];
    const text: string[] = [];
    while (stack.length)
    {
        const next = stack.pop();
        if (!next)
        {
            continue;
        }
        if ("value" in next)
        {
            text.push(next.value);
        }
        else if (next.type === "element")
        {
            if (next.tagName === "img")
            {
                text.push(next.properties.alt ?? "");
            }
            if (next.tagName === "br")
            {
                text.push("\n");
            }
            stack.push(...next.children.toReversed());
        }
    }
    return text.join("");
}

/**
 * Keep original line breaks readable when parsing is unavailable.
 * @param source Original message, without presentation repairs
 */
export function plainMarkdown(source: string): RootContent[]
{
    return [{ type: "element", tagName: "p", properties: {}, children: [{ type: "text", value: source }] }];
}
