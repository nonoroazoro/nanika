import { mkdir, mkdtemp, rm, stat } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { packageArtifact } from "../../release/package-artifact.ts";

test("packageArtifact produces the platform release archive and rejects invalid inputs", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const scratchRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(scratchRoot, { recursive: true });
    const fixture = await mkdtemp(join(scratchRoot, "release-package-artifact-"));
    const outputDir = join(fixture, "staged");

    try
    {
        if (process.platform === "darwin")
        {
            const dmgDir = join(fixture, "target/release/bundle/dmg");
            await mkdir(dmgDir, { recursive: true });
            await expect(packageArtifact(fixture, "0.1.0", outputDir)).rejects.toThrow(/Expected exactly one \.dmg/);

            await Bun.write(join(dmgDir, "Nanika_0.1.0_aarch64.dmg"), "dmg-bytes");
            const expected = join(outputDir, `Nanika-0.1.0-macos-${process.arch}.dmg`);
            await expect(packageArtifact(fixture, "0.1.0", outputDir)).resolves.toBe(expected);
            expect(await Bun.file(expected).text()).toBe("dmg-bytes");

            await Bun.write(join(dmgDir, "Nanika_0.1.0_extra.dmg"), "duplicate");
            await expect(packageArtifact(fixture, "0.1.0", outputDir)).rejects.toThrow(/found 2/);
        }
        else if (process.platform === "win32")
        {
            await expect(packageArtifact(fixture, "0.1.0", outputDir)).rejects.toThrow(
                /Missing Windows portable bundle/
            );

            const appDir = join(fixture, "target/release/bundle/windows/Nanika");
            await mkdir(appDir, { recursive: true });
            await Bun.write(join(appDir, "Nanika.exe"), "exe-bytes");
            const expected = join(outputDir, `Nanika-0.1.0-windows-${process.arch}.zip`);
            await expect(packageArtifact(fixture, "0.1.0", outputDir)).resolves.toBe(expected);
            expect((await stat(expected)).size).toBeGreaterThan(0);
        }
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});
