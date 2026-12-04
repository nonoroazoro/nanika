import { mkdtemp, rm, symlink } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "vitest";

import { resetData } from "../../development/reset-data.ts";

test("reset removes relocated settings and platform data but preserves unrelated files", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-test-"));
    try
    {
        const data = join(root, "Nanika");
        const config = join(root, "relocated");
        const webview = join(root, "WebKit");
        await Bun.write(join(data, "bootstrap.jsonc"), JSON.stringify({ formatVersion: 1, configRoot: config }));
        await Bun.write(join(data, "databases/nanika.db"), "history");
        await Bun.write(join(data, "extension-data/chat/state.db"), "selection");
        await Bun.write(join(config, "nanika.jsonc"), "settings");
        await Bun.write(join(config, "extensions.jsonc"), "registry");
        await Bun.write(join(config, "extensions/chat/settings.jsonc"), "provider");
        await Bun.write(join(config, "extensions/chat/settings.tmp-interrupted"), "partial");
        await Bun.write(join(config, "keep.txt"), "unrelated");
        await Bun.write(join(webview, "cookies"), "browser data");
        await resetData(data, [webview]);
        expect(await Bun.file(join(data, "bootstrap.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "nanika.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/chat/settings.jsonc")).exists()).toBe(false);
        expect(await Bun.file(join(config, "extensions/chat/settings.tmp-interrupted")).exists()).toBe(false);
        expect(await Bun.file(join(webview, "cookies")).exists()).toBe(false);
        expect(await Bun.file(join(config, "keep.txt")).text()).toBe("unrelated");
        await resetData(data, [webview]);
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});

test("reset refuses an unreadable locator or linked configuration before deleting data", async () =>
{
    const root = await mkdtemp(join(tmpdir(), "nanika-reset-invalid-"));
    try
    {
        const data = join(root, "Nanika");
        const config = join(root, "linked");
        const outside = join(root, "outside");
        await Bun.write(join(outside, "keep"), "untouched");
        await Bun.write(join(data, "history"), "untouched");
        await Bun.write(join(data, "bootstrap.jsonc"), "{broken");
        await expect(resetData(data, [])).rejects.toThrow();
        await symlink(outside, config, process.platform === "win32" ? "junction" : "dir");
        await Bun.write(join(data, "bootstrap.jsonc"), JSON.stringify({ formatVersion: 1, configRoot: config }));
        await expect(resetData(data, [])).rejects.toThrow("symbolic");
        expect(await Bun.file(join(data, "history")).text()).toBe("untouched");
        expect(await Bun.file(join(outside, "keep")).text()).toBe("untouched");
    }
    finally
    {
        await rm(root, { recursive: true, force: true });
    }
});
