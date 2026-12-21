import { resolve } from "node:path";
import { expect, test } from "vitest";

import { dispatchRelease } from "../../release/dispatch.ts";
import { readReleaseVersion } from "../../release/version.ts";

function _createRunner(overrides: Record<string, { exitCode: number; stderr?: string; stdout?: string; }> = {})
{
    const calls: string[][] = [];
    const sha = "0123456789abcdef0123456789abcdef01234567";
    const defaults: Record<string, { exitCode: number; stderr?: string; stdout?: string; }> = {
        "git diff --quiet": { exitCode: 0 },
        "git diff --cached --quiet": { exitCode: 0 },
        "git symbolic-ref --short HEAD": { exitCode: 0, stdout: "main\n" },
        "git rev-parse HEAD": { exitCode: 0, stdout: `${sha}\n` },
        "git ls-remote --heads origin refs/heads/main": { exitCode: 0, stdout: `${sha}\trefs/heads/main\n` },
        "gh workflow run release.yml": { exitCode: 0 }
    };
    const run = (command: string[]) =>
    {
        calls.push(command);
        const key = command.join(" ");
        const match = overrides[key]
            ?? defaults[key]
            ?? (command[0] === "gh" && command[1] === "release" ? { exitCode: 1, stderr: "release not found" } : null)
            ?? (command[0] === "gh" && command[1] === "workflow" ? { exitCode: 0 } : null)
            ?? { exitCode: 0, stdout: "" };
        return { exitCode: match.exitCode, stderr: match.stderr ?? "", stdout: match.stdout ?? "" };
    };
    return { calls, run, sha };
}

test("dispatchRelease supports dry-run and prerelease dispatch when repo is clean and synced", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const version = await readReleaseVersion(repository);
    const tag = `v${version}`;

    const dry = _createRunner();
    const dryResult = await dispatchRelease(repository, { dryRun: true }, dry.run);
    expect(dryResult).toEqual({
        branch: "main",
        commit: dry.sha,
        dispatched: false,
        prerelease: false,
        tag,
        version
    });
    expect(dry.calls.some(command => command[1] === "workflow")).toBe(false);

    const live = _createRunner();
    const liveResult = await dispatchRelease(repository, { prerelease: true }, live.run);
    expect(liveResult.dispatched).toBe(true);
    expect(liveResult.prerelease).toBe(true);
    expect(live.calls).toContainEqual([
        "gh",
        "workflow",
        "run",
        "release.yml",
        "--ref",
        "main",
        "-f",
        "prerelease=true"
    ]);
});

test("dispatchRelease rejects dirty trees, unpushed commits, existing tags/releases, and auth errors", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const version = await readReleaseVersion(repository);
    const tag = `v${version}`;

    await expect(
        dispatchRelease(repository, {}, _createRunner({ "git diff --quiet": { exitCode: 1 } }).run)
    ).rejects.toThrow(/Commit or stash tracked changes/);

    await expect(
        dispatchRelease(
            repository,
            {},
            _createRunner({
                "git ls-remote --heads origin refs/heads/main": {
                    exitCode: 0,
                    stdout: "deadbeef\trefs/heads/main\n"
                }
            }).run
        )
    ).rejects.toThrow(/Push main to origin/);

    await expect(
        dispatchRelease(
            repository,
            {},
            _createRunner({
                [`git ls-remote --tags origin refs/tags/${tag}`]: {
                    exitCode: 0,
                    stdout: `0123456789abcdef\trefs/tags/${tag}\n`
                }
            }).run
        )
    ).rejects.toThrow(/already exists on origin/);

    await expect(
        dispatchRelease(repository, {}, _createRunner({ [`gh release view ${tag}`]: { exitCode: 0 } }).run)
    ).rejects.toThrow(/Release .* already exists/);

    await expect(
        dispatchRelease(
            repository,
            {},
            _createRunner({
                [`gh release view ${tag}`]: { exitCode: 1, stderr: "You are not logged into any GitHub hosts." }
            }).run
        )
    ).rejects.toThrow(/Could not check existing release .*not logged into/i);

    await expect(
        dispatchRelease(
            repository,
            {},
            _createRunner({
                [`gh release view ${tag}`]: { exitCode: 1, stderr: "error connecting to api.github.com" }
            }).run
        )
    ).rejects.toThrow(/Could not check existing release .*api\.github\.com/i);
});
