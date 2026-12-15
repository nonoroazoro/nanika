const TRACK_CAP_INSET_PX = 15;
const TRACK_CAPSULE_WIDTH_PX = TRACK_CAP_INSET_PX * 2;

/**
 * Computes the normalized [0, 1] track ratio for a discrete step index.
 * @param index Active step index
 * @param count Total number of steps
 */
export function scaleStepRatio(index: number, count: number): number
{
    if (count <= 1)
    {
        return 0.5;
    }
    const clamped = Math.min(count - 1, Math.max(0, index));
    return clamped / (count - 1);
}

/**
 * Formats a CSS `left` offset aligning step centers inside the rounded capsule caps.
 * @param ratio Normalized step ratio from {@link scaleStepRatio}
 */
export function scaleStepOffset(ratio: number): string
{
    return `calc(${TRACK_CAP_INSET_PX}px + (100% - ${TRACK_CAPSULE_WIDTH_PX}px) * ${ratio})`;
}

/**
 * Formats a compositor-friendly CSS `clip-path` inset cropping the full-width track fill
 * from its trailing edge up to the active step capsule.
 * @param ratio Normalized step ratio from {@link scaleStepRatio}
 * @param count Total number of steps
 */
export function scaleFillClipPath(ratio: number, count: number): string
{
    if (count <= 1)
    {
        return "inset(0px round 999px)";
    }
    return `inset(0 calc((100% - ${TRACK_CAPSULE_WIDTH_PX}px) * ${1 - ratio}) 0 0 round 999px)`;
}

/**
 * Formats a GPU-composited `translate3d` transform positioning the thumb carrier
 * (`width: calc(100% - 24px)`) along a 3px-inset rail inside the track.
 * @param ratio Normalized step ratio from {@link scaleStepRatio}
 */
export function scaleThumbTransform(ratio: number): string
{
    return `translate3d(${ratio * 100}%, 0, 0)`;
}

/**
 * Resolves the nearest discrete step index from a pointer X coordinate on the track.
 * @param clientX Pointer clientX coordinate
 * @param trackLeft Track bounding rect left
 * @param trackWidth Track bounding rect width
 * @param count Total number of steps
 */
export function scaleIndexFromClientX(
    clientX: number,
    trackLeft: number,
    trackWidth: number,
    count: number
): number
{
    if (count <= 1)
    {
        return 0;
    }
    const usable = Math.max(1, trackWidth - TRACK_CAPSULE_WIDTH_PX);
    const ratio = Math.min(1, Math.max(0, (clientX - trackLeft - TRACK_CAP_INSET_PX) / usable));
    return Math.round(ratio * (count - 1));
}

/**
 * Resolves the next step index for ARIA slider keyboard navigation, or null if unhandled.
 * @param currentIndex Currently focused step index
 * @param key KeyboardEvent.key value
 * @param count Total number of steps
 */
export function scaleKeyboardNextIndex(currentIndex: number, key: string, count: number): number | null
{
    if (count <= 1)
    {
        return null;
    }
    if (key === "ArrowLeft" || key === "ArrowDown")
    {
        return Math.max(0, currentIndex - 1);
    }
    if (key === "ArrowRight" || key === "ArrowUp")
    {
        return Math.min(count - 1, currentIndex + 1);
    }
    if (key === "Home")
    {
        return 0;
    }
    if (key === "End")
    {
        return count - 1;
    }
    return null;
}
