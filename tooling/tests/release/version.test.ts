import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { readReleaseVersion } from "../../release/version.ts";

test("readReleaseVersion returns the unified workspace and extension version", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const version = await readReleaseVersion(repository);
    expect(version).toMatch(/^\d+\.\d+\.\d+/);
});

test("readReleaseVersion rejects mismatched built-in extension versions", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const scratchRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(scratchRoot, { recursive: true });
    const fixture = await mkdtemp(join(scratchRoot, "release-version-"));
    try
    {
        for (
            const file of [
                "Cargo.toml",
                "package.json",
                "apps/desktop/shell/tauri.conf.json",
                "apps/extensions/built-in/inventory.json",
                "apps/extensions/built-in/application/manifest.jsonc",
                "apps/extensions/built-in/script/manifest.jsonc",
                "apps/extensions/built-in/calculator/manifest.jsonc",
                "apps/extensions/built-in/clipboard/manifest.jsonc",
                "apps/extensions/built-in/system/manifest.jsonc"
            ]
        )
        {
            await Bun.write(join(fixture, file), Bun.file(join(repository, file)));
        }
        const chatManifest = await Bun.file(join(repository, "apps/extensions/built-in/chat/manifest.jsonc")).text();
        await Bun.write(
            join(fixture, "apps/extensions/built-in/chat/manifest.jsonc"),
            chatManifest.replace(/"version":\s*"[^"]+"/, '"version": "9.9.9"')
        );
        await expect(readReleaseVersion(fixture)).rejects.toThrow(/Version mismatch in .*chat\/manifest\.jsonc/);
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});
