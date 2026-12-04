import { Database } from "bun:sqlite";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { lstat, mkdir, realpath } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * Holds an OS-backed exclusive lock for a build pipeline.
 * Locks live outside build output so cleanup cannot unlink an active lock.
 *
 * @param root Repository root
 * @param slot Build or test ownership boundary
 * @param execute Work protected until completion
 */
export async function withBuildLock(
    root: string,
    slot: "cargo" | "supervisor" | "test",
    execute: () => Promise<void>
): Promise<void>
{
    if (process.platform !== "darwin" && process.platform !== "win32")
    {
        throw new Error(`Unsupported build platform: ${process.platform}`);
    }
    const identity = createHash("sha256").update(await realpath(root)).digest("hex");
    const directory = join(tmpdir(), "nanika-build-locks", identity);
    await mkdir(directory, { recursive: true });
    const path = join(directory, `${slot}.sqlite`);
    if ((await lstat(directory)).isSymbolicLink() || (existsSync(path) && (await lstat(path)).isSymbolicLink()))
    {
        throw new Error("Build output and its lock must not be symbolic links.");
    }
    const lock = new Database(path);
    try
    {
        try
        {
            // This database is only a lock and never commits data or needs disk journals.
            lock.run("PRAGMA journal_mode=MEMORY");
            lock.run("BEGIN EXCLUSIVE");
        }
        catch (error)
        {
            if (
                !(error instanceof Error && "code" in error
                    && (error.code === "SQLITE_BUSY" || error.code === "SQLITE_LOCKED"))
            )
            {
                throw error;
            }
            throw new Error("Build output is in use. Stop the active command before retrying.", { cause: error });
        }
        await execute();
    }
    finally
    {
        lock.close();
    }
}
