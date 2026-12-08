import { expect, test, vi } from "vitest";

import { PresentationLoader } from "../../src/localization/PresentationLoader.svelte";

import type { LocalizationResourceRequest } from "../../src/generated/LocalizationResourceRequest";
import type { PreparedResources } from "../../src/generated/PreparedResources";

type SettingsResourceRequest = Extract<LocalizationResourceRequest, { surface: "settings"; }>;

test("concurrent presentation runs cancel stale results and keep preparing state coherent", async () =>
{
    const read = vi.fn<(_request: SettingsResourceRequest) => Promise<PreparedResources>>();
    const loader = new PresentationLoader<SettingsResourceRequest>(read);
    const first = Promise.withResolvers<string>();
    const second = Promise.withResolvers<string>();
    const published: string[] = [];

    const firstRun = loader.run(async () => first.promise, value =>
    {
        published.push(value);
    });
    expect(loader.preparing).toBe(true);
    const secondRun = loader.run(async () => second.promise, value =>
    {
        published.push(value);
    });

    first.resolve("stale");
    expect(await firstRun).toBe(false);
    expect(loader.preparing).toBe(true);
    expect(published).toEqual([]);

    second.resolve("fresh");
    expect(await secondRun).toBe(true);
    expect(loader.preparing).toBe(false);
    expect(loader.error).toBeNull();
    expect(published).toEqual(["fresh"]);
});

test("errors from superseded runs do not clobber active state and explicit cancel aborts in-flight work", async () =>
{
    const read = vi.fn<(_request: SettingsResourceRequest) => Promise<PreparedResources>>();
    const loader = new PresentationLoader<SettingsResourceRequest>(read);
    const failing = Promise.withResolvers<string>();

    const cancelledRun = loader.run(async () => failing.promise);
    expect(loader.preparing).toBe(true);
    loader.cancel();
    expect(loader.preparing).toBe(false);

    failing.reject(new Error("aborted bundle"));
    expect(await cancelledRun).toBe(false);
    expect(loader.error).toBeNull();

    const failedRun = loader.run(async () =>
    {
        throw Object.assign(new Error("Host busy"), { kind: "host", code: "localizationBusy" });
    });
    expect(await failedRun).toBe(false);
    expect(loader.error).toMatchObject({ kind: "host", code: "localizationBusy" });
});

test("clears preparing before onSuccess commits and propagates synchronous commit errors", async () =>
{
    const read = vi.fn<(_request: SettingsResourceRequest) => Promise<PreparedResources>>();
    const loader = new PresentationLoader<SettingsResourceRequest>(read);
    let preparingDuringCommit: boolean | null = null;
    let errorDuringCommit: unknown = "unset";

    const ok = await loader.run(async () => "ready", () =>
    {
        preparingDuringCommit = loader.preparing;
        errorDuringCommit = loader.error;
    });
    expect(ok).toBe(true);
    expect(preparingDuringCommit).toBe(false);
    expect(errorDuringCommit).toBeNull();

    await expect(
        loader.run(async () => "value", () =>
        {
            throw new Error("commit failure");
        })
    ).rejects.toThrow("commit failure");
    expect(loader.preparing).toBe(false);
    expect(loader.error).toBeNull();
});
