import { expect, test } from "vitest";

import { NAVIGATION_RAIL_STEP, navigationRail } from "../../../src/components/extensions/navigation-rail";

test("every rendered mark is a strictly consecutive real question spaced exactly 8px apart", () =>
{
    for (const capacity of [24, 32, 48])
    {
        for (const count of [0, 1, 10, 24, 25, 48, 49, 100, 1_000])
        {
            const expectedCount = Math.min(count, capacity);
            const expectedHeight = count > 0 ? ((expectedCount - 1) * NAVIGATION_RAIL_STEP) + 2 : 0;
            for (const current of [-1, 0, 1, 3, Math.floor(count / 2), count - 4, count - 1])
            {
                if (current >= count)
                {
                    continue;
                }
                const layout = navigationRail(count, current, capacity);
                expect(layout.height).toBe(expectedHeight);
                expect(layout.marks).toHaveLength(expectedCount);
                for (let slot = 1; slot < layout.marks.length; slot++)
                {
                    const previous = layout.marks[slot - 1];
                    const mark = layout.marks[slot];
                    expect(previous).toBeDefined();
                    expect(mark).toBeDefined();
                    if (previous && mark)
                    {
                        expect(mark.index).toBe(previous.index + 1);
                        expect(mark.offset - previous.offset).toBeCloseTo(NAVIGATION_RAIL_STEP, 6);
                    }
                }
                if (current >= 0)
                {
                    const active = layout.marks.find(mark => mark.index === current);
                    expect(active).toBeDefined();
                    expect(active?.activation).toBe(1);
                    expect(active?.edge).toBe(1);
                }
            }
        }
    }
});

test("boundaries keep exact crisp gray mark counts on top and bottom", () =>
{
    for (const count of [60, 200, 1_000])
    {
        // Question index 3 (4th question) must have exactly 3 crisp gray marks above it.
        const nearTop = navigationRail(count, 3, 48);
        const topActiveSlot = nearTop.marks.findIndex(mark => mark.index === 3);
        expect(topActiveSlot).toBe(3);
        for (let slot = 0; slot <= 3; slot++)
        {
            const mark = nearTop.marks[slot];
            expect(mark?.index).toBe(slot);
            expect(mark?.offset).toBe(slot * NAVIGATION_RAIL_STEP);
            expect(mark?.edge).toBe(1);
        }

        // Question index count - 4 (4th from bottom) must have exactly 3 crisp gray marks below it.
        const nearBottom = navigationRail(count, count - 4, 48);
        const bottomActiveSlot = nearBottom.marks.findIndex(mark => mark.index === count - 4);
        expect(nearBottom.marks.length - 1 - bottomActiveSlot).toBe(3);
        for (let slot = bottomActiveSlot; slot < nearBottom.marks.length; slot++)
        {
            expect(nearBottom.marks[slot]?.edge).toBe(1);
        }
    }
});

test("every question advances the visible blue position monotonically without skipping neighbors", () =>
{
    for (const count of [2, 24, 25, 48, 60, 100, 1_000])
    {
        let previousOffset = -Infinity;
        for (let current = 0; current < count; current++)
        {
            const layout = navigationRail(count, current, 48);
            const active = layout.marks.find(mark => mark.index === current);
            expect(active).toBeDefined();
            const activeOffset = active?.offset ?? NaN;
            expect(activeOffset).toBeGreaterThan(previousOffset);
            previousOffset = activeOffset;
            if (current > 0)
            {
                const previousMark = layout.marks.find(mark => mark.index === current - 1);
                expect(previousMark).toBeDefined();
                expect(activeOffset - (previousMark?.offset ?? NaN)).toBeCloseTo(NAVIGATION_RAIL_STEP, 6);
            }
            if (current + 1 < count)
            {
                const nextMark = layout.marks.find(mark => mark.index === current + 1);
                expect(nextMark).toBeDefined();
                expect((nextMark?.offset ?? NaN) - activeOffset).toBeCloseTo(NAVIGATION_RAIL_STEP, 6);
            }
        }
    }
});

test("short conversations keep gray marks immobile and bounded conveyor motion has zero jumps or visible pops", () =>
{
    for (const count of [10, 26, 48])
    {
        const original = navigationRail(count, 0, 48).marks.map(mark => mark.offset);
        for (let current = 0; current < count; current += 0.125)
        {
            expect(navigationRail(count, current, 48).marks.map(mark => mark.offset)).toEqual(original);
        }
    }

    for (const capacity of [24, 32, 48])
    {
        let previous = new Map(
            navigationRail(200, 0, capacity).marks.map(mark => [mark.index, mark])
        );
        for (let current = 0.05; current <= 199; current += 0.05)
        {
            const layout = navigationRail(200, current, capacity);
            const next = new Map(layout.marks.map(mark => [mark.index, mark]));
            for (const [index, mark] of next)
            {
                const prior = previous.get(index);
                if (prior)
                {
                    // Uniform conveyor step is strictly bounded below step * 8px (0.4px per 0.05 question).
                    expect(Math.abs(mark.offset - prior.offset)).toBeLessThan(0.45);
                    expect(mark.offset).toBeLessThanOrEqual(prior.offset + 1e-9);
                }
                else
                {
                    // Newly entering bottom mark fades in from invisible edge presence.
                    expect(mark.edge).toBeLessThan(0.05);
                }
            }
            for (const [index, prior] of previous)
            {
                if (!next.has(index))
                {
                    // Exiting top mark faded out to invisible before leaving the DOM.
                    expect(prior.edge).toBeLessThan(0.05);
                }
            }
            previous = next;
        }
    }
});
