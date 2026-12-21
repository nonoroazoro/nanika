import "../runtime.ts";

import { existsSync } from "node:fs";
import { copyFile, mkdir, readdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";

export async function packageArtifact(root: string, version: string, outputDir: string): Promise<string>
{
    if (!version || !outputDir)
    {
        throw new Error("Both version and output directory are required.");
    }
    if (process.arch !== "arm64" && process.arch !== "x64")
    {
        throw new Error(`Unsupported release architecture: ${process.arch}`);
    }

    await mkdir(outputDir, { recursive: true });

    if (process.platform === "darwin")
    {
        const dmgDir = join(root, "target/release/bundle/dmg");
        const dmg = await _findSingleFile(dmgDir, ".dmg");
        const destination = join(outputDir, `Nanika-${version}-macos-${process.arch}.dmg`);
        await copyFile(join(dmgDir, dmg), destination);
        return destination;
    }
    if (process.platform === "win32")
    {
        const appDir = join(root, "target/release/bundle/windows/Nanika");
        if (!existsSync(appDir))
        {
            throw new Error(`Missing Windows portable bundle at ${appDir}`);
        }
        const destination = join(outputDir, `Nanika-${version}-windows-${process.arch}.zip`);
        await rm(destination, { force: true });
        const zip = Bun.spawnSync(
            [
                "pwsh",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory($env:NANIKA_ZIP_SOURCE, $env:NANIKA_ZIP_DEST, [System.IO.Compression.CompressionLevel]::Optimal, $true)"
            ],
            {
                env: { ...process.env, NANIKA_ZIP_SOURCE: appDir, NANIKA_ZIP_DEST: resolve(destination) },
                stderr: "pipe",
                stdout: "pipe",
                windowsHide: true
            }
        );
        if (!zip.success)
        {
            throw new Error(`Failed to create Windows zip archive: ${zip.stderr.toString().trim()}`);
        }
        return destination;
    }
    throw new Error(`Unsupported release platform: ${process.platform}`);
}

async function _findSingleFile(directory: string, suffix: string): Promise<string>
{
    const matches = (await readdir(directory)).filter(name => name.endsWith(suffix));
    const file = matches[0];
    if (!file || matches.length !== 1)
    {
        throw new Error(`Expected exactly one ${suffix} file in ${directory}; found ${matches.length}`);
    }
    return file;
}

if (import.meta.main)
{
    const [version, outputDir, extra] = process.argv.slice(2);
    if (!version || !outputDir || extra)
    {
        throw new Error("usage: package-artifact.ts <version> <output-dir>");
    }
    const artifact = await packageArtifact(resolve(import.meta.dirname, "../.."), version, outputDir);
    console.log(artifact);
}
