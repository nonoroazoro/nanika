import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "vitest";

// A separate realm mirrors Tauri initialization without freezing the test runner itself.
test("latest Lexical and signals support Tauri's frozen Object prototype", () =>
{
    const result = spawnSync(process.execPath, [
        "-e",
        `
        Object.freeze(Object.prototype);
        const { signal, computed, effect } = await import('@preact/signals-core');
        const source = signal(2);
        const doubled = computed(() => source.value * 2);
        let observed = 0;
        const dispose = effect(() => { observed = doubled.value; });
        source.value = 3;
        if (String(source) !== '3' || +source !== 3 || observed !== 6) throw Error('Signal semantics changed');
        dispose();
        source.value = 4;
        if (observed !== 6) throw Error('Effect cleanup failed');
        if (!Object.isFrozen(Object.prototype)) throw Error('Prototype hardening disabled');
        await import('lexical');
        await import('@lexical/plain-text');
        await import('@lexical/history');
    `
    ], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr);
});
