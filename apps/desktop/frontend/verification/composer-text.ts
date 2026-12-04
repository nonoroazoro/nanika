/** Read the editable document without controls or the browser's trailing caret placeholder. */
export function readComposerText(): string
{
    const input = document.querySelector<HTMLElement>("[data-composer]");
    if (!input)
    {
        throw new Error("Composer is not mounted");
    }
    const content = input.cloneNode(true) as HTMLElement;
    content.querySelectorAll("button, [data-lexical-managed-linebreak]").forEach(node =>
    {
        node.remove();
    });
    content.querySelectorAll("br").forEach(node =>
    {
        node.replaceWith("\n");
    });
    return Array.from(content.childNodes, node => node.textContent ?? "").join("\n");
}
