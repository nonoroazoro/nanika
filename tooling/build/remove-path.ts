import { chmod, lstat, readdir, rm } from "node:fs/promises";
import { join } from "node:path";

/**
 * Recursively removes a path, restoring permissions when read-only entries block deletion.
 *
 * @param path File or directory to remove
 */
export async function removePath(path: string): Promise<void>
{
    try
    {
        await rm(path, { recursive: true, force: true });
    }
    catch (error)
    {
        if (
            !(error instanceof Error && "code" in error
                && (error.code === "EACCES" || error.code === "EPERM" || error.code === "ENOTEMPTY"))
        )
        {
            throw error;
        }
        await _makeTreeWritable(path);
        await rm(path, { recursive: true, force: true });
    }
}

async function _makeTreeWritable(target: string): Promise<void>
{
    let stats;
    try
    {
        stats = await lstat(target);
    }
    catch (error)
    {
        if (_isMissing(error))
        {
            return;
        }
        throw error;
    }

    if (stats.isSymbolicLink())
    {
        return;
    }

    if (stats.isDirectory())
    {
        await chmod(target, 0o700);
        for (const entry of await readdir(target, { withFileTypes: true }))
        {
            if (entry.isSymbolicLink())
            {
                continue;
            }
            const child = join(target, entry.name);
            if (entry.isDirectory())
            {
                await _makeTreeWritable(child);
            }
            else if (process.platform === "win32" && entry.isFile())
            {
                await chmod(child, 0o600);
            }
        }
    }
    else if (stats.isFile() && process.platform === "win32")
    {
        await chmod(target, 0o600);
    }
}

function _isMissing(error: unknown): boolean
{
    return error instanceof Error && "code" in error && error.code === "ENOENT";
}
