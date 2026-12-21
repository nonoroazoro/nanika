import "../runtime.ts";

import { copyFile, mkdir, rm } from "node:fs/promises";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { buildExtensions } from "./build-extensions.ts";
import { publishBundle } from "./publish-bundle.ts";
import { withBuildTarget } from "./with-build-target.ts";
import { nanikaProcesses } from "../development/processes.ts";

const mode = process.argv[2];
if (mode !== "dev" && mode !== "build")
{
    throw new Error("usage: run.ts <dev|build>");
}
const root = fileURLToPath(new URL("../..", import.meta.url));
const desktop = join(root, "apps/desktop");
const profile = mode === "build" ? "release" : "debug";

await withBuildTarget(root, mode, async (target, run) =>
{
    if (mode === "dev" && nanikaProcesses().length !== 0)
    {
        throw new Error("Stop the running Nanika instance before starting another development mode.");
    }
    const cargoTarget = join(root, "target/cargo");
    const config = await buildExtensions(target, profile, run, cargoTarget);
    if (mode === "dev")
    {
        const { runDev } = await import("../development/run-dev.ts");
        await runDev(root, config, run);
        return;
    }
    const command = ["bun", join(root, "node_modules/@tauri-apps/cli/tauri.js"), "build"];
    if (process.platform === "win32")
    {
        command.push("--no-bundle");
    }
    // Clear only staging bundles to prevent publishing stale output; retain the cache and published bundle.
    await rm(join(cargoTarget, profile, "bundle"), { recursive: true, force: true });
    command.push("--config", config);
    await run(command, desktop);
    if (process.platform === "win32")
    {
        await _stageWindowsBundle(root, cargoTarget, profile, config);
    }
    await publishBundle(join(cargoTarget, profile, "bundle"), join(root, "target", profile));
});

async function _stageWindowsBundle(
    repoRoot: string,
    cargoTarget: string,
    buildProfile: string,
    config: string
): Promise<void>
{
    const parsed = JSON.parse(config) as {
        bundle: { externalBin: string[]; resources: Record<string, string>; };
    };
    const releaseDir = join(cargoTarget, buildProfile);
    const appDir = join(releaseDir, "bundle/windows/Nanika");
    await mkdir(appDir, { recursive: true });
    await copyFile(join(releaseDir, "nanika-desktop.exe"), join(appDir, "Nanika.exe"));
    for (const entry of parsed.bundle.externalBin)
    {
        const binary = `${basename(entry)}.exe`;
        await copyFile(join(releaseDir, binary), join(appDir, binary));
    }
    const shellDir = join(repoRoot, "apps/desktop/shell");
    for (const [source, targetRel] of Object.entries(parsed.bundle.resources))
    {
        const destination = join(appDir, targetRel);
        await mkdir(dirname(destination), { recursive: true });
        await copyFile(resolve(shellDir, source), destination);
    }
}
