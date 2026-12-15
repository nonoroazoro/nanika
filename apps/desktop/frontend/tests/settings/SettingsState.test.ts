import assert from "node:assert/strict";
import { test } from "vitest";

import { configurationSchema } from "../../fixtures/configuration";
import { SettingsState } from "../../src/settings/SettingsState.svelte.ts";
import { prepareSetting } from "../../src/settings/validation.ts";

import type { ConfigurationSchema } from "../../src/generated/ConfigurationSchema";
import type { JsonValue } from "../../src/generated/serde_json/JsonValue";
import type { SettingsResult } from "../../src/settings/SettingsResult";

function _result<T>(values: T): SettingsResult<T>
{
    return { values, saved: values, effective: values, error: null };
}

function _gate<T>(): { promise: Promise<T>; resolve: (value: T) => void; }
{
    let resolve!: (value: T) => void;
    const promise = new Promise<T>(complete =>
    {
        resolve = complete;
    });
    return { promise, resolve };
}

test("one operation per field, isolated patches, and independent editing", async () =>
{
    const gate = _gate<undefined>();
    let saved = { enabled: false, title: "Before", nested: { limit: 10 } };
    const patches: unknown[] = [];
    const state = new SettingsState(_result(saved), async ({ key, value }) =>
    {
        patches.push({ key, value });
        await gate.promise;
        saved = { ...saved, [key]: value };
        return _result(saved);
    });
    const untouched = state.values.nested;
    const first = state.change("enabled", true);
    await Promise.resolve();
    state.edit("title", "After");
    assert.equal(state.phase.get("title"), undefined);
    assert.equal(state.values.title, "After");
    const second = state.commit("title");
    assert.equal(state.phase.get("title"), "queued");
    assert.equal(patches.length, 1);
    gate.resolve(undefined);
    await Promise.all([first, second]);
    assert.deepEqual(patches, [{ key: "enabled", value: true }, { key: "title", value: "After" }]);
    assert.equal(state.values.nested, untouched, "unrelated reactive object identity remains stable");
    assert.equal(state.values.enabled, true);
});

test("terminal backend facts determine saved and effective state independently", async () =>
{
    for (
        const result of [
            {
                values: { enabled: true },
                saved: { enabled: true },
                effective: null,
                error: { code: "savedButNotApplied", cause: { kind: "host", code: "invocationFailed" } }
            },
            {
                values: { enabled: false },
                saved: { enabled: false },
                effective: null,
                error: { code: "rejected", cause: { kind: "host", code: "operationPending" } }
            },
            {
                values: { enabled: true },
                saved: { enabled: false },
                effective: { enabled: true },
                error: { code: "appliedButNotSaved", detail: "Original persistence diagnostic" }
            }
        ] satisfies Array<SettingsResult<{ enabled: boolean; }>>
    )
    {
        const gate = _gate<SettingsResult<{ enabled: boolean; }>>();
        const state = new SettingsState(_result({ enabled: false }), async () => gate.promise);
        const operation = state.change("enabled", true);
        await Promise.resolve();
        assert.equal(state.phase.get("enabled"), "running");
        assert.equal(state.saved.enabled, false, "submission does not imply persistence");
        gate.resolve(result);
        await operation;
        assert.equal(state.phase.get("enabled"), undefined);
        assert.deepEqual(state.saved, result.saved);
        assert.deepEqual(state.values, result.values);
        assert.deepEqual(state.effective, result.effective);
        assert.deepEqual(state.errors.get("enabled"), result.error);
    }
});

test("invalid edits never submit or retry on navigation", async () =>
{
    let writes = 0;
    const state = new SettingsState(_result({ limit: 1 }), async () =>
    {
        writes++;
        return _result({ limit: 1 });
    }, (_key, value) => (value === 0 ? { error: { code: "integerMinimum", constraint: 1, path: [] } } : { value }));
    await state.change("limit", 0);
    state.commitEdits();
    await Promise.resolve();
    assert.equal(writes, 0);
    assert.equal(state.values.limit, 0);
    assert.equal(state.saved.limit, 1);
});

test("reopened operation coalesces edits on the active key and serializes later edits", async () =>
{
    const gate = _gate<SettingsResult<{ enabled: boolean; title: string; }>>();
    const writes: unknown[] = [];
    const state = new SettingsState(_result({ enabled: false, title: "Before" }), async ({ key, value }) =>
    {
        writes.push({ key, value });
        const saved = key === "enabled"
            ? { enabled: value, title: "Before" }
            : { enabled: true, title: typeof value === "string" ? value : "Before" };
        return _result(saved);
    });
    state.resume("enabled", gate.promise);
    const second = state.change("enabled", false);
    const third = state.change("title", "After");
    assert.equal(writes.length, 0);
    gate.resolve(_result({ enabled: true, title: "Before" }));
    await Promise.all([second, third]);
    assert.equal(await state.flushAll("enabled"), true);
    assert.deepEqual(writes, [{ key: "title", value: "After" }, { key: "enabled", value: false }]);
    assert.equal(state.values.enabled, false);
});

test("transport failure clears pending, reports uncertainty, and leaves later edits usable", async () =>
{
    const state = new SettingsState(_result({ enabled: false }), async () =>
    {
        throw new Error("Disconnected");
    });
    await state.change("enabled", true);
    assert.equal(state.phase.get("enabled"), undefined);
    assert.equal(state.effective, null);
    assert.deepEqual(state.errors.get("enabled"), {
        kind: "host",
        code: "invocationUnconfirmed",
        detail: "Disconnected"
    });
});

test("afterApply storage failure can be reversed to the saved value", async () =>
{
    let writes = 0;
    const state = new SettingsState(_result({ enabled: false }), async ({ value: enabled }) =>
    {
        writes++;
        return writes === 1
            ? {
                values: { enabled: true },
                saved: { enabled: false },
                effective: { enabled: true },
                error: { code: "appliedButNotSaved", detail: "Disk full" }
            }
            : _result({ enabled });
    });
    await state.change("enabled", true);
    await state.change("enabled", false);
    assert.equal(writes, 2);
    assert.equal(state.effective?.enabled, false);
});

test("an explicit unchanged edit retries failed application, but navigation does not", async () =>
{
    let writes = 0;
    const state = new SettingsState(_result({ enabled: false }), async ({ value: enabled }) =>
    {
        writes++;
        return { ..._result({ enabled }), error: writes === 1 ? { kind: "host", code: "invocationFailed" } : null };
    });
    await state.change("enabled", true);
    state.commitEdits();
    await state.commit("enabled");
    assert.equal(writes, 1);
    await state.change("enabled", true);
    assert.equal(writes, 2);
    await state.change("enabled", true);
    assert.equal(writes, 2, "settled equal values do not repeat domain work");
});

test("unrelated completion preserves invalid drafts without retrying their validation", async () =>
{
    const state = new SettingsState(
        _result({ limit: 10, enabled: false }),
        async () => _result({ limit: 10, enabled: true }),
        (
            key,
            value
        ) => (key === "limit" && value === 0
            ? { error: { code: "integerMinimum", constraint: 1, path: [] } }
            : { value })
    );
    await state.change("limit", 0);
    await state.change("enabled", true);
    state.commitEdits();
    await state.commit("limit");
    assert.equal(state.values.limit, 0);
    assert.equal(state.saved.limit, 10);
    assert.deepEqual(state.errors.get("limit"), { code: "integerMinimum", constraint: 1, path: [] });
});

test("schema-valid prototype names remain editable and field-local", async () =>
{
    let saved = { constructor: false, toString: false };
    let writes = 0;
    const state = new SettingsState(_result(saved), async ({ key, value }) =>
    {
        writes++;
        saved = { ...saved, [key]: value };
        return _result(saved);
    });
    assert.equal(state.phase.get("constructor"), undefined);
    assert.equal(state.errors.get("toString"), undefined);
    await state.change("constructor", true);
    await state.change("toString", true);
    assert.equal(writes, 2);
    assert.deepEqual(state.values, { constructor: true, toString: true });
});

test("external refresh preserves newer edits and serializes their write", async () =>
{
    const gate = _gate<SettingsResult<{ enabled: boolean; }>>();
    const writes: boolean[] = [];
    const state = new SettingsState(_result({ enabled: false }), async ({ value: enabled }) =>
    {
        writes.push(enabled);
        return _result({ enabled });
    });
    const refresh = state.refresh(async () => gate.promise);
    const edit = state.change("enabled", false);
    assert.equal(state.values.enabled, false);
    assert.deepEqual(writes, []);
    gate.resolve(_result({ enabled: true }));
    await Promise.all([refresh, edit]);
    assert.deepEqual(writes, [false]);
    assert.equal(state.values.enabled, false);
    assert.equal(state.effective?.enabled, false);
});

const integer: ConfigurationSchema = configurationSchema({
    type: "integer",
    minimum: 1,
    maximum: 5000,
    multipleOf: 1,
    properties: {},
    required: []
});
const text: ConfigurationSchema = configurationSchema({ type: "string", maxLength: 100, properties: {}, required: [] });

test("equivalent numeric drafts never enter the operation queue, including nested values", async () =>
{
    const nested: ConfigurationSchema = configurationSchema({
        type: "array",
        maxItems: 10,
        properties: {},
        required: [],
        items: configurationSchema({
            type: "object",
            properties: { limit: integer, name: text },
            required: ["limit", "name"]
        })
    });
    const cases: Array<{ draft: JsonValue; saved: JsonValue; schema: ConfigurationSchema; }> = [
        { schema: integer, saved: 50, draft: "50" },
        { schema: integer, saved: 50, draft: "0050" },
        {
            schema: { ...integer, type: "integerLimit" },
            saved: { unlimited: true, value: 50 },
            draft: { unlimited: true, value: "0050" }
        },
        { schema: nested, saved: [{ limit: 50, name: "001" }], draft: [{ limit: "0050", name: "001" }] }
    ];
    for (const { schema, saved, draft } of cases)
    {
        const initial = { setting: saved, untouched: { title: "Keep" } };
        let writes = 0;
        const state = new SettingsState<Record<string, JsonValue>>(_result(initial), async () =>
        {
            writes++;
            return _result(initial);
        }, (key, value) => prepareSetting({ setting: schema }, key, value));
        const untouched = state.values.untouched;
        state.edit("setting", draft);
        const commit = state.commit("setting");
        assert.equal(state.phase.has("setting"), false, "no pending state for a semantic no-op");
        assert.equal(state.startedAt.has("setting"), false);
        await commit;
        assert.equal(writes, 0);
        assert.deepEqual(state.values.setting, saved);
        assert.equal(state.values.untouched, untouched);
    }
});

test("writers receive the prepared value while string settings retain their type", async () =>
{
    let saved: Record<string, JsonValue> = { limit: 50, name: "001" };
    const writes: Array<{ key: string; value: JsonValue; }> = [];
    const state = new SettingsState(_result(saved), async ({ key, value }) =>
    {
        writes.push({ key, value });
        saved = { ...saved, [key]: value };
        return _result(saved);
    }, (key, value) => prepareSetting({ limit: integer, name: text }, key, value));
    await state.change("limit", "0051");
    await state.change("name", "1");
    assert.deepEqual(writes, [{ key: "limit", value: 51 }, { key: "name", value: "1" }]);
});

test("preparation rejects incomplete numeric drafts without changing their text or admitting work", async () =>
{
    let writes = 0;
    const state = new SettingsState<Record<string, JsonValue>>(_result({ limit: 50 }), async () =>
    {
        writes++;
        return _result({ limit: 50 });
    }, (key, value) => prepareSetting({ limit: integer }, key, value));
    for (const draft of ["", "-", "1e2", "1.5"])
    {
        await state.change("limit", draft);
        assert.equal(state.values.limit, draft);
        assert.equal(state.phase.has("limit"), false);
        assert.equal(state.errors.has("limit"), true);
    }
    assert.equal(writes, 0);
    await state.change("limit", "0050");
    assert.equal(writes, 0);
    assert.equal(state.errors.has("limit"), false);
    assert.equal(state.values.limit, 50);
});

test("canonical equality does not suppress an explicit retry after failed application", async () =>
{
    let writes = 0;
    const state = new SettingsState<Record<string, JsonValue>>(_result({ limit: 50 }), async ({ value }) =>
    {
        writes++;
        return {
            ..._result({ limit: value }),
            error: writes === 1 ? { kind: "host", code: "invocationFailed" } : null
        };
    }, (key, value) => prepareSetting({ limit: integer }, key, value));
    await state.change("limit", "51");
    state.commitEdits();
    assert.equal(writes, 1);
    await state.change("limit", "0051");
    assert.equal(writes, 2);
    await state.change("limit", "51");
    assert.equal(writes, 2);
});

test("lifecycle observations follow accepted writes and preserve uncommitted drafts", async () =>
{
    const gate = _gate<SettingsResult<{ enabled: boolean; title: string; }>>();
    const initial = { enabled: false, title: "Saved" };
    const state = new SettingsState(_result(initial), async () => gate.promise);
    const writing = state.change("enabled", true);
    state.edit("title", "Draft");
    let latest = { ..._result(initial), effective: null } as SettingsResult<typeof initial>;
    state.observe(() => latest);
    latest = { ..._result({ enabled: true, title: "Saved" }), effective: null };
    state.observe(() => latest);
    gate.resolve(_result({ enabled: true, title: "Saved" }));
    await writing;
    await Promise.resolve();
    assert.equal(state.effective, null);
    assert.equal(state.saved.enabled, true);
    assert.equal(state.values.title, "Draft");
});

test("mid-flight same-key edit auto-commits after active write without overwriting draft, and flush returns settled validity", async () =>
{
    const firstGate = _gate<SettingsResult<{ proxy: string; }>>();
    const writes: string[] = [];
    let current = { proxy: "" };
    const state = new SettingsState(_result(current), async ({ value }) =>
    {
        writes.push(value);
        if (writes.length === 1)
        {
            const result = await firstGate.promise;
            current = result.saved;
            return result;
        }
        current = { proxy: value };
        return _result(current);
    }, (key, value) => (value === "bad" ? { error: { code: "unknownSetting", path: [key] } } : { value }));

    const firstCommit = state.change("proxy", "http://127.0.0.1:8888");
    await Promise.resolve();
    state.edit("proxy", "http://127.0.0.1:7890");
    assert.equal(state.values.proxy, "http://127.0.0.1:7890");
    firstGate.resolve(_result({ proxy: "http://127.0.0.1:8888" }));
    await firstCommit;
    assert.equal(state.values.proxy, "http://127.0.0.1:7890");
    assert.equal(await state.flushAll("proxy"), true);
    assert.deepEqual(writes, ["http://127.0.0.1:8888", "http://127.0.0.1:7890"]);

    state.edit("proxy", "bad");
    assert.equal(await state.flushAll("proxy"), false);
    assert.equal(state.errors.has("proxy"), true);
});

test("flushAll settles all uncommitted and running writes before returning validity", async () =>
{
    const gate = _gate<SettingsResult<{ override: string; proxy: string; }>>();
    const writes: string[] = [];
    let current = { proxy: "", override: "" };
    const state = new SettingsState(_result(current), async ({ key, value }) =>
    {
        writes.push(`${key}=${value}`);
        if (writes.length === 1)
        {
            const result = await gate.promise;
            current = result.saved;
            return result;
        }
        current = { ...current, [key]: value };
        return _result(current);
    });

    const first = state.change("override", "http://127.0.0.1:8888");
    await Promise.resolve();
    state.edit("proxy", "http://127.0.0.1:7890");
    const flushing = state.flushAll("proxy");
    gate.resolve(_result({ proxy: "", override: "http://127.0.0.1:8888" }));
    assert.equal(await flushing, true);
    await first;
    assert.deepEqual(writes, ["override=http://127.0.0.1:8888", "proxy=http://127.0.0.1:7890"]);
});
