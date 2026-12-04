/**
 * Start clipboard authorization in the click gesture while document reads complete.
 * @param text Complete immutable text, or a rejected read that must not copy partial data
 */
export async function copyText(text: Promise<string>): Promise<void>
{
    await navigator.clipboard.write([
        new ClipboardItem({ "text/plain": text.then(value => new Blob([value], { type: "text/plain" })) })
    ]);
}
