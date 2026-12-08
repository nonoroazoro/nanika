import { existsSync } from "node:fs";
import { chmod, mkdir, mkdtemp, symlink } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { withBuildLock } from "../../build/with-build-lock.ts";

test("manual clean deletes the entire repository target, ignores cwd and tolerates an absent target", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const root = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(root, { recursive: true });
    const fixture = await mkdtemp(join(root, "clean-test-"));
    try
    {
        for (
            const file of [
                "tooling/runtime.ts",
                "tooling/build/clean.ts",
                "tooling/build/cleanup.ts",
                "tooling/build/cleanup-step.ts",
                "tooling/build/remove-path.ts",
                "tooling/build/with-build-lock.ts"
            ]
        )
        {
            await Bun.write(join(fixture, file), Bun.file(join(repository, file)));
        }
        await Bun.write(
            join(fixture, "tooling/development/processes.ts"),
            'export function nanikaProcesses() { return Bun.file(new URL("../../running", import.meta.url)).size ? ["123"] : []; }'
        );
        await Bun.write(join(fixture, "package.json"), JSON.stringify({ engines: { bun: ">=1.3.6" } }));
        await Bun.write(join(fixture, "target/cargo/debug/deps/object"), "cached compiler output");
        await Bun.write(join(fixture, "target/release/bundle/app"), "published bundle");
        await Bun.write(join(fixture, "target/.build-locks/dev.sqlite"), "lock");
        await Bun.write(join(fixture, "unrelated/target/keep"), "unrelated output");
        await Bun.write(join(fixture, "node_modules/.vite/old"), "cached frontend");
        await Bun.write(join(fixture, "apps/desktop/frontend/dist/old"), "bundled frontend");
        const run = async () =>
        {
            const child = Bun.spawn(["bun", join(fixture, "tooling/build/clean.ts")], {
                stdout: "pipe",
                stderr: "pipe"
            });
            return { code: await child.exited, stderr: await new Response(child.stderr).text() };
        };
        for (const slot of ["cargo", "supervisor", "test"] as const)
        {
            await withBuildLock(fixture, slot, async () =>
            {
                const result = await run();
                expect(result.code).not.toBe(0);
                expect(result.stderr).toContain("Build output is in use");
                expect(existsSync(join(fixture, "target"))).toBe(true);
            });
        }
        await Bun.write(join(fixture, "running"), "active");
        expect((await run()).stderr).toContain("Stop the running Nanika");
        expect(existsSync(join(fixture, "target"))).toBe(true);
        await removePath(join(fixture, "running"));
        await Bun.write(join(fixture, "unrelated/linked-target/keep.txt"), "outside");
        await symlink(
            join(fixture, "unrelated/linked-target"),
            join(fixture, "target/external-link"),
            process.platform === "win32" ? "junction" : "dir"
        );
        if (process.platform === "darwin")
        {
            await Bun.write(join(fixture, "target/locked-dir/file.txt"), "read-only parent");
            await chmod(join(fixture, "target/locked-dir"), 0o555);
        }
        for (let attempt = 0; attempt < 2; attempt++)
        {
            const child = Bun.spawn(["bun", join(fixture, "tooling/build/clean.ts")], {
                cwd: join(fixture, "unrelated"),
                stdout: "pipe",
                stderr: "pipe"
            });
            const [exitCode, stderr] = await Promise.all([child.exited, new Response(child.stderr).text()]);
            expect(exitCode, stderr).toBe(0);
            expect(existsSync(join(fixture, "target"))).toBe(false);
            expect(existsSync(join(fixture, "node_modules/.vite"))).toBe(false);
            expect(existsSync(join(fixture, "apps/desktop/frontend/dist"))).toBe(false);
            expect(await Bun.file(join(fixture, "unrelated/target/keep")).text()).toBe("unrelated output");
            expect(await Bun.file(join(fixture, "unrelated/linked-target/keep.txt")).text()).toBe("outside");
        }
    }
    finally
    {
        await removePath(fixture);
    }
});
