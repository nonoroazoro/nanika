import type { MarkdownLink } from "./MarkdownLink";

const MAX_LINK_LENGTH = 4096;

/**
 * Restrict untrusted destinations to explicit web URLs (and email links).
 * @param value Markdown destination
 * @param image Whether the destination loads an image
 */
export function markdownUrl(value: string, image = false): string | null
{
    if (_hasControlChar(value))
    {
        return null;
    }
    try
    {
        const url = new URL(value);
        if (url.username || url.password)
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

/**
 * Classify a Markdown hyperlink destination as either a validated external web/mail
 * destination or a local filesystem path (`file://` URL or bare absolute path).
 * @param value Markdown destination
 */
export function markdownLink(value: string): MarkdownLink | null
{
    if (!value || value.length > MAX_LINK_LENGTH || _hasControlChar(value))
    {
        return null;
    }
    if (/^(?:https?:|mailto:)/i.test(value))
    {
        const external = markdownUrl(value, false);
        return external ? { kind: "external", href: external } : null;
    }
    if (/^file:/i.test(value))
    {
        if (_hasParentSegmentInUrl(value))
        {
            return null;
        }
        return _parseLocalUrl(value);
    }
    if (value.startsWith("/") && !value.startsWith("//") && value.length > 1)
    {
        return _parseBareLocalPath(value, false);
    }
    if (/^[A-Za-z]:[\\/].+/.test(value))
    {
        return _parseBareLocalPath(value, true);
    }
    return null;
}

function _hasControlChar(value: string): boolean
{
    // eslint-disable-next-line no-control-regex
    return /[\x00-\x1f\x7f]/.test(value);
}

function _hasParentSegmentInUrl(raw: string): boolean
{
    const withoutFragment = raw.split(/[?#]/, 1)[0] ?? raw;
    const afterScheme = withoutFragment.slice(5);
    let pathPart = afterScheme;
    if (afterScheme.startsWith("//"))
    {
        const slashIndex = afterScheme.slice(2).search(/[\\/]/);
        pathPart = slashIndex >= 0 ? afterScheme.slice(2 + slashIndex) : "";
    }
    return pathPart.split(/[\\/]/).some(segment =>
    {
        try
        {
            return decodeURIComponent(segment) === "..";
        }
        catch
        {
            return segment === "..";
        }
    });
}

function _parseBareLocalPath(value: string, windowsDrive: boolean): MarkdownLink | null
{
    const normalizedSlashes = windowsDrive ? value.replaceAll("\\", "/") : value;
    const hashIndex = normalizedSlashes.indexOf("#");
    const pathPart = hashIndex >= 0 ? normalizedSlashes.slice(0, hashIndex) : normalizedSlashes;
    const fragmentPart = hashIndex >= 0 ? normalizedSlashes.slice(hashIndex) : "";
    if (fragmentPart.includes("/") || fragmentPart.includes("\\"))
    {
        return null;
    }
    if (!windowsDrive ? pathPart.length <= 1 : /^[A-Za-z]:\/?$/.test(pathPart))
    {
        return null;
    }
    if (pathPart.split("/").some(segment => segment === ".."))
    {
        return null;
    }
    const displayPath = normalizedSlashes;
    const encodedSegments = pathPart
        .split("/")
        .map((segment, index) =>
        {
            if (windowsDrive && index === 0 && /^[A-Za-z]:$/.test(segment))
            {
                return segment;
            }
            return encodeURIComponent(segment);
        });
    const encodedPath = windowsDrive ? `/${encodedSegments.join("/")}` : encodedSegments.join("/");
    const href = `file://${encodedPath}${fragmentPart}`;
    return {
        kind: "local",
        href,
        target: value,
        displayPath
    };
}

function _parseLocalUrl(input: string): MarkdownLink | null
{
    try
    {
        const url = new URL(input);
        if (
            url.protocol !== "file:"
            || url.username
            || url.password
            || (url.hostname !== "" && url.hostname.toLowerCase() !== "localhost")
            || !url.pathname.startsWith("/")
            || url.pathname.length <= 1
            || /^\/[A-Za-z]:\/?$/.test(url.pathname)
        )
        {
            return null;
        }
        return {
            kind: "local",
            href: url.href,
            target: url.href,
            displayPath: _decodeDisplayPath(url)
        };
    }
    catch
    {
        return null;
    }
}

function _decodeDisplayPath(url: URL): string
{
    const rawPath = url.pathname.replace(/^\/([A-Za-z]:\/)/, "$1");
    let decodedPath: string;
    try
    {
        decodedPath = decodeURIComponent(rawPath);
    }
    catch
    {
        decodedPath = rawPath;
    }
    return `${decodedPath}${url.hash}`;
}
