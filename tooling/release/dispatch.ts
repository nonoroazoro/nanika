import "../runtime.ts";

import { resolve } from "node:path";

import { readReleaseVersion } from "./version.ts";

type CommandRunner = (command: string[], cwd: string) => { exitCode: number; stderr: string; stdout: string; };

export async function dispatchRelease(
    root: string,
    options: { dryRun?: boolean; prerelease?: boolean; } = {},
    run: CommandRunner = _runCommand
): Promise<{
    branch: string;
    commit: string;
    dispatched: boolean;
    prerelease: boolean;
    tag: string;
    version: string;
}>
{
    const version = await readReleaseVersion(root);
    const tag = `v${version}`;
    const prerelease = Boolean(options.prerelease);

    if (
        run(["git", "diff", "--quiet"], root).exitCode !== 0
        || run(["git", "diff", "--cached", "--quiet"], root).exitCode !== 0
    )
    {
        throw new Error("Commit or stash tracked changes before releasing.");
    }

    const branchResult = run(["git", "symbolic-ref", "--short", "HEAD"], root);
    const branch = branchResult.stdout.trim();
    if (branchResult.exitCode !== 0 || !branch)
    {
        throw new Error("Release must be dispatched from a named branch, not detached HEAD.");
    }

    const commitResult = run(["git", "rev-parse", "HEAD"], root);
    const commit = commitResult.stdout.trim();
    if (commitResult.exitCode !== 0 || !commit)
    {
        throw new Error(`Could not resolve HEAD commit: ${commitResult.stderr.trim()}`);
    }

    const remoteBranch = run(["git", "ls-remote", "--heads", "origin", `refs/heads/${branch}`], root);
    if (remoteBranch.exitCode !== 0)
    {
        throw new Error(`Could not inspect origin/${branch}: ${remoteBranch.stderr.trim()}`);
    }
    const remoteCommit = remoteBranch.stdout.trim().split(/\s+/)[0] ?? "";
    if (remoteCommit !== commit)
    {
        throw new Error(`Push ${branch} to origin before releasing (local HEAD does not match origin/${branch}).`);
    }

    const remoteTag = run(["git", "ls-remote", "--tags", "origin", `refs/tags/${tag}`], root);
    if (remoteTag.exitCode !== 0)
    {
        throw new Error(`Could not inspect remote tag ${tag}: ${remoteTag.stderr.trim()}`);
    }
    if (remoteTag.stdout.trim().length > 0)
    {
        throw new Error(`Tag ${tag} already exists on origin. Bump version first.`);
    }

    const existingRelease = run(["gh", "release", "view", tag], root);
    if (existingRelease.exitCode === 0)
    {
        throw new Error(`Release ${tag} already exists. Bump version first.`);
    }
    if (!/release not found/i.test(existingRelease.stderr))
    {
        throw new Error(
            `Could not check existing release ${tag}: ${
                existingRelease.stderr.trim() || `exit code ${existingRelease.exitCode}`
            }`
        );
    }

    if (options.dryRun)
    {
        return { branch, commit, dispatched: false, prerelease, tag, version };
    }

    const dispatchCommand = ["gh", "workflow", "run", "release.yml", "--ref", branch];
    if (prerelease)
    {
        dispatchCommand.push("-f", "prerelease=true");
    }
    const dispatched = run(dispatchCommand, root);
    if (dispatched.exitCode !== 0)
    {
        throw new Error(`Failed to dispatch release workflow: ${dispatched.stderr.trim()}`);
    }
    return { branch, commit, dispatched: true, prerelease, tag, version };
}

function _runCommand(command: string[], cwd: string): { exitCode: number; stderr: string; stdout: string; }
{
    const result = Bun.spawnSync(command, { cwd, stderr: "pipe", stdout: "pipe", windowsHide: true });
    return {
        exitCode: result.exitCode ?? 1,
        stderr: result.stderr.toString(),
        stdout: result.stdout.toString()
    };
}

if (import.meta.main)
{
    let dryRun = false;
    let prerelease = false;
    for (const arg of process.argv.slice(2))
    {
        if (arg === "--dry-run")
        {
            dryRun = true;
        }
        else if (arg === "--prerelease")
        {
            prerelease = true;
        }
        else
        {
            throw new Error("usage: dispatch.ts [--prerelease] [--dry-run]");
        }
    }
    const result = await dispatchRelease(resolve(import.meta.dirname, "../.."), { dryRun, prerelease });
    if (dryRun)
    {
        console.log(`Ready to release ${result.tag} from ${result.branch} (${result.commit.slice(0, 7)}) [dry-run]`);
    }
    else
    {
        console.log(`Dispatched release.yml for ${result.tag} on ${result.branch} (${result.commit.slice(0, 7)})`);
        console.log("Track progress: gh run list --workflow release.yml --limit 1");
    }
}
