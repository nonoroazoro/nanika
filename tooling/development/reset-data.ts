import { lstat, readdir, rm, rmdir } from "node:fs/promises";
import { isAbsolute, join, parse, resolve } from "node:path";

import { cleanupStep } from "../build/cleanup-step.ts";

/**
 * Removes Nanika-owned data, including a relocated configuration tree.
 * Resolves the locator before deleting it; unrelated files in a shared config root survive.
 *
 * @param dataRoot Nanika machine data directory
 * @param ownedPaths Other platform-owned cache and WebView paths
 */
export async function resetData(dataRoot: string, ownedPaths: string[]): Promise<void>
{
    console.log(`Reading configuration location: ${join(dataRoot, "bootstrap.jsonc")}`);
    const bootstrap = Bun.file(join(dataRoot, "bootstrap.jsonc"));
    let configuration: string | undefined;
    if (await bootstrap.exists())
    {
        const value = Bun.JSONC.parse(await bootstrap.text()) as { configRoot?: unknown; formatVersion?: unknown; };
        if (value?.formatVersion !== 1 || typeof value.configRoot !== "string" || !isAbsolute(value.configRoot))
        {
            throw new Error("Cannot resolve the configuration directory from bootstrap.jsonc; no data was removed.");
        }
        configuration = resolve(value.configRoot);
        if (configuration === parse(configuration).root)
        {
            throw new Error("The configuration directory must not be a filesystem root; no data was removed.");
        }
    }
    if (configuration)
    {
        // Never follow a configuration symlink into an unrelated directory.
        await _rejectLink(configuration);
        const extensions = join(configuration, "extensions");
        await _rejectLink(extensions);
        const entries = await readdir(extensions, { withFileTypes: true }).catch(_missingDirectory);
        for (const entry of entries)
        {
            if (entry.isSymbolicLink())
            {
                throw new Error(
                    `Configuration contains a symbolic link: ${join(extensions, entry.name)}; no data was removed.`
                );
            }
        }
        for (const entry of entries)
        {
            if (entry.isDirectory())
            {
                await cleanupStep(
                    `Remove settings in ${join(extensions, entry.name)}`,
                    async () => _removeConfigurationFiles(join(extensions, entry.name), ["settings"])
                );
            }
        }
        await _removeEmpty(extensions);
        const directory = configuration;
        await cleanupStep(
            `Remove settings in ${directory}`,
            async () => _removeConfigurationFiles(directory, ["nanika", "extensions"])
        );
    }
    for (const path of [...ownedPaths, dataRoot])
    {
        await cleanupStep(`Remove ${path}`, async () => rm(path, { recursive: true, force: true }));
    }
}

async function _removeConfigurationFiles(directory: string, stems: string[]): Promise<void>
{
    const entries = await readdir(directory).catch(_missingDirectory);
    for (const name of entries)
    {
        if (stems.some(stem => name === `${stem}.jsonc` || name === `${stem}.lock` || name.startsWith(`${stem}.tmp-`)))
        {
            await rm(join(directory, name), { force: true });
        }
    }
    await _removeEmpty(directory);
}

async function _rejectLink(path: string): Promise<void>
{
    try
    {
        if ((await lstat(path)).isSymbolicLink())
        {
            throw new Error(`Refusing to reset a symbolic configuration directory: ${path}`);
        }
    }
    catch (error)
    {
        _missingDirectory(error);
    }
}

async function _removeEmpty(path: string): Promise<void>
{
    try
    {
        await rmdir(path);
    }
    catch (error)
    {
        if (
            !(error instanceof Error && "code" in error
                && ["ENOENT", "ENOTEMPTY", "EEXIST"].includes(String(error.code)))
        )
        {
            throw error;
        }
    }
}

function _missingDirectory(error: unknown): []
{
    if (error instanceof Error && "code" in error && error.code === "ENOENT")
    {
        return [];
    }
    throw error;
}
