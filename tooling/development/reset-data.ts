import { lstat } from "node:fs/promises";

import { cleanupStep } from "../build/cleanup-step.ts";
import { removePath } from "../build/remove-path.ts";

/**
 * Removes all Nanika-owned configuration, data and platform caches in order.
 *
 * @param paths Ordered owned config, cache, logs, runtime, WebView, and data paths
 */
export async function resetData(paths: readonly string[]): Promise<void>
{
    for (const path of new Set(paths))
    {
        if (!(await _pathExists(path)))
        {
            continue;
        }
        await cleanupStep(`Remove ${path}`, async () => removePath(path));
    }
}

async function _pathExists(path: string): Promise<boolean>
{
    try
    {
        await lstat(path);
        return true;
    }
    catch (error)
    {
        if (
            error instanceof Error
            && "code" in error
            && (error.code === "ENOENT" || error.code === "ENOTDIR")
        )
        {
            return false;
        }
        return true;
    }
}
