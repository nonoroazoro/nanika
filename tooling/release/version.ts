import "../runtime.ts";

import { join, resolve } from "node:path";

const SEMVER_PATTERN = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

export async function readReleaseVersion(root: string): Promise<string>
{
    const cargoToml = Bun.TOML.parse(await Bun.file(join(root, "Cargo.toml")).text()) as {
        workspace?: { package?: { version?: unknown; }; };
    };
    const packageJson = await Bun.file(join(root, "package.json")).json() as { version?: unknown; };
    const tauriConfig = await Bun.file(join(root, "apps/desktop/shell/tauri.conf.json")).json() as {
        version?: unknown;
    };
    const inventory = await Bun.file(join(root, "apps/extensions/built-in/inventory.json")).json() as string[];

    const entries: Array<[string, unknown]> = [
        ["Cargo.toml", cargoToml.workspace?.package?.version],
        ["package.json", packageJson.version],
        ["apps/desktop/shell/tauri.conf.json", tauriConfig.version]
    ];

    for (const name of inventory)
    {
        const manifestPath = join(root, "apps/extensions/built-in", name, "manifest.jsonc");
        const manifest = Bun.JSONC.parse(await Bun.file(manifestPath).text()) as { version?: unknown; };
        entries.push([`apps/extensions/built-in/${name}/manifest.jsonc`, manifest.version]);
    }

    const version = entries[0]?.[1];
    if (typeof version !== "string" || !SEMVER_PATTERN.test(version))
    {
        throw new Error(`Invalid Cargo workspace version: ${String(version)}`);
    }

    for (const [source, candidate] of entries)
    {
        if (candidate !== version)
        {
            throw new Error(`Version mismatch in ${source}: expected ${version}, found ${String(candidate)}`);
        }
    }

    return version;
}

if (import.meta.main)
{
    const version = await readReleaseVersion(resolve(import.meta.dirname, "../.."));
    console.log(version);
}
