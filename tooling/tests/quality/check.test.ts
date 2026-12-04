import { mkdir, mkdtemp, readdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { expect, test } from "vitest";

const repository = resolve(import.meta.dirname, "../../..");

test.runIf(process.platform === "darwin").each(["SIGINT", "SIGTERM"] as const)(
    "%s waits for descendants and retains output until the next invocation",
    async signal =>
    {
        const fixture = await _fixture();
        let check: Bun.Subprocess<"ignore", "pipe", "pipe"> | undefined;
        const descendants: number[] = [];
        try
        {
            await Bun.write(
                join(fixture, "worker.ts"),
                `
                const child = Bun.spawn(["bun", "descendant.ts"], { stdout: "inherit", stderr: "inherit" });
                await child.exited;
            `
            );
            await Bun.write(
                join(fixture, "descendant.ts"),
                `
                const stop = async () => {
                    await Bun.sleep(150);
                    await Bun.write(process.env.CARGO_TARGET_DIR + "/last-write", "done");
                    await Bun.write("stopped", "done");
                    process.exit(0);
                };
                process.once("SIGINT", () => void stop());
                process.once("SIGTERM", () => void stop());
                await Bun.write("ready.json", JSON.stringify({ pid: process.pid, parent: process.ppid }));
                await Bun.write("ready", "done");
                setInterval(() => {}, 1000);
            `
            );
            check = Bun.spawn(["bun", "tooling/quality/check.ts", "--all"], {
                cwd: fixture,
                stdout: "pipe",
                stderr: "pipe"
            });
            await _waitForFile(join(fixture, "ready"));
            const ready = await Bun.file(join(fixture, "ready.json")).json() as {
                parent: number;
                pid: number;
            };
            descendants.push(ready.pid, ready.parent);
            check.kill(signal);
            const [exitCode, stderr] = await Promise.all([check.exited, new Response(check.stderr).text()]);
            expect(exitCode).not.toBe(0);
            await _waitForFile(join(fixture, "stopped"));
            expect(await Bun.file(join(fixture, "stopped")).text()).toBe("done");
            expect(stderr).toContain(signal);
            expect((await readdir(join(fixture, "target"))).sort(), stderr).toEqual([
                ".build-locks",
                "cargo",
                "check-work"
            ]);
            expect(_running(ready.pid)).toBe(false);
            expect(await Bun.file(join(fixture, "later-stage")).exists()).toBe(false);
        }
        finally
        {
            for (const pid of descendants)
            {
                _kill(pid);
            }
            if (check)
            {
                check.kill();
                await check.exited;
            }
            await rm(fixture, { recursive: true, force: true });
        }
    }
);

test("a failed command preserves its exit cause and stops before later stages", async () =>
{
    const fixture = await _fixture();
    try
    {
        await Bun.write(join(fixture, "worker.ts"), "process.exit(23);");
        const check = Bun.spawn(["bun", "tooling/quality/check.ts", "--all"], {
            cwd: fixture,
            stdout: "pipe",
            stderr: "pipe"
        });
        const [exitCode, stderr] = await Promise.all([check.exited, new Response(check.stderr).text()]);
        expect(exitCode).not.toBe(0);
        expect(stderr).toContain("failed: 23");
        expect((await readdir(join(fixture, "target"))).filter(name => !name.startsWith(".build-lock"))).toEqual([
            "cargo",
            "check-work"
        ]);
        expect(await Bun.file(join(fixture, "later-stage")).exists()).toBe(false);
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});

test("full validation without explicit scope exits before creating build output", async () =>
{
    const fixture = await _fixture();
    try
    {
        const check = Bun.spawn(["bun", "tooling/quality/check.ts"], {
            cwd: fixture,
            stdout: "pipe",
            stderr: "pipe"
        });
        const [code, stderr] = await Promise.all([check.exited, new Response(check.stderr).text()]);
        expect(code).not.toBe(0);
        expect(stderr).toContain("requires --all");
        expect(await Bun.file(join(fixture, "target/.build-locks/cargo.sqlite")).exists()).toBe(false);
    }
    finally
    {
        await rm(fixture, { recursive: true, force: true });
    }
});

async function _fixture(): Promise<string>
{
    const fixtureRoot = process.env.CARGO_TARGET_DIR ?? join(repository, "target/test-work");
    await mkdir(fixtureRoot, { recursive: true });
    const directory = await mkdtemp(join(fixtureRoot, "check-test-"));
    await mkdir(join(directory, "tooling/quality"), { recursive: true });
    await mkdir(join(directory, "tooling/build"), { recursive: true });
    await mkdir(join(directory, "tooling/types"), { recursive: true });
    await Bun.write(join(directory, "tooling/types/generate.ts"), "export async function generateTypes() {};");
    await mkdir(join(directory, "apps/desktop/frontend/src"), { recursive: true });
    await mkdir(join(directory, "engine"));
    for (
        const file of [
            "bunfig.toml",
            "tooling/runtime.ts",
            "tooling/quality/check.ts",
            "tooling/quality/OwnedProcess.ts",
            "tooling/quality/process-tree.ts",
            "tooling/build/with-build-target.ts",
            "tooling/build/with-build-lock.ts"
        ]
    )
    {
        await Bun.write(join(directory, file), Bun.file(join(repository, file)));
    }
    await Bun.write(
        join(directory, "package.json"),
        JSON.stringify({
            engines: { bun: ">=1.3.6" }
        })
    );
    await Bun.write(
        join(directory, "tooling/build/build-extensions.ts"),
        `export async function buildExtensions(_target, _profile, run) {
            await run(["bun", "worker.ts"]);
            return "{}";
        }`
    );
    await Bun.write(join(directory, "tooling/syntax/resources.ts"), "await Bun.write('later-stage', 'unexpected');");
    return directory;
}

async function _waitForFile(path: string): Promise<void>
{
    const deadline = performance.now() + 5000;
    while (!(await Bun.file(path).exists()))
    {
        if (performance.now() >= deadline)
        {
            throw new Error(`Fixture did not become ready: ${path}`);
        }
        await Bun.sleep(10);
    }
}

function _running(pid: number): boolean
{
    try
    {
        process.kill(pid, 0);
        return true;
    }
    catch (error)
    {
        if (error instanceof Error && "code" in error && error.code === "ESRCH")
        {
            return false;
        }
        throw error;
    }
}

function _kill(pid: number): void
{
    try
    {
        process.kill(pid, "SIGKILL");
    }
    catch (error)
    {
        if (!(error instanceof Error && "code" in error && error.code === "ESRCH"))
        {
            throw error;
        }
    }
}
