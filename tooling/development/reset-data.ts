import { cleanupStep } from "../build/cleanup-step.ts";
import { removePath } from "../build/remove-path.ts";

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
        await cleanupStep(`Remove ${path}`, async () => removePath(path));
    }
}
