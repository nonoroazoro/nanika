import type { Attachment } from "svelte/attachments";

import { Motion } from "../motion/Motion";

interface DisplacementMotionOptions
{
    enterTransform: string;
    enterDuration: string;
    exitDuration: string;
    fadeEnterDuration?: string;
    enterEase?: string;
    exitEase?: string;
    fadeEase?: string;
}

/**
 * Menus share a scale/fade entrance: 100ms to a 0.3% overshoot, then 50ms to rest.
 * Popovers and floating directories parameterize displacement while Bits owns presence and focus.
 */
export const menuMotion = _popupMotion("menu");
export const popupMotion = _popupMotion({
    enterTransform: "translateY(4px) scale(0.97)",
    enterDuration: "--motion-popup-enter",
    exitDuration: "--motion-exit",
    fadeEnterDuration: "--motion-enter",
    enterEase: "--motion-ease",
    exitEase: "--motion-ease",
    fadeEase: "--motion-ease"
});
export const directoryMotion = _popupMotion({
    enterTransform: "translateX(6px) scale(0.98)",
    enterDuration: "--motion-enter",
    exitDuration: "--motion-exit",
    enterEase: "--motion-ease",
    exitEase: "--motion-ease",
    fadeEase: "--motion-ease"
});

function _popupMotion(options: "menu" | DisplacementMotionOptions): Attachment<HTMLElement>
{
    return element =>
    {
        const fade = new Motion(element);
        const shape = new Motion(element);
        let open = element.dataset.state === "open";
        let restShape = shape.read(["transform"]);
        let restFade = fade.read(["opacity"]);
        const transition = (initial: boolean): void =>
        {
            const style = getComputedStyle(element);
            let from = shape.running ? shape.read(["transform"]) : restShape;
            let alpha = fade.running ? fade.read(["opacity"]) : restFade;
            if (initial)
            {
                from = { transform: options === "menu" ? "scale(0.94)" : options.enterTransform };
                alpha = { opacity: "0" };
            }
            const destination = shape.destination(["transform"]);
            const opacity = fade.destination(["opacity"]);
            // The state attribute already changed. With no live effect, computed
            // style is the new destination, not the last visible frame.
            restShape = destination;
            restFade = opacity;
            if (options === "menu")
            {
                const ease = style.getPropertyValue(open ? "--motion-menu-expand-ease" : "--motion-menu-exit-ease")
                    .trim();
                fade.between(alpha, opacity, open ? "--motion-menu-enter" : "--motion-menu-exit", ease);
                if (open)
                {
                    shape.keyframes("transform", [
                        { value: from.transform, offset: 0, easing: ease },
                        {
                            value: "scale(1.003)",
                            offset: 2 / 3,
                            easing: style.getPropertyValue("--motion-menu-settle-ease").trim()
                        },
                        { value: destination.transform, offset: 1, easing: "linear" }
                    ], "--motion-menu-enter");
                }
                else
                {
                    // Dismiss from the visible scale, including an interrupted entrance.
                    const scale = new DOMMatrixReadOnly(from.transform).a;
                    shape.between(
                        from,
                        { transform: `scale(${Math.max(0.9, scale - 0.04)})` },
                        "--motion-menu-exit",
                        ease
                    );
                }
            }
            else
            {
                const fadeEase = _readEase(style, options.fadeEase);
                const shapeEase = _readEase(style, open ? options.enterEase : options.exitEase);
                fade.between(
                    alpha,
                    opacity,
                    open ? (options.fadeEnterDuration ?? options.enterDuration) : options.exitDuration,
                    fadeEase
                );
                shape.between(
                    from,
                    destination,
                    open ? options.enterDuration : options.exitDuration,
                    shapeEase
                );
            }
        };
        if (open)
        {
            transition(true);
        }
        const observer = new MutationObserver(() =>
        {
            const next = element.dataset.state === "open";
            if (open !== next)
            {
                open = next;
                transition(false);
            }
        });
        observer.observe(element, { attributes: true, attributeFilter: ["data-state"] });
        return () =>
        {
            observer.disconnect();
            fade.destroy();
            shape.destroy();
        };
    };
}

function _readEase(style: CSSStyleDeclaration, token?: string): string | undefined
{
    return (token ? style.getPropertyValue(token).trim() : "") || undefined;
}
