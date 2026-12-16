import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

import { menuRevealMotion } from "../../../src/components/ui/menu-reveal-motion";

import type { MotionKeyframe } from "../../../src/components/motion/MotionKeyframe";

const harness = vi.hoisted(() => ({
    state: "open",
    running: false,
    renderedOpacity: "0.5",
    renderedTransform: "translateX(-3px)",
    keyframes: vi.fn<(property: string, frames: MotionKeyframe[], token: string) => void>(),
    destroy: vi.fn(),
    disconnect: vi.fn(),
    changed: () =>
    {}
}));
vi.mock("../../../src/components/motion/Motion", () => ({
    Motion: class
    {
        keyframes = harness.keyframes;
        destroy = harness.destroy;

        get running(): boolean
        {
            return harness.running;
        }

        read = (properties: string[]) => Object.fromEntries(properties.map(property =>
        {
            if (harness.running)
            {
                return [property, property === "opacity" ? harness.renderedOpacity : harness.renderedTransform];
            }
            return [property, this.destination([property])[property]];
        }));

        destination = (properties: string[]) =>
        {
            const style: Record<string, string> = harness.state === "open"
                ? { transform: "none", opacity: "1" }
                : { transform: "translateX(-6px)", opacity: "0" };
            return Object.fromEntries(properties.map(property => [property, style[property]]));
        };
    }
}));

beforeEach(() =>
{
    harness.state = "open";
    harness.running = false;
    harness.renderedOpacity = "0.5";
    harness.renderedTransform = "translateX(-3px)";
    harness.keyframes.mockReset();
    harness.destroy.mockReset();
    harness.disconnect.mockReset();
    vi.stubGlobal("getComputedStyle", () => ({ getPropertyValue: () => "cubic-bezier(0.22, 1, 0.36, 1)" }));
    vi.stubGlobal("MutationObserver", _observer);
});
afterEach(() => vi.unstubAllGlobals());

test("staggered menu reveal unfolds forward on open, reverses on close, and snaps start on partial interruption", () =>
{
    const glyphs = [{} as HTMLElement, {} as HTMLElement, {} as HTMLElement];
    const menu = _menu("open");
    const element = {
        closest: (selector: string) => (selector === ".context-menu" ? menu : null),
        querySelectorAll: () => glyphs
    } as unknown as HTMLElement;
    const attach = menuRevealMotion({
        selector: ".brand-glyph",
        initialTransform: "translate(-4px, 2px)",
        enterToken: "--motion-brand-enter",
        openSpread: 0.55,
        closeSpread: 0.28,
        span: 0.45
    });
    const cleanup = attach(element);
    assert.equal(harness.keyframes.mock.calls.length, 6);
    assert.deepEqual(harness.keyframes.mock.calls[0], [
        "transform",
        [
            { value: "translate(-4px, 2px)", offset: 0, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
            { value: "none", offset: 0.45, easing: "linear" },
            { value: "none", offset: 1, easing: "linear" }
        ],
        "--motion-brand-enter"
    ]);
    assert.equal(harness.keyframes.mock.calls[4]?.[1][1]?.offset, 0.55);

    harness.keyframes.mockClear();
    harness.running = true;
    harness.state = "closed";
    menu.setState("closed");
    harness.changed();
    assert.equal(harness.keyframes.mock.calls.length, 6);
    // Partial reveal resets stagger start to 0 so visible glyphs start retracting immediately.
    assert.equal(harness.keyframes.mock.calls[0]?.[1][0]?.offset, 0);
    assert.equal(harness.keyframes.mock.calls[0]?.[1][1]?.value, "translateX(-6px)");
    assert.equal(harness.keyframes.mock.calls[0]?.[2], "--motion-menu-exit");

    cleanup?.();
    assert.equal(harness.disconnect.mock.calls.length, 1);
    assert.equal(harness.destroy.mock.calls.length, 6);
});

test("single-target identity reveal delays entrance slightly, retracts early on close, and cleans up", () =>
{
    const menu = _menu("open");
    const element = {
        closest: (selector: string) => (selector === ".context-menu" ? menu : null),
        querySelectorAll: () => []
    } as unknown as HTMLElement;
    const attach = menuRevealMotion({
        initialTransform: "translateX(-8px)",
        enterToken: "--motion-identity-enter",
        openLead: 0.08,
        closeEnd: 0.78
    });
    const cleanup = attach(element);
    assert.equal(harness.keyframes.mock.calls.length, 2);
    assert.deepEqual(harness.keyframes.mock.calls[0], [
        "transform",
        [
            { value: "translateX(-8px)", offset: 0, easing: "linear" },
            { value: "translateX(-8px)", offset: 0.08, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
            { value: "none", offset: 1, easing: "linear" }
        ],
        "--motion-identity-enter"
    ]);

    harness.keyframes.mockClear();
    harness.state = "closed";
    menu.setState("closed");
    harness.changed();
    assert.deepEqual(harness.keyframes.mock.calls[1], [
        "opacity",
        [
            { value: "1", offset: 0, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
            { value: "0", offset: 0.78, easing: "linear" },
            { value: "0", offset: 1, easing: "linear" }
        ],
        "--motion-menu-exit"
    ]);

    cleanup?.();
    assert.equal(harness.disconnect.mock.calls.length, 1);
    assert.equal(harness.destroy.mock.calls.length, 2);
});

function _menu(initial: string)
{
    let state = initial;
    return {
        getAttribute: (name: string) => (name === "data-state" ? state : null),
        setState: (next: string) =>
        {
            state = next;
        }
    };
}

function _observer(callback: () => void)
{
    harness.changed = callback;
    return {
        observe: () =>
        {},
        disconnect: harness.disconnect
    };
}
