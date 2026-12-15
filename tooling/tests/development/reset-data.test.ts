import { access, chmod, lstat, mkdtemp, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, vi } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { resetData } from "../../development/reset-data.ts";

test("reset removes all owned data, skips missing paths, and remains safe to repeat", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-test-"));
    try
    {
        const data = join(root, "Nanika");
        const config = join(root, "config");
        const webview = join(root, "WebKit");
        const missing = join(root, "missing");
        await Bun.write(join(data, "host.db"), "history");
        await Bun.write(join(data, "extensions/com.nanika.chat/state.db"), "selection");
        await Bun.write(join(config, "nanika.jsonc"), "settings");
        await Bun.write(join(config, "extensions.jsonc"), "registry");
        await Bun.write(join(config, "extensions/com.nanika.chat.jsonc"), "provider");
        await Bun.write(join(config, "extensions/com.nanika.chat.tmp-interrupted"), "partial");
        await Bun.write(join(root, "keep.txt"), "unrelated");
        await Bun.write(join(webview, "cookies"), "browser data");
        const logs: string[] = [];
        const logSpy = vi.spyOn(console, "log").mockImplementation((...args) =>
        {
            logs.push(args.join(" "));
        });
        try
        {
            await resetData([config, webview, missing, data]);
        }
        finally
        {
            logSpy.mockRestore();
        }
        expect(logs.some(line => line.includes(missing))).toBe(false);
        expect(logs.some(line => line.includes(data))).toBe(true);
        await expect(access(data)).rejects.toThrow();
        await expect(access(config)).rejects.toThrow();
        await expect(access(webview)).rejects.toThrow();
        expect(await Bun.file(join(config, "nanika.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/com.nanika.chat.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/com.nanika.chat.tmp-interrupted")).exists()).toBe(false);
        expect(await Bun.file(join(webview, "cookies")).exists()).toBe(false);
        expect(await Bun.file(join(root, "keep.txt")).text()).toBe("unrelated");
        await resetData([config, webview, missing, data]);
    }
    finally
    {
        await removePath(root);
    }
});

test("reset removes dangling symlink targets without error", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-dangling-"));
    try
    {
        const data = join(root, "Nanika");
        const dangling = join(root, "dangling");
        await symlink(join(root, "nonexistent-target"), dangling);
        await resetData([dangling, data]);
        await expect(lstat(dangling)).rejects.toThrow();
    }
    finally
    {
        await removePath(root);
    }
});

test("reset removes configuration symlinks without following them", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-link-"));
    try
    {
        const data = join(root, "Nanika");
        const outside = join(root, "outside");
        await Bun.write(join(outside, "keep"), "untouched");
        await Bun.write(join(data, "history"), "data");
        await symlink(outside, join(data, "config"), process.platform === "win32" ? "junction" : "dir");
        await resetData([data]);
        await expect(access(data)).rejects.toThrow();
        expect(await Bun.file(join(outside, "keep")).text()).toBe("untouched");
    }
    finally
    {
        await removePath(root);
    }
});

test.runIf(process.platform === "darwin")("reset removes read-only subdirectories inside application data", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-locked-"));
    try
    {
        const data = join(root, "Nanika");
        const locked = join(data, "locked-cache");
        await Bun.write(join(locked, "entry.db"), "cached");
        await chmod(locked, 0o555);
        await resetData([data]);
        await expect(access(data)).rejects.toThrow();
    }
    finally
    {
        await removePath(root);
    }
});

test("reset unlinks top-level live symlinks without deleting target contents", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-top-link-"));
    try
    {
        const outside = join(root, "outside");
        const topLink = join(root, ".nanika");
        await Bun.write(join(outside, "keep.txt"), "untouched");
        await symlink(outside, topLink, process.platform === "win32" ? "junction" : "dir");
        await resetData([topLink]);
        await expect(lstat(topLink)).rejects.toThrow();
        expect(await Bun.file(join(outside, "keep.txt")).text()).toBe("untouched");
    }
    finally
    {
        await removePath(root);
    }
});
