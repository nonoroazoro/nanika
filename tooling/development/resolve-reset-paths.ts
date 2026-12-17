import { posix, win32 } from "node:path";

import type { PlatformPath } from "node:path";

/**
 * Resolves Nanika-owned directories under the user's home directory (`~/.nanika`)
 * plus macOS AppKit/WebKit identity state.
 *
 * @param env Environment variable map
 * @param platform Node runtime platform identifier
 * @returns Unique ordered list of Nanika-owned paths to remove
 */
export function resolveResetPaths(
    env: Record<string, string | undefined>,
    platform: NodeJS.Platform
): string[]
{
    if (platform !== "darwin" && platform !== "win32")
    {
        throw new Error(`Unsupported development platform: ${platform}`);
    }
    const pathApi: PlatformPath = platform === "win32" ? win32 : posix;
    if (platform === "darwin")
    {
        const home = _requiredDirectory(env, "HOME", platform, pathApi);
        return [
            // Debug executables and bundled apps use different AppKit/WebKit identities.
            // Remove identity caches/preferences first so the primary ~/.nanika root goes last.
            ...["nanika.desktop", "nanika-desktop"].flatMap(identity => [
                pathApi.join(home, "Library", "WebKit", identity),
                pathApi.join(home, "Library", "Caches", identity),
                pathApi.join(home, "Library", "HTTPStorages", identity),
                pathApi.join(home, "Library", "Preferences", `${identity}.plist`),
                pathApi.join(home, "Library", "Saved Application State", `${identity}.savedState`),
                pathApi.join(home, "Library", "Cookies", `${identity}.binarycookies`)
            ]),
            pathApi.join(home, ".nanika")
        ];
    }

    const home = _requiredDirectory(env, "USERPROFILE", platform, pathApi);
    return [pathApi.join(home, ".nanika")];
}

function _requiredDirectory(
    env: Record<string, string | undefined>,
    name: string,
    platform: NodeJS.Platform,
    pathApi: PlatformPath
): string
{
    const directory = _normalizeNonRootAbsolute(env[name], platform, pathApi);
    if (!directory)
    {
        throw new Error(`${name} must be a normalized non-root absolute directory path.`);
    }
    return directory;
}

function _normalizeNonRootAbsolute(
    raw: string | undefined,
    platform: NodeJS.Platform,
    pathApi: PlatformPath
): string | undefined
{
    const value = raw?.trim();
    if (!value || value.includes("\0") || !pathApi.isAbsolute(value))
    {
        return undefined;
    }
    if (platform === "win32")
    {
        if (/^(?:\\\\|\/\/)[.?](?:[\\/]|$)/.test(value))
        {
            return undefined;
        }
        if (!/^(?:[A-Za-z]:[\\/]|(?:\\\\|\/\/)[^\\/]+[\\/][^\\/]+)/.test(value))
        {
            return undefined;
        }
    }
    const separator = platform === "win32" ? /[\\/]+/ : /\/+/;
    if (value.split(separator).some(segment => segment === "." || segment === ".."))
    {
        return undefined;
    }
    const normalized = pathApi.normalize(value);
    if (normalized === pathApi.parse(normalized).root)
    {
        return undefined;
    }
    return normalized;
}
