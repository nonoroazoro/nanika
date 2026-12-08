import { lstat, mkdir, mkdtemp, rename, rm } from "node:fs/promises";
import { dirname, join } from "node:path";

import { publishTypes } from "./output.ts";

import type { BuildCommand } from "../build/BuildCommand.ts";

/**
 * Exports Rust boundary types without rewriting sources during validation.
 *
 * @param root Repository root
 * @param target Caller-owned build target
 * @param run Process runner from {@link withBuildTarget}
 * @param update Whether to replace generated sources
 */
export async function generateTypes(root: string, target: string, run: BuildCommand, update: boolean): Promise<void>
{
    await mkdir(target, { recursive: true });
    const work = await mkdtemp(join(target, "types-"));
    const output = join(work, "generated");
    let completed = false;
    try
    {
        await run(
            [
                "cargo",
                "test",
                "-p",
                "nanika-desktop",
                "--lib",
                "--no-default-features",
                "--features",
                "typescript",
                "--locked",
                "bindings::export",
                "--",
                "--ignored",
                "--exact"
            ],
            root,
            {
                NANIKA_TYPES_OUTPUT: output,
                // Exporting DTOs needs neither packaged sidecars nor frontend assets.
                TAURI_CONFIG: JSON.stringify({ bundle: { externalBin: [], resources: {} } })
            }
        );
        const formatting = await Bun.file(join(root, "dprint.json")).json() as Record<string, unknown>;
        await Bun.write(
            join(work, "dprint.json"),
            JSON.stringify({
                ...formatting,
                includes: ["generated/**/*.ts"],
                excludes: []
            })
        );
        await run(["dprint", "fmt", "--config", join(work, "dprint.json")], work, {
            DPRINT_CACHE_DIR: join(root, "target/dprint-cache")
        });
        await run([
            "bun",
            join(root, "node_modules/typescript/bin/tsc"),
            "--ignoreConfig",
            "--noEmit",
            "--strict",
            "--skipLibCheck",
            "--target",
            "ESNext",
            "--module",
            "Preserve",
            "--types",
            "node",
            join(work, "contracts.ts")
        ]);
        const generatedIsolation = await Bun.file(join(work, "isolation-index.js")).text();
        const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
        const isolationDir = dirname(isolationPath);
        const generatedDir = join(root, "apps/desktop/frontend/src/generated");
        const existingIsolation = await _readExistingIsolation(isolationDir, isolationPath, update);
        if (generatedIsolation !== existingIsolation && !update)
        {
            throw new Error(
                "Isolation allowlist is stale: apps/desktop/shell/isolation/index.js. Run bun run types:update."
            );
        }
        if (!update)
        {
            await publishTypes(output, generatedDir, false);
        }
        else
        {
            const isolationChanged = generatedIsolation !== existingIsolation;
            const suffix = `${process.pid}-${Date.now()}`;
            const tempIsolation = join(isolationDir, `.index.js.tmp-${suffix}`);
            const backupIsolation = join(work, "isolation-index.js.bak");
            let isolationSwapped = false;
            let generatedCommitted = false;
            try
            {
                await publishTypes(output, generatedDir, true, {
                    beforePublish: async () =>
                    {
                        if (!isolationChanged)
                        {
                            return;
                        }
                        await mkdir(isolationDir, { recursive: true });
                        if (existingIsolation !== null)
                        {
                            await Bun.write(backupIsolation, existingIsolation);
                        }
                        await Bun.write(tempIsolation, generatedIsolation);
                        await rename(tempIsolation, isolationPath);
                        isolationSwapped = true;
                    },
                    onCommitted: () =>
                    {
                        generatedCommitted = true;
                    }
                });
                generatedCommitted = true;
            }
            catch (error)
            {
                if (!generatedCommitted && isolationSwapped)
                {
                    try
                    {
                        if (existingIsolation !== null)
                        {
                            await Bun.write(tempIsolation, existingIsolation);
                            await rename(tempIsolation, isolationPath);
                        }
                        else
                        {
                            await rm(isolationPath, { force: true });
                        }
                    }
                    catch (rollbackError)
                    {
                        const backupNote = existingIsolation !== null
                            ? `; backup preserved at ${backupIsolation}.`
                            : ".";
                        throw new AggregateError(
                            [error, rollbackError],
                            `Type generation failed and rollback of ${isolationPath} failed${backupNote}`,
                            { cause: rollbackError }
                        );
                    }
                    finally
                    {
                        await rm(tempIsolation, { force: true }).catch(() =>
                        {});
                    }
                }
                else
                {
                    await rm(tempIsolation, { force: true }).catch(() =>
                    {});
                }
                throw error;
            }
        }
        completed = true;
    }
    finally
    {
        // Keep failed output for diagnosis and never delete a backup if rollback failed.
        if (completed)
        {
            await rm(work, { recursive: true, force: true });
        }
    }
}

async function _readExistingIsolation(
    isolationDir: string,
    isolationPath: string,
    allowMissing: boolean
): Promise<string | null>
{
    try
    {
        const dirStat = await lstat(isolationDir);
        if (dirStat.isSymbolicLink() || !dirStat.isDirectory())
        {
            throw new Error(`Refusing non-directory or symbolic link at ${isolationDir}`);
        }
    }
    catch (error)
    {
        if (!(error instanceof Error) || !("code" in error) || error.code !== "ENOENT")
        {
            throw error;
        }
        if (!allowMissing)
        {
            throw new Error(
                "Isolation directory is missing: apps/desktop/shell/isolation. Run bun run types:update.",
                { cause: error }
            );
        }
        return null;
    }
    try
    {
        const fileStat = await lstat(isolationPath);
        if (fileStat.isSymbolicLink() || !fileStat.isFile())
        {
            throw new Error(`Refusing non-file or symbolic link at ${isolationPath}`);
        }
        return await Bun.file(isolationPath).text();
    }
    catch (error)
    {
        if (!(error instanceof Error) || !("code" in error) || error.code !== "ENOENT")
        {
            throw error;
        }
        if (!allowMissing)
        {
            throw new Error(
                "Isolation allowlist is missing: apps/desktop/shell/isolation/index.js. Run bun run types:update.",
                { cause: error }
            );
        }
        return null;
    }
}
