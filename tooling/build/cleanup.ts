import { rm } from "node:fs/promises";
import { join } from "node:path";

import { cleanupStep } from "./cleanup-step.ts";
import { withBuildLock } from "./with-build-lock.ts";
import { nanikaProcesses } from "../development/processes.ts";

/**
 * Excludes every managed pipeline while deleting its outputs or application state.
 *
 * @param root Repository root
 * @param execute Cleanup work under exclusive ownership
 */
export async function withCleanup(root: string, execute: () => Promise<void>): Promise<void>
{
    console.log("Checking active builds and tests...");
    await withBuildLock(root, "cargo", async () =>
    {
        await withBuildLock(root, "test", async () =>
        {
            await withBuildLock(root, "supervisor", async () =>
            {
                console.log("Checking running Nanika processes...");
                if (nanikaProcesses().length !== 0)
                {
                    throw new Error("Stop the running Nanika instance before cleaning or resetting.");
                }
                await execute();
            });
        });
    });
}

/**
 * Removes generated output without touching source or installed dependencies.
 *
 * @param root Repository root
 */
export async function cleanBuildOutputs(root: string): Promise<void>
{
    for (
        const relative of [
            "target",
            "node_modules/.vite",
            "node_modules/.vite-temp",
            "apps/desktop/frontend/dist",
            "apps/desktop/shell/gen",
            "apps/desktop/verification/gen"
        ]
    )
    {
        await cleanupStep(`Remove ${join(root, relative)}`, async () =>
            rm(join(root, relative), { recursive: true, force: true }));
    }
}
