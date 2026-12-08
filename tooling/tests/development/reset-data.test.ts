import { access, chmod, mkdtemp, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "vitest";

import { removePath } from "../../build/remove-path.ts";
import { resetData } from "../../development/reset-data.ts";

test("reset removes all owned data and remains safe to repeat", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-test-"));
    try
    {
        const data = join(root, "Nanika");
        const config = join(data, "config");
        const webview = join(root, "WebKit");
        await Bun.write(join(data, "databases/nanika.db"), "history");
        await Bun.write(join(data, "extension-data/chat/state.db"), "selection");
        await Bun.write(join(config, "nanika.jsonc"), "settings");
        await Bun.write(join(config, "extensions.jsonc"), "registry");
        await Bun.write(join(config, "extensions/chat/settings.jsonc"), "provider");
        await Bun.write(join(config, "extensions/chat/settings.tmp-interrupted"), "partial");
        await Bun.write(join(root, "keep.txt"), "unrelated");
        await Bun.write(join(webview, "cookies"), "browser data");
        await resetData(data, [webview]);
        await expect(access(data)).rejects.toThrow();
        await expect(access(webview)).rejects.toThrow();
        expect(await Bun.file(join(config, "nanika.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/chat/settings.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/chat/settings.tmp-interrupted")).exists()).toBe(false);
        expect(await Bun.file(join(webview, "cookies")).exists()).toBe(false);
        expect(await Bun.file(join(root, "keep.txt")).text()).toBe("unrelated");
        await resetData(data, [webview]);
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
        await resetData(data, []);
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
        await resetData(data, []);
        await expect(access(data)).rejects.toThrow();
    }
    finally
    {
        await removePath(root);
    }
});
