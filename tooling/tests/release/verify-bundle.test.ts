import { chmod, copyFile, mkdir, mkdtemp, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { readBuiltInExtensions } from "../../build/built-in-extensions.ts";
import { verifyReleaseBundle } from "../../release/verify-bundle.ts";

test("verifyReleaseBundle accepts complete bundles and rejects missing assets, sidecars, or forbidden files", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const scratchRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(scratchRoot, { recursive: true });
    const fixture = await mkdtemp(join(scratchRoot, "release-verify-bundle-"));
    const target = _hostTarget();
    const extensions = await readBuiltInExtensions(target);

    try
    {
        if (process.platform === "darwin")
        {
            const appPath = join(fixture, "target/release/bundle/macos/Nanika.app");
            const macosDir = join(appPath, "Contents/MacOS");
            const resourcesDir = join(appPath, "Contents/Resources");
            await mkdir(macosDir, { recursive: true });
            await mkdir(resourcesDir, { recursive: true });

            await Bun.write(
                join(appPath, "Contents/Info.plist"),
                `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>nanika-desktop</string>
<key>CFBundleIdentifier</key><string>nanika.desktop</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>`
            );

            await copyFile("/usr/bin/true", join(macosDir, "nanika-desktop"));
            await chmod(join(macosDir, "nanika-desktop"), 0o755);
            for (const extension of extensions)
            {
                const sidecar = join(macosDir, extension.binaryName);
                await copyFile("/usr/bin/true", sidecar);
                await chmod(sidecar, 0o755);
            }

            await Bun.write(join(resourcesDir, "THIRD_PARTY_NOTICES.md"), "notices");
            for (const extension of extensions)
            {
                const targetDir = join(resourcesDir, "extensions", extension.manifest.id);
                for (const paths of Object.values(extension.manifest.localization?.resources ?? {}))
                {
                    for (const relPath of paths)
                    {
                        await Bun.write(join(targetDir, relPath), "locale");
                    }
                }
                for await (const pngPath of new Bun.Glob("assets/**/*.png").scan(extension.directory))
                {
                    const normalized = pngPath.replaceAll("\\", "/");
                    await Bun.write(join(targetDir, normalized), "png");
                }
            }

            _signMacosFixture(appPath, macosDir, ["nanika-desktop", ...extensions.map(e => e.binaryName)]);
            await expect(verifyReleaseBundle(fixture)).resolves.toBeUndefined();

            const providerPng = join(resourcesDir, "extensions/nanika.chat/assets/providers/codex.png");
            await rm(providerPng);
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(
                /Missing extension asset PNG: nanika\.chat\/assets\/providers\/codex\.png/
            );
            await Bun.write(providerPng, "png");

            const forbiddenFile = join(resourcesDir, "nanika-extension-fixture.txt");
            await Bun.write(forbiddenFile, "leak");
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(/Forbidden development or test artifact/);
            await rm(forbiddenFile);

            await rm(join(macosDir, "nanika-extension-chat"));
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(
                /Missing built-in sidecar nanika-extension-chat/
            );
        }
        else if (process.platform === "win32")
        {
            const appDir = join(fixture, "target/release/bundle/windows/Nanika");
            const extensionsDir = join(appDir, "extensions");
            await mkdir(extensionsDir, { recursive: true });

            await Bun.write(join(appDir, "Nanika.exe"), _peHeaderFixture(2));
            for (const extension of extensions)
            {
                await Bun.write(join(appDir, `${extension.binaryName}.exe`), "sidecar");
            }

            await Bun.write(join(appDir, "THIRD_PARTY_NOTICES.md"), "notices");
            for (const extension of extensions)
            {
                const targetDir = join(extensionsDir, extension.manifest.id);
                for (const paths of Object.values(extension.manifest.localization?.resources ?? {}))
                {
                    for (const relPath of paths)
                    {
                        await Bun.write(join(targetDir, relPath), "locale");
                    }
                }
                for await (const pngPath of new Bun.Glob("assets/**/*.png").scan(extension.directory))
                {
                    const normalized = pngPath.replaceAll("\\", "/");
                    await Bun.write(join(targetDir, normalized), "png");
                }
            }

            await expect(verifyReleaseBundle(fixture)).resolves.toBeUndefined();

            await Bun.write(join(appDir, "Nanika.exe"), _peHeaderFixture(3));
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(
                /Expected Windows GUI subsystem \(2\)[\s\S]*found 3/
            );
            await Bun.write(join(appDir, "Nanika.exe"), _peHeaderFixture(2));

            const providerPng = join(extensionsDir, "nanika.chat/assets/providers/codex.png");
            await rm(providerPng);
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(
                /Missing extension asset PNG: nanika\.chat\/assets\/providers\/codex\.png/
            );
            await Bun.write(providerPng, "png");

            const forbiddenFile = join(appDir, "nanika-extension-fixture.exe");
            await Bun.write(forbiddenFile, "leak");
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(/Forbidden development or test artifact/);
            await rm(forbiddenFile);

            await rm(join(appDir, "nanika-extension-chat.exe"));
            await expect(verifyReleaseBundle(fixture)).rejects.toThrow(
                /Missing built-in sidecar nanika-extension-chat\.exe/
            );
        }
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});

function _signMacosFixture(appPath: string, macosDir: string, binaries: string[]): void
{
    for (const binary of binaries)
    {
        const target = join(macosDir, binary);
        const signed = Bun.spawnSync(["codesign", "--force", "--sign", "-", target], {
            stderr: "pipe",
            stdout: "pipe"
        });
        if (!signed.success)
        {
            throw new Error(`codesign binary failed: ${signed.stderr.toString()}`);
        }
    }
    const signedApp = Bun.spawnSync(["codesign", "--force", "--sign", "-", appPath], {
        stderr: "pipe",
        stdout: "pipe"
    });
    if (!signedApp.success)
    {
        throw new Error(`codesign app failed: ${signedApp.stderr.toString()}`);
    }
}

function _peHeaderFixture(subsystem: number): Uint8Array
{
    const peOffset = 0x80;
    const buffer = new Uint8Array(peOffset + 96);
    const view = new DataView(buffer.buffer);
    buffer[0] = 0x4D;
    buffer[1] = 0x5A;
    view.setUint32(0x3C, peOffset, true);
    buffer[peOffset] = 0x50;
    buffer[peOffset + 1] = 0x45;
    view.setUint16(peOffset + 24, 0x020B, true);
    view.setUint16(peOffset + 24 + 68, subsystem, true);
    return buffer;
}

function _hostTarget(): string
{
    if (process.platform === "darwin" && process.arch === "arm64")
    {
        return "aarch64-apple-darwin";
    }
    if (process.platform === "darwin" && process.arch === "x64")
    {
        return "x86_64-apple-darwin";
    }
    if (process.platform === "win32" && process.arch === "x64")
    {
        return "x86_64-pc-windows-msvc";
    }
    if (process.platform === "win32" && process.arch === "arm64")
    {
        return "aarch64-pc-windows-msvc";
    }
    throw new Error(`Unsupported release target: ${process.platform}-${process.arch}`);
}
