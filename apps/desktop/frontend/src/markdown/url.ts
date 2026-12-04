/**
 * Restrict untrusted destinations to explicit web URLs (and email links).
 * @param value Markdown destination
 * @param image Whether the destination loads an image
 */
export function markdownUrl(value: string, image = false): string | null
{
    try
    {
        const url = new URL(value);
        if (
            url.username || url.password
            || Array.from(value).some(character => character.charCodeAt(0) < 32 || character.charCodeAt(0) === 127)
        )
        {
            return null;
        }
        return ["https:", "http:", ...image ? [] : ["mailto:"]].includes(url.protocol) ? url.href : null;
    }
    catch
    {
        return null;
    }
}
