import { afterEach, expect, test, vi } from "vitest";

import { CriticalSpring } from "../../../src/components/motion/CriticalSpring";

afterEach(() =>
{
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

function _runSpring(
    fps: number,
    steps: Array<{ frames: number; target: number; }>
): { final: number; values: number[]; }
{
    let now = 0;
    let nextId = 1;
    const queue = new Map<number, FrameRequestCallback>();
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) =>
    {
        const id = nextId++;
        queue.set(id, callback);
        return id;
    });
    vi.stubGlobal("cancelAnimationFrame", (id: number) =>
    {
        queue.delete(id);
    });

    const values: number[] = [];
    const spring = new CriticalSpring(0, value =>
    {
        values.push(value);
    });
    const dtMs = 1000 / fps;
    for (const step of steps)
    {
        spring.set(step.target);
        for (let frame = 0; frame < step.frames; frame++)
        {
            now += dtMs;
            const pending = [...queue.entries()];
            queue.clear();
            for (const [, callback] of pending)
            {
                callback(now);
            }
        }
    }
    const final = spring.value;
    spring.destroy();
    return { final, values };
}

test("analytical critically damped spring produces identical trajectories at 60 Hz and 120 Hz without overshoot", () =>
{
    const at60 = _runSpring(60, [{ frames: 30, target: 10 }]);
    const at120 = _runSpring(120, [{ frames: 60, target: 10 }]);

    expect(at60.final).toBe(10);
    expect(at120.final).toBe(10);
    // Compare matched wall-clock timestamps (every 2nd 120 Hz frame equals a 60 Hz frame).
    for (let index = 0; index < Math.min(at60.values.length, Math.floor(at120.values.length / 2)); index++)
    {
        const sample60 = at60.values[index] ?? NaN;
        const sample120 = at120.values[(index * 2) + 1] ?? NaN;
        expect(sample120).toBeCloseTo(sample60, 6);
    }
    for (const value of at60.values)
    {
        expect(value).toBeGreaterThanOrEqual(0);
        expect(value).toBeLessThanOrEqual(10);
    }
});

test("rapid retargeting and sudden stops preserve smoothness without overshooting", () =>
{
    const result = _runSpring(60, [
        { frames: 3, target: 5 },
        { frames: 3, target: 12 },
        { frames: 3, target: 20 },
        { frames: 35, target: 21 }
    ]);

    expect(result.final).toBe(21);
    for (let index = 1; index < result.values.length; index++)
    {
        const current = result.values[index] ?? NaN;
        const prior = result.values[index - 1] ?? NaN;
        expect(current).toBeGreaterThanOrEqual(prior - 1e-9);
        expect(current).toBeLessThanOrEqual(21);
    }
});

test("instant updates and snap settle immediately without scheduling animation frames", () =>
{
    const raf = vi.fn(() => 1);
    vi.stubGlobal("requestAnimationFrame", raf);
    vi.stubGlobal("cancelAnimationFrame", vi.fn());

    const observed: number[] = [];
    const spring = new CriticalSpring(-1, value =>
    {
        observed.push(value);
    });
    spring.set(4, true);
    expect(spring.value).toBe(4);
    expect(observed).toEqual([4]);
    expect(raf).not.toHaveBeenCalled();

    spring.snap();
    expect(observed).toEqual([4]);
    spring.destroy();
});
