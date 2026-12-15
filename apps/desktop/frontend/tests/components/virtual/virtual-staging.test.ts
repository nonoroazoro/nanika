import { describe, expect, it } from "vitest";

import {
    computeVisibleWindow,
    selectStagedCommitKeys,
    shouldFlushStagedForViewport,
    shouldStageRow
} from "../../../src/components/virtual/virtual-staging";

describe("virtual-staging", () =>
{
    it("stages only unmeasured offscreen-above rows while actively scrolling away from bottom", () =>
    {
        expect(
            shouldStageRow({
                following: false,
                anchorMeasurements: true,
                scrollActive: true,
                wasMounted: false,
                isMeasured: false,
                alreadyStaged: false,
                rowBottom: 100,
                viewportTop: 300
            })
        ).toBe(true);

        expect(
            shouldStageRow({
                following: true,
                anchorMeasurements: true,
                scrollActive: true,
                wasMounted: false,
                isMeasured: false,
                alreadyStaged: false,
                rowBottom: 100,
                viewportTop: 300
            })
        ).toBe(false);

        expect(
            shouldStageRow({
                following: false,
                anchorMeasurements: true,
                scrollActive: true,
                wasMounted: false,
                isMeasured: false,
                alreadyStaged: false,
                rowBottom: 150,
                viewportTop: 300
            })
        ).toBe(false);
    });

    it("selects measured staged keys or all keys when forced or following", () =>
    {
        const measured = new Set(["b"]);
        expect(selectStagedCommitKeys(["a", "b", "c"], measured, false, false)).toEqual(["b"]);
        expect(selectStagedCommitKeys(["a", "b", "c"], measured, true, false)).toEqual(["a", "b", "c"]);
        expect(selectStagedCommitKeys(["a", "b", "c"], measured, false, true)).toEqual(["a", "b", "c"]);
    });

    it("flushes staged slots when following or when a slot enters the viewport buffer", () =>
    {
        expect(shouldFlushStagedForViewport([], () => null, 500, true)).toBe(true);
        expect(
            shouldFlushStagedForViewport(
                [["a", 40], ["b", 60]],
                key => (key === "a" ? 100 : 300),
                500,
                false
            )
        ).toBe(true);
        expect(
            shouldFlushStagedForViewport(
                [["a", 40]],
                () => 100,
                500,
                false
            )
        ).toBe(false);
    });

    it("preserves prior window bounds inside hysteresis band", () =>
    {
        const window = computeVisibleWindow({
            totalItems: 100,
            top: 1000,
            viewportHeight: 400,
            buffer: 400,
            hysteresis: 200,
            previousStart: 5,
            previousEnd: 30,
            hasPrevious: true,
            indexAtOffset: offset => Math.floor(offset / 100)
        });
        expect(window).toEqual({ start: 5, end: 21 });
    });
});
