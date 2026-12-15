import { expect, test } from "vitest";

import {
    scaleFillClipPath,
    scaleIndexFromClientX,
    scaleKeyboardNextIndex,
    scaleStepRatio
} from "../../../src/components/ui/scale-slider";

test("scaleStepRatio and compositor geometry helpers center caps cleanly across 1 to 6 steps", () =>
{
    expect(scaleStepRatio(0, 1)).toBe(0.5);
    expect(scaleFillClipPath(0.5, 1)).toBe("inset(0px round 999px)");

    expect(scaleStepRatio(0, 4)).toBe(0);
    expect(scaleStepRatio(2, 4)).toBeCloseTo(2 / 3);
    expect(scaleStepRatio(3, 4)).toBe(1);
    expect(scaleStepRatio(-2, 4)).toBe(0);
    expect(scaleStepRatio(99, 4)).toBe(1);
});

test("scaleIndexFromClientX snaps accurately to nearest discrete step within track insets", () =>
{
    // Track left=100, width=230 -> usable span between cap centers (15px each) = 200px [115 .. 315].
    expect(scaleIndexFromClientX(50, 100, 230, 5)).toBe(0);
    expect(scaleIndexFromClientX(115, 100, 230, 5)).toBe(0);
    expect(scaleIndexFromClientX(165, 100, 230, 5)).toBe(1);
    expect(scaleIndexFromClientX(215, 100, 230, 5)).toBe(2);
    expect(scaleIndexFromClientX(265, 100, 230, 5)).toBe(3);
    expect(scaleIndexFromClientX(315, 100, 230, 5)).toBe(4);
    expect(scaleIndexFromClientX(500, 100, 230, 5)).toBe(4);

    expect(scaleIndexFromClientX(200, 100, 230, 1)).toBe(0);
});

test("scaleKeyboardNextIndex handles arrows, Home, End, and bounds", () =>
{
    expect(scaleKeyboardNextIndex(0, "ArrowLeft", 4)).toBe(0);
    expect(scaleKeyboardNextIndex(0, "ArrowDown", 4)).toBe(0);
    expect(scaleKeyboardNextIndex(1, "ArrowLeft", 4)).toBe(0);
    expect(scaleKeyboardNextIndex(1, "ArrowRight", 4)).toBe(2);
    expect(scaleKeyboardNextIndex(1, "ArrowUp", 4)).toBe(2);
    expect(scaleKeyboardNextIndex(3, "ArrowRight", 4)).toBe(3);
    expect(scaleKeyboardNextIndex(2, "Home", 4)).toBe(0);
    expect(scaleKeyboardNextIndex(1, "End", 4)).toBe(3);
    expect(scaleKeyboardNextIndex(1, "Enter", 4)).toBeNull();
    expect(scaleKeyboardNextIndex(0, "ArrowRight", 1)).toBeNull();
});
