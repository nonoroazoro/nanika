import { rm } from "node:fs/promises";

import { cleanupStep } from "../build/cleanup-step.ts";

/**
 * Removes all Nanika-owned configuration, data and platform caches.
 *
 * @param dataRoot Nanika application data directory
 * @param ownedPaths Other platform-owned cache and WebView paths
 */
export async function resetData(dataRoot: string, ownedPaths: string[]): Promise<void>
{
    for (const path of [...ownedPaths, dataRoot])
    {
        await cleanupStep(`Remove ${path}`, async () => rm(path, { recursive: true, force: true }));
    }
}
