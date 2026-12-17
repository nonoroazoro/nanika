import { existsSync } from "node:fs";
import { mkdir, mkdtemp } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { withBuildLock } from "../../build/with-build-lock.ts";
import { resolveResetPaths } from "../../development/resolve-reset-paths.ts";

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
                "tooling/development/resolve-reset-paths.ts",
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
        const dataFiles = [
            join(home, ".nanika/config/nanika.jsonc"),
            join(home, ".nanika/config/extensions/nanika.chat.jsonc"),
            join(home, ".nanika/data/host.db"),
            join(home, ".nanika/cache/backups/config/nanika.jsonc"),
            join(home, ".nanika/logs/nanika.log"),
            join(home, ".nanika/run/nanika.instance.sock"),
            ...(process.platform === "darwin"
                ? [join(home, "Library/Preferences/nanika.desktop.plist")]
                : [join(home, ".nanika/cache/webview/cookies")])
        ];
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
                    USERPROFILE: home
                }
            });
            return {
                code: await child.exited,
                stdout: await new Response(child.stdout).text(),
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
            expect(result.stdout).toContain(`Remove ${join(home, ".nanika")}`);
            if (process.platform === "darwin")
            {
                expect(result.stdout).toContain(`Remove ${join(home, "Library/Preferences/nanika.desktop.plist")}`);
                expect(result.stdout).not.toContain("nanika-desktop.binarycookies");
            }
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

test("resolveResetPaths resolves ~/.nanika on supported platforms and validates home directories", () =>
{
    const darwin = resolveResetPaths({ HOME: "  /Users/alice  " }, "darwin");
    expect(darwin.at(-1)).toBe("/Users/alice/.nanika");
    expect(darwin).not.toContain("/Users/alice/.config/nanika");
    expect(darwin).not.toContain("/Users/alice/Library/Application Support/Nanika");
    expect(darwin).not.toContain("/Users/alice/Library/Caches/Nanika");
    expect(darwin).not.toContain("/Users/alice/Library/Logs/Nanika");
    expect(darwin).toContain("/Users/alice/Library/WebKit/nanika.desktop");
    expect(darwin).toContain("/Users/alice/Library/Preferences/nanika-desktop.plist");

    expect(resolveResetPaths({ USERPROFILE: "  C:\\Users\\alice  " }, "win32")).toEqual([
        "C:\\Users\\alice\\.nanika"
    ]);

    expect(() => resolveResetPaths({ HOME: "/Users/alice" }, "linux")).toThrow(
        /Unsupported development platform/
    );
    expect(() => resolveResetPaths({}, "darwin")).toThrow(/HOME/);
    expect(() => resolveResetPaths({ HOME: "/" }, "darwin")).toThrow(/HOME/);
    expect(() => resolveResetPaths({ HOME: "/Users/../alice" }, "darwin")).toThrow(/HOME/);
    expect(() => resolveResetPaths({ HOME: "relative/home" }, "darwin")).toThrow(/HOME/);
    expect(() => resolveResetPaths({ HOME: "/Users/alice\0/sub" }, "darwin")).toThrow(/HOME/);

    expect(() => resolveResetPaths({}, "win32")).toThrow(/USERPROFILE/);
    expect(() => resolveResetPaths({ USERPROFILE: "C:\\" }, "win32")).toThrow(/USERPROFILE/);
    expect(() => resolveResetPaths({ USERPROFILE: "\\no-drive" }, "win32")).toThrow(/USERPROFILE/);
    expect(() => resolveResetPaths({ USERPROFILE: "\\\\?\\C:\\Users\\alice" }, "win32")).toThrow(
        /USERPROFILE/
    );
    expect(() => resolveResetPaths({ USERPROFILE: "\\\\.\\C:\\Users\\alice" }, "win32")).toThrow(
        /USERPROFILE/
    );
    expect(() => resolveResetPaths({ USERPROFILE: "\\\\server\\..\\share" }, "win32")).toThrow(
        /USERPROFILE/
    );
    expect(() => resolveResetPaths({ USERPROFILE: "C:\\Users\\alice\0" }, "win32")).toThrow(/USERPROFILE/);
});
