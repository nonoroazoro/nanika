import { chmod, mkdir, mkdtemp, rm, symlink } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { expect, test } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { generateTypes } from "../../types/generate.ts";

import type { BuildCommand } from "../../build/BuildCommand.ts";

test("detects stale isolation allowlist without overwriting existing files", async () =>
{
    const root = await _createRoot();
    try
    {
        const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
        const generatedPath = join(root, "apps/desktop/frontend/src/generated/Sample.ts");
        await Bun.write(isolationPath, "window.__NANIKA_ALLOWED__ = ['old'];\n");
        await Bun.write(generatedPath, "export type Sample = { id: string; };\n");

        await expect(
            generateTypes(
                root,
                join(root, "target"),
                _fakeBuildCommand("window.__NANIKA_ALLOWED__ = ['new'];\n"),
                false
            )
        ).rejects.toThrow("Isolation allowlist is stale");
        expect(await Bun.file(isolationPath).text()).toBe("window.__NANIKA_ALLOWED__ = ['old'];\n");
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});

test.runIf(process.platform === "darwin")("rejects symlinked isolation allowlist file", async () =>
{
    const root = await _createRoot();
    try
    {
        const outside = join(root, "outside.js");
        const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
        await mkdir(dirname(isolationPath), { recursive: true });
        await Bun.write(outside, "keep");
        await symlink(outside, isolationPath);

        await expect(
            generateTypes(root, join(root, "target"), _fakeBuildCommand("new-isolation"), true)
        ).rejects.toThrow("symbolic link");
        expect(await Bun.file(outside).text()).toBe("keep");
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});

test.runIf(process.platform === "darwin")(
    "rolls back isolation allowlist if type publication fails before commit",
    async () =>
    {
        const root = await _createRoot();
        try
        {
            const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
            const outsideDir = join(root, "outside");
            const generatedDir = join(root, "apps/desktop/frontend/src/generated");
            await Bun.write(isolationPath, "previous-isolation");
            await mkdir(outsideDir, { recursive: true });
            await mkdir(dirname(generatedDir), { recursive: true });
            await symlink(outsideDir, generatedDir, "dir");

            await expect(
                generateTypes(root, join(root, "target"), _fakeBuildCommand("updated-isolation"), true)
            ).rejects.toThrow("symbolic links");
            expect(await Bun.file(isolationPath).text()).toBe("previous-isolation");
        }
        finally
        {
            await rm(root, { recursive: true, force: true });
        }
    }
);

test.runIf(process.platform === "darwin")(
    "preserves committed isolation allowlist when post-commit backup cleanup fails",
    async () =>
    {
        const root = await _createRoot();
        const generatedDir = join(root, "apps/desktop/frontend/src/generated");
        const lockedDir = join(generatedDir, "locked");
        const targetDir = join(root, "target");
        try
        {
            const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
            await Bun.write(isolationPath, "previous-isolation");
            await Bun.write(join(lockedDir, "Stale.ts"), "export type Stale = boolean;\n");
            await chmod(lockedDir, 0o555);

            await expect(
                generateTypes(root, targetDir, _fakeBuildCommand("committed-isolation"), true)
            ).rejects.toThrow();

            // Both generated types and the isolation allowlist must remain aligned on the new commit.
            expect(await Bun.file(isolationPath).text()).toBe("committed-isolation");
            expect(await Bun.file(join(generatedDir, "Sample.ts")).text()).toBe(
                "export type Sample = { id: string; };\n"
            );
        }
        finally
        {
            await removePath(root);
        }
    }
);

test("commits generated types and isolation allowlist atomically on update", async () =>
{
    const root = await _createRoot();
    try
    {
        const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
        const generatedPath = join(root, "apps/desktop/frontend/src/generated/Sample.ts");
        await generateTypes(
            root,
            join(root, "target"),
            _fakeBuildCommand("window.__NANIKA_ALLOWED__ = ['new'];\n"),
            true
        );

        expect(await Bun.file(isolationPath).text()).toBe("window.__NANIKA_ALLOWED__ = ['new'];\n");
        expect(await Bun.file(generatedPath).text()).toBe("export type Sample = { id: string; };\n");
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});

test("leaves existing isolation allowlist untouched when pre-commit destination validation fails", async () =>
{
    const root = await _createRoot();
    try
    {
        const isolationPath = join(root, "apps/desktop/shell/isolation/index.js");
        const unexpectedPath = join(root, "apps/desktop/frontend/src/generated/stray.txt");
        await Bun.write(isolationPath, "previous-isolation");
        await Bun.write(unexpectedPath, "not-ts");

        await expect(
            generateTypes(root, join(root, "target"), _fakeBuildCommand("updated-isolation"), true)
        ).rejects.toThrow("Unexpected generated entry");

        expect(await Bun.file(isolationPath).text()).toBe("previous-isolation");
        expect(await Bun.file(unexpectedPath).text()).toBe("not-ts");
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});

async function _createRoot(): Promise<string>
{
    const base = resolve(import.meta.dirname, "../../../target/test-work");
    await mkdir(base, { recursive: true });
    const root = await mkdtemp(join(base, "generate-test-"));
    await Bun.write(join(root, "dprint.json"), "{}\n");
    return root;
}

function _fakeBuildCommand(isolationSource: string): BuildCommand
{
    return async (command, _cwd, env) =>
    {
        if (command[0] === "cargo" && env?.NANIKA_TYPES_OUTPUT)
        {
            const outputDir = env.NANIKA_TYPES_OUTPUT;
            await Bun.write(join(outputDir, "Sample.ts"), "export type Sample = { id: string; };\n");
            await Bun.write(join(dirname(outputDir), "contracts.ts"), "export type Contracts = Sample;\n");
            await Bun.write(join(dirname(outputDir), "isolation-index.js"), isolationSource);
        }
    };
}
