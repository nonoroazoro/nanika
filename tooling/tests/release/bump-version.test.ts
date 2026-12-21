import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test, vi } from "vitest";

import { bumpReleaseVersion, resolveNextVersion } from "../../release/bump-version.ts";
import { readReleaseVersion } from "../../release/version.ts";

test("resolveNextVersion computes next versions and validates inputs", () =>
{
    expect(resolveNextVersion("0.1.0", "patch")).toBe("0.1.1");
    expect(resolveNextVersion("0.1.0", "minor")).toBe("0.2.0");
    expect(resolveNextVersion("0.1.0", "major")).toBe("1.0.0");
    expect(resolveNextVersion("0.1.0", "0.2.0-beta.1")).toBe("0.2.0-beta.1");
    expect(() => resolveNextVersion("0.2.0-beta.1", "patch")).toThrow(/prerelease version/);
    expect(() => resolveNextVersion("0.1.0", "0.1.0")).toThrow(/already 0\.1\.0/);
    expect(() => resolveNextVersion("0.1.0", "invalid")).toThrow(/Invalid semver version/);
});

test("bumpReleaseVersion updates all manifests, hostApi requirements, and syncs Cargo.lock", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const scratchRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(scratchRoot, { recursive: true });
    const fixture = await mkdtemp(join(scratchRoot, "release-bump-version-"));
    const inventory = await Bun.file(join(repository, "apps/extensions/built-in/inventory.json")).json() as string[];
    const syncLockfile = vi.fn<(repoRoot: string) => void>();

    try
    {
        for (
            const file of [
                "Cargo.toml",
                "package.json",
                "apps/desktop/shell/tauri.conf.json",
                "apps/extensions/built-in/inventory.json",
                ...inventory.map(name => `apps/extensions/built-in/${name}/manifest.jsonc`)
            ]
        )
        {
            await Bun.write(join(fixture, file), Bun.file(join(repository, file)));
        }

        const first = await bumpReleaseVersion(fixture, "minor", syncLockfile);
        expect(first).toEqual({ previous: "0.1.0", next: "0.2.0" });
        expect(syncLockfile).toHaveBeenCalledTimes(1);
        expect(syncLockfile).toHaveBeenCalledWith(fixture);
        expect(await readReleaseVersion(fixture)).toBe("0.2.0");

        for (const name of inventory)
        {
            const manifest = Bun.JSONC.parse(
                await Bun.file(join(fixture, `apps/extensions/built-in/${name}/manifest.jsonc`)).text()
            ) as { hostApi: string; version: string; };
            expect(manifest.version).toBe("0.2.0");
            expect(manifest.hostApi).toBe("^0.2");
        }

        const second = await bumpReleaseVersion(fixture, "1.0.0", syncLockfile);
        expect(second).toEqual({ previous: "0.2.0", next: "1.0.0" });
        expect(await readReleaseVersion(fixture)).toBe("1.0.0");

        for (const name of inventory)
        {
            const manifest = Bun.JSONC.parse(
                await Bun.file(join(fixture, `apps/extensions/built-in/${name}/manifest.jsonc`)).text()
            ) as { hostApi: string; version: string; };
            expect(manifest.hostApi).toBe("^1");
        }
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});

test("bumpReleaseVersion rolls back all manifests and Cargo.lock if lockfile sync fails", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const scratchRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(scratchRoot, { recursive: true });
    const fixture = await mkdtemp(join(scratchRoot, "release-bump-rollback-"));
    const inventory = await Bun.file(join(repository, "apps/extensions/built-in/inventory.json")).json() as string[];

    try
    {
        for (
            const file of [
                "Cargo.toml",
                "Cargo.lock",
                "package.json",
                "apps/desktop/shell/tauri.conf.json",
                "apps/extensions/built-in/inventory.json",
                ...inventory.map(name => `apps/extensions/built-in/${name}/manifest.jsonc`)
            ]
        )
        {
            await Bun.write(join(fixture, file), Bun.file(join(repository, file)));
        }

        const originalLock = await Bun.file(join(fixture, "Cargo.lock")).text();
        await expect(
            bumpReleaseVersion(fixture, "minor", () =>
            {
                throw new Error("cargo update failed");
            })
        ).rejects.toThrow("cargo update failed");

        expect(await readReleaseVersion(fixture)).toBe("0.1.0");
        expect(await Bun.file(join(fixture, "Cargo.lock")).text()).toBe(originalLock);
        for (const name of inventory)
        {
            const manifest = Bun.JSONC.parse(
                await Bun.file(join(fixture, `apps/extensions/built-in/${name}/manifest.jsonc`)).text()
            ) as { hostApi: string; version: string; };
            expect(manifest.version).toBe("0.1.0");
            expect(manifest.hostApi).toBe("^0.1");
        }
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});
