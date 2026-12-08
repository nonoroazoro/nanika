import { existsSync } from "node:fs";
import { mkdir, mkdtemp } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { withBuildLock } from "../../build/with-build-lock.ts";

test("reset removes Nanika data without touching build outputs or requiring build locks", async () =>
{
    const repository = resolve(import.meta.dirname, "../../..");
    const root = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(root, { recursive: true });
    const fixture = await mkdtemp(join(root, "reset-test-"));
    try
    {
        for (
            const file of [
                "tooling/runtime.ts",
                "tooling/development/reset.ts",
                "tooling/development/reset-data.ts",
                "tooling/build/cleanup-step.ts",
                "tooling/build/remove-path.ts"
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

        const home = join(fixture, "home");
        const dataFiles = process.platform === "darwin"
            ? [
                join(home, "Library/Application Support/Nanika/databases/nanika.db"),
                join(home, "Library/Caches/Nanika/state"),
                join(home, "Library/WebKit/app.nanika/cookies")
            ]
            : [join(home, "Nanika/databases/nanika.db"), join(home, "app.nanika/cookies")];
        for (const file of dataFiles)
        {
            await Bun.write(file, "user-state");
        }

        const buildFiles = [
            join(fixture, "target/cargo/keep"),
            join(fixture, "node_modules/.vite/keep"),
            join(fixture, "apps/desktop/frontend/dist/keep")
        ];
        for (const file of buildFiles)
        {
            await Bun.write(file, "build-output");
        }

        const run = async () =>
        {
            const child = Bun.spawn(["bun", join(fixture, "tooling/development/reset.ts")], {
                stdout: "pipe",
                stderr: "pipe",
                env: {
                    ...process.env,
                    HOME: home,
                    LOCALAPPDATA: home
                }
            });
            return {
                code: await child.exited,
                stderr: await new Response(child.stderr).text()
            };
        };

        await Bun.write(join(fixture, "running"), "active");
        const blocked = await run();
        expect(blocked.code).not.toBe(0);
        expect(blocked.stderr).toContain("Stop the running Nanika instance before resetting.");
        for (const file of dataFiles)
        {
            expect(existsSync(file)).toBe(true);
        }
        for (const file of buildFiles)
        {
            expect(existsSync(file)).toBe(true);
        }

        await removePath(join(fixture, "running"));

        await withBuildLock(fixture, "cargo", async () =>
        {
            const result = await run();
            expect(result.code, result.stderr).toBe(0);
        });

        for (const file of dataFiles)
        {
            expect(existsSync(file)).toBe(false);
        }
        for (const file of buildFiles)
        {
            expect(await Bun.file(file).text()).toBe("build-output");
        }
    }
    finally
    {
        await removePath(fixture);
    }
});
