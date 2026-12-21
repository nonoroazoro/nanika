import "../runtime.ts";

import { existsSync } from "node:fs";
import { join, resolve } from "node:path";

import { readReleaseVersion } from "./version.ts";

const SEMVER_PATTERN = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const PLAIN_SEMVER_PATTERN = /^(\d+)\.(\d+)\.(\d+)$/;

export function resolveNextVersion(current: string, target: string): string
{
    let next: string;
    if (target === "patch" || target === "minor" || target === "major")
    {
        const match = PLAIN_SEMVER_PATTERN.exec(current);
        if (!match)
        {
            throw new Error(`Cannot bump ${target} from prerelease version ${current}; pass an explicit version.`);
        }
        const major = Number(match[1]);
        const minor = Number(match[2]);
        const patch = Number(match[3]);
        if (target === "major")
        {
            next = `${major + 1}.0.0`;
        }
        else if (target === "minor")
        {
            next = `${major}.${minor + 1}.0`;
        }
        else
        {
            next = `${major}.${minor}.${patch + 1}`;
        }
    }
    else
    {
        if (!SEMVER_PATTERN.test(target))
        {
            throw new Error(`Invalid semver version: ${target}`);
        }
        next = target;
    }

    if (next === current)
    {
        throw new Error(`Version is already ${current}`);
    }
    return next;
}

export async function bumpReleaseVersion(
    root: string,
    target: string,
    syncLockfile: (repoRoot: string) => void = _syncCargoLock
): Promise<{ next: string; previous: string; }>
{
    const previous = await readReleaseVersion(root);
    const next = resolveNextVersion(previous, target);
    const hostApi = _hostApiRequirement(next);

    const updates: Array<{ original: string; path: string; updated: string; }> = [];

    const cargoPath = join(root, "Cargo.toml");
    const cargoOriginal = await Bun.file(cargoPath).text();
    updates.push({
        original: cargoOriginal,
        path: cargoPath,
        updated: _replaceCargoWorkspaceVersion(cargoOriginal, previous, next)
    });

    for (const relPath of ["package.json", "apps/desktop/shell/tauri.conf.json"])
    {
        const filePath = join(root, relPath);
        const original = await Bun.file(filePath).text();
        updates.push({
            original,
            path: filePath,
            updated: _replaceExactOnce(original, _jsonVersionPattern(previous), `"version": "${next}"`, relPath)
        });
    }

    const inventory = await Bun.file(join(root, "apps/extensions/built-in/inventory.json")).json() as string[];
    for (const name of inventory)
    {
        const relPath = `apps/extensions/built-in/${name}/manifest.jsonc`;
        const filePath = join(root, relPath);
        const original = await Bun.file(filePath).text();
        let updated = _replaceExactOnce(original, _jsonVersionPattern(previous), `"version": "${next}"`, relPath);
        updated = _replaceExactOnce(updated, /"hostApi":\s*"[^"]+"/, `"hostApi": "${hostApi}"`, relPath);
        updates.push({ original, path: filePath, updated });
    }

    const cargoLockPath = join(root, "Cargo.lock");
    const cargoLockOriginal = existsSync(cargoLockPath) ? await Bun.file(cargoLockPath).text() : null;
    const written: Array<{ original: string; path: string; }> = [];

    try
    {
        for (const update of updates)
        {
            await Bun.write(update.path, update.updated);
            written.push({ original: update.original, path: update.path });
        }

        syncLockfile(root);

        const verified = await readReleaseVersion(root);
        if (verified !== next)
        {
            throw new Error(`Expected bumped version ${next}, found ${verified}`);
        }
    }
    catch (error)
    {
        for (const entry of written.reverse())
        {
            await Bun.write(entry.path, entry.original);
        }
        if (cargoLockOriginal !== null)
        {
            await Bun.write(cargoLockPath, cargoLockOriginal);
        }
        throw error;
    }

    return { previous, next };
}

function _hostApiRequirement(version: string): string
{
    const match = SEMVER_PATTERN.exec(version);
    if (!match)
    {
        throw new Error(`Invalid semver version: ${version}`);
    }
    const major = Number(match[1]);
    const minor = Number(match[2]);
    return major === 0 ? `^0.${minor}` : `^${major}`;
}

function _jsonVersionPattern(version: string): RegExp
{
    return new RegExp(`"version":\\s*"${_escapeRegExp(version)}"`);
}

function _replaceCargoWorkspaceVersion(content: string, previous: string, next: string): string
{
    const sectionMatch = /^\[workspace\.package\]\r?\n/m.exec(content);
    if (sectionMatch?.index === undefined)
    {
        throw new Error("Missing [workspace.package] section in Cargo.toml");
    }
    const sectionStart = sectionMatch.index + sectionMatch[0].length;
    const nextHeaderOffset = content.slice(sectionStart).search(/^\[/m);
    const sectionEnd = nextHeaderOffset === -1 ? content.length : sectionStart + nextHeaderOffset;
    const section = content.slice(sectionStart, sectionEnd);
    const pattern = new RegExp(`^version\\s*=\\s*"${_escapeRegExp(previous)}"`, "m");
    const updatedSection = _replaceExactOnce(section, pattern, `version = "${next}"`, "Cargo.toml");
    return content.slice(0, sectionStart) + updatedSection + content.slice(sectionEnd);
}

function _replaceExactOnce(content: string, pattern: RegExp, replacement: string, filePath: string): string
{
    const flags = pattern.flags.includes("g") ? pattern.flags : `${pattern.flags}g`;
    const matches = [...content.matchAll(new RegExp(pattern.source, flags))];
    if (matches.length !== 1)
    {
        throw new Error(`Expected exactly 1 match for ${pattern.source} in ${filePath}; found ${matches.length}`);
    }
    return content.replace(pattern, replacement);
}

function _escapeRegExp(value: string): string
{
    return value.replaceAll(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function _syncCargoLock(repoRoot: string): void
{
    const result = Bun.spawnSync(["cargo", "update", "--workspace", "--offline"], {
        cwd: repoRoot,
        stderr: "pipe",
        stdout: "pipe",
        windowsHide: true
    });
    if (!result.success)
    {
        throw new Error(`Failed to update Cargo.lock: ${result.stderr.toString().trim()}`);
    }
}

if (import.meta.main)
{
    const [target, extra] = process.argv.slice(2);
    if (!target || extra)
    {
        throw new Error("usage: bump-version.ts <patch|minor|major|x.y.z>");
    }
    const { previous, next } = await bumpReleaseVersion(resolve(import.meta.dirname, "../.."), target);
    console.log(`Bumped version: ${previous} -> ${next}`);
}
