import { afterEach, expect, test, vi } from "vitest";

import { cleanupStep } from "../../build/cleanup-step.ts";

const descriptors = ["isTTY", "columns"].map(key =>
{
    return [key, Object.getOwnPropertyDescriptor(process.stdout, key)] as const;
});

afterEach(() =>
{
    vi.useRealTimers();
    vi.restoreAllMocks();
    for (const [key, descriptor] of descriptors)
    {
        if (descriptor)
        {
            Object.defineProperty(process.stdout, key, descriptor);
        }
        else
        {
            Reflect.deleteProperty(process.stdout, key);
        }
    }
});

test("redirected cleanup emits only start and completion without timers", async () =>
{
    vi.useFakeTimers();
    Object.defineProperty(process.stdout, "isTTY", { configurable: true, value: false });
    const log = vi.spyOn(console, "log").mockImplementation(() =>
    {});
    const operation = Promise.withResolvers<undefined>();
    const result = cleanupStep("Remove target", async () => operation.promise);
    expect(log).toHaveBeenCalledWith("Starting: Remove target");
    await vi.advanceTimersByTimeAsync(4000);
    expect(log).toHaveBeenCalledTimes(1);
    operation.resolve(undefined);
    await result;
    expect(log.mock.calls.at(-1)?.[0]).toMatch(/^Done: Remove target/);
    expect(vi.getTimerCount()).toBe(0);
});

test.each([false, true])("terminal spinner clears on completion or failure (%s)", async fail =>
{
    vi.useFakeTimers();
    Object.defineProperty(process.stdout, "isTTY", { configurable: true, value: true });
    Object.defineProperty(process.stdout, "columns", { configurable: true, value: 20 });
    const write = vi.spyOn(process.stdout, "write").mockReturnValue(true);
    const log = vi.spyOn(console, "log").mockImplementation(() =>
    {});
    const operation = Promise.withResolvers<undefined>();
    const result = cleanupStep("Remove 很长的路径/target", async () => operation.promise);
    await vi.advanceTimersByTimeAsync(160);
    const frames = write.mock.calls.map(([line]) => String(line));
    expect(frames).toHaveLength(3);
    expect(frames[0]).not.toBe(frames[1]);
    expect(frames.every(line => Bun.stringWidth(line) <= 19 && !line.includes("\n"))).toBe(true);
    if (fail)
    {
        const rejected = expect(result).rejects.toThrow("access denied");
        operation.reject(new Error("access denied"));
        await rejected;
    }
    else
    {
        operation.resolve(undefined);
        await result;
    }
    expect(log.mock.calls.at(-1)?.[0]).toMatch(fail ? /^Failed:/ : /^Done:/);
    expect(write.mock.calls.at(-1)?.[0]).toBe("\r\u001b[2K");
    expect(vi.getTimerCount()).toBe(0);
});
