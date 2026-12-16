import type { Attachment } from "svelte/attachments";

import { Motion } from "../motion/Motion";

import type { MotionKeyframe } from "../motion/MotionKeyframe";

interface MenuRevealOptions
{
    selector?: string;
    initialTransform: string;
    enterToken: string;
    openLead?: number;
    openSpread?: number;
    closeSpread?: number;
    span?: number;
    closeEnd?: number;
}

/**
 * Reveal attached menu footer identity or letter-by-letter brand glyphs without
 * shifting layout, reversing smoothly from the live frame on menu close.
 * @param options Reveal targets, displacement, duration token, and stagger window
 */
export function menuRevealMotion(options: MenuRevealOptions): Attachment<HTMLElement>
{
    return element =>
    {
        const menu = element.closest(".context-menu");
        if (!menu)
        {
            return;
        }
        const elements = options.selector
            ? Array.from(element.querySelectorAll<HTMLElement>(options.selector))
            : [element];
        const targets = elements.map(node =>
        {
            const shape = new Motion(node);
            const fade = new Motion(node);
            return { shape, fade, restShape: shape.read(["transform"]), restFade: fade.read(["opacity"]) };
        });
        let open = menu.getAttribute("data-state") === "open";
        const transition = (initial: boolean): void =>
        {
            const ease = getComputedStyle(element)
                .getPropertyValue(open ? "--motion-menu-expand-ease" : "--motion-menu-exit-ease")
                .trim();
            const token = open ? options.enterToken : "--motion-menu-exit";
            const count = targets.length;
            const lastIndex = Math.max(1, count - 1);
            const openLead = options.openLead ?? 0;
            const openSpread = options.openSpread ?? 0;
            const closeSpread = options.closeSpread ?? 0;
            const span = options.span ?? 1;
            const closeEnd = options.closeEnd ?? 1;
            const specs = targets.map((target, index) =>
            {
                let fromShape = target.shape.running ? target.shape.read(["transform"]) : target.restShape;
                let fromFade = target.fade.running ? target.fade.read(["opacity"]) : target.restFade;
                if (initial)
                {
                    fromShape = { transform: options.initialTransform };
                    fromFade = { opacity: "0" };
                }
                target.restShape = target.shape.destination(["transform"]);
                target.restFade = target.fade.destination(["opacity"]);
                const alpha = Number(fromFade.opacity);
                // A partly revealed element reverses immediately instead of waiting for its stagger again.
                const partial = alpha > 0 && alpha < 1;
                const rank = open ? index : count - 1 - index;
                const spread = open ? openSpread : closeSpread;
                const start = partial ? 0 : (open ? openLead : 0) + (count > 1 ? spread * rank / lastIndex : 0);
                const end = Math.min(open ? 1 : closeEnd, start + span);
                return { target, fromShape, fromFade, start, end };
            });
            for (const { target, fromShape, fromFade, start, end } of specs)
            {
                target.shape.keyframes(
                    "transform",
                    _frames(fromShape.transform, target.restShape.transform, start, end, ease),
                    token
                );
                target.fade.keyframes(
                    "opacity",
                    _frames(fromFade.opacity, target.restFade.opacity, start, end, ease),
                    token
                );
            }
        };
        if (open)
        {
            transition(true);
        }
        const observer = new MutationObserver(() =>
        {
            const next = menu.getAttribute("data-state") === "open";
            if (next !== open)
            {
                open = next;
                transition(false);
            }
        });
        observer.observe(menu, { attributes: true, attributeFilter: ["data-state"] });
        return () =>
        {
            observer.disconnect();
            targets.forEach(({ shape, fade }) =>
            {
                shape.destroy();
                fade.destroy();
            });
        };
    };
}

function _frames(
    from: string,
    to: string,
    start: number,
    end: number,
    ease: string
): [MotionKeyframe, MotionKeyframe, ...MotionKeyframe[]]
{
    if (start <= 0)
    {
        return end >= 1
            ? [
                { value: from, offset: 0, easing: ease },
                { value: to, offset: 1, easing: "linear" }
            ]
            : [
                { value: from, offset: 0, easing: ease },
                { value: to, offset: end, easing: "linear" },
                { value: to, offset: 1, easing: "linear" }
            ];
    }
    return [
        { value: from, offset: 0, easing: "linear" },
        { value: from, offset: start, easing: ease },
        { value: to, offset: end, easing: "linear" },
        ...(end < 1 ? [{ value: to, offset: 1, easing: "linear" }] : [])
    ];
}
