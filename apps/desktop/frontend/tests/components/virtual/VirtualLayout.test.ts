import { expect, test } from "vitest";

import { VirtualLayout } from "../../../src/components/virtual/VirtualLayout";

test("measured heights preserve keyed offsets across append and removal", () =>
{
    const layout = new VirtualLayout();
    const rows = Array.from({ length: 10_000 }, (_, index) => ({ key: String(index), height: 40 }));
    layout.reset(rows);
    expect(layout.total).toBe(400_000);
    expect(layout.at(12_345)).toBe(308);
    expect(layout.measure("2", 100)).toBe(60);
    expect(layout.offset(3)).toBe(180);
    layout.reset([...rows, { key: "last", height: 20 }]);
    expect(layout.total).toBe(400_080);
    expect(layout.at(400_070)).toBe(10_000);
    layout.reset(rows.slice(1));
    expect(layout.index("2")).toBe(1);
    expect(layout.offset(2)).toBe(140);
    expect(layout.index("0")).toBe(-1);
});

test("incremental append preserves every measured prefix across tree boundaries", () =>
{
    const layout = new VirtualLayout();
    layout.reset([]);
    let total = 0;
    for (let index = 0; index < 513; index++)
    {
        layout.splice(index, 0, [{ key: String(index), height: 30 }]);
        layout.measure(String(index), index + 1);
        total += index + 1;
        expect(layout.total).toBe(total);
        expect(layout.at(total - 0.5)).toBe(index);
    }
    layout.splice(10, 1, [{ key: "10", height: 900 }]);
    expect(layout.height("10")).toBe(11);
    expect(layout.total).toBe(total);
});

test("immutable scroll metric stays invariant while unmeasured rows load above and below the viewport", () =>
{
    const layout = new VirtualLayout();
    const rows = Array.from({ length: 200 }, (_, index) => ({
        key: `row-${index}`,
        height: 120 + ((index % 5) * 40)
    }));
    layout.reset(rows);
    const initialMetricTotal = layout.metricTotal;
    // Anchor halfway down row-100.
    let scrollTop = layout.offset(100) + (layout.height("row-100") / 2);
    const initialMetric = layout.metricAtOffset(scrollTop);

    // Wildly resize rows above the anchor (simulating lazy Markdown loading with compensation).
    for (let index = 80; index < 100; index++)
    {
        const delta = layout.measure(`row-${index}`, index % 2 === 0 ? 1800 : 48);
        scrollTop += delta;
    }
    // Wildly resize rows below the anchor.
    for (let index = 105; index < 130; index++)
    {
        layout.measure(`row-${index}`, index % 2 === 0 ? 2200 : 52);
    }

    expect(layout.metricTotal).toBe(initialMetricTotal);
    expect(layout.metricAtOffset(scrollTop)).toBeCloseTo(initialMetric, 6);
    expect(layout.offsetAtMetric(initialMetric)).toBeCloseTo(scrollTop, 6);
    expect(layout.offsetAtMetric(0)).toBe(0);
    expect(layout.offsetAtMetric(layout.metricTotal)).toBe(layout.total);
});

test("provisional measurements update offsets without falsely marking rows measured", () =>
{
    const layout = new VirtualLayout();
    layout.reset([
        { key: "a", height: 100 },
        { key: "b", height: 120 }
    ]);
    expect(layout.isMeasured("a")).toBe(false);
    expect(layout.allMeasured).toBe(false);

    expect(layout.measure("a", 240, false)).toBe(140);
    expect(layout.isMeasured("a")).toBe(false);
    expect(layout.allMeasured).toBe(false);
    expect(layout.offset(1)).toBe(240);
    expect(layout.total).toBe(360);

    expect(layout.measure("a", 260, true)).toBe(20);
    expect(layout.isMeasured("a")).toBe(true);
    expect(layout.allMeasured).toBe(false);
    expect(layout.measure("b", 120, true)).toBe(0);
    expect(layout.allMeasured).toBe(true);
});
