import "../runtime.ts";

import { existsSync } from "node:fs";
import { readdir, stat } from "node:fs/promises";
import { join, resolve } from "node:path";

import { readBuiltInExtensions } from "../build/built-in-extensions.ts";

const FORBIDDEN_PATTERNS = [
    "nanika-extension-fixture",
    "nanika-localization-example",
    "verification",
    "e2e"
];

export async function verifyReleaseBundle(root: string): Promise<void>
{
    const extensions = await readBuiltInExtensions(_hostTarget());

    if (process.platform === "darwin")
    {
        await _verifyMacos(root, extensions);
        return;
    }
    if (process.platform === "win32")
    {
        await _verifyWindows(root, extensions);
        return;
    }
    throw new Error(`Unsupported release verification platform: ${process.platform}`);
}

async function _verifyMacos(
    root: string,
    extensions: Awaited<ReturnType<typeof readBuiltInExtensions>>
): Promise<void>
{
    const appPath = join(root, "target/release/bundle/macos/Nanika.app");
    if (!existsSync(appPath))
    {
        throw new Error(`Missing macOS app bundle at ${appPath}`);
    }

    const macosDir = join(appPath, "Contents/MacOS");
    if (!(await _isRegularFile(join(macosDir, "nanika-desktop"))))
    {
        throw new Error(`Missing desktop binary inside ${macosDir}`);
    }
    for (const extension of extensions)
    {
        if (!(await _isRegularFile(join(macosDir, extension.binaryName))))
        {
            throw new Error(`Missing built-in sidecar ${extension.binaryName} in ${macosDir}`);
        }
    }

    const resourcesDir = join(appPath, "Contents/Resources");
    await _verifyExtensionResources(
        join(resourcesDir, "THIRD_PARTY_NOTICES.md"),
        join(resourcesDir, "extensions"),
        extensions
    );
    await _assertNoForbiddenFiles(appPath);

    const verify = Bun.spawnSync(["codesign", "--verify", "--deep", "--strict", appPath], {
        stderr: "pipe",
        stdout: "pipe"
    });
    if (!verify.success)
    {
        throw new Error(`macOS signature verification failed: ${verify.stderr.toString().trim()}`);
    }
}

async function _verifyWindows(
    root: string,
    extensions: Awaited<ReturnType<typeof readBuiltInExtensions>>
): Promise<void>
{
    const appDir = join(root, "target/release/bundle/windows/Nanika");
    if (!existsSync(appDir))
    {
        throw new Error(`Missing Windows portable bundle at ${appDir}`);
    }
    if (!(await _isRegularFile(join(appDir, "Nanika.exe"))))
    {
        throw new Error(`Missing desktop binary inside ${appDir}`);
    }
    for (const extension of extensions)
    {
        const sidecar = `${extension.binaryName}.exe`;
        if (!(await _isRegularFile(join(appDir, sidecar))))
        {
            throw new Error(`Missing built-in sidecar ${sidecar} in ${appDir}`);
        }
    }

    await _verifyExtensionResources(join(appDir, "THIRD_PARTY_NOTICES.md"), join(appDir, "extensions"), extensions);
    await _assertNoForbiddenFiles(appDir);
}

async function _verifyExtensionResources(
    noticesPath: string,
    packagedExtensionsRoot: string,
    extensions: Awaited<ReturnType<typeof readBuiltInExtensions>>
): Promise<void>
{
    if (!(await _isRegularFile(noticesPath)))
    {
        throw new Error(`Missing THIRD_PARTY_NOTICES.md at ${noticesPath}`);
    }
    for (const extension of extensions)
    {
        const targetBase = join(packagedExtensionsRoot, extension.manifest.id);
        for (const paths of Object.values(extension.manifest.localization?.resources ?? {}))
        {
            for (const relPath of paths)
            {
                if (!(await _isRegularFile(join(targetBase, relPath))))
                {
                    throw new Error(`Missing extension locale file: ${extension.manifest.id}/${relPath}`);
                }
            }
        }
        if (!(await _isRegularFile(join(targetBase, extension.manifest.icon))))
        {
            throw new Error(`Missing extension icon: ${extension.manifest.id}/${extension.manifest.icon}`);
        }
        for await (const pngPath of new Bun.Glob("assets/**/*.png").scan(extension.directory))
        {
            const normalized = pngPath.replaceAll("\\", "/");
            if (!(await _isRegularFile(join(targetBase, normalized))))
            {
                throw new Error(`Missing extension asset PNG: ${extension.manifest.id}/${normalized}`);
            }
        }
    }
}

async function _assertNoForbiddenFiles(root: string): Promise<void>
{
    for await (const relPath of _walkFiles(root))
    {
        const normalized = relPath.toLowerCase();
        for (const pattern of FORBIDDEN_PATTERNS)
        {
            if (normalized.includes(pattern))
            {
                throw new Error(`Forbidden development or test artifact in bundle: ${relPath}`);
            }
        }
    }
}

async function* _walkFiles(root: string, prefix = ""): AsyncGenerator<string>
{
    for (const entry of await readdir(root, { withFileTypes: true }))
    {
        const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
        if (entry.isDirectory())
        {
            yield* _walkFiles(join(root, entry.name), rel);
        }
        else if (entry.isFile() || entry.isSymbolicLink())
        {
            yield rel;
        }
    }
}

async function _isRegularFile(path: string): Promise<boolean>
{
    try
    {
        return (await stat(path)).isFile();
    }
    catch
    {
        return false;
    }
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

if (import.meta.main)
{
    await verifyReleaseBundle(resolve(import.meta.dirname, "../.."));
}
