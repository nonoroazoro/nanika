import type { Attachment } from "svelte/attachments";

import { uiActivity } from "../../ui/activity";
import { styleMotion } from "../motion/style";

const feedback = styleMotion({
    properties: ["transform", "opacity"],
    scope: "button",
    duration: element =>
    {
        const button = element.closest("button");
        if (button?.getAttribute("aria-expanded") === "true")
        {
            return "--motion-instant";
        }
        if (button?.matches(":active"))
        {
            return "--motion-control";
        }
        if (button?.hasAttribute("data-hovered"))
        {
            return "--motion-enter";
        }
        return "--motion-menu-exit";
    }
});

/**
 * Only real pointer movement engages the menu icon. Menu dismissal can expose the
 * button under a stationary pointer; that must not replay its hover entrance.
 */
export const menuIconMotion: Attachment<HTMLElement> = element =>
{
    const button = element.closest("button");
    if (!button)
    {
        return;
    }
    let open = button.getAttribute("aria-expanded") === "true";
    let pointer: { x: number; y: number; } | undefined;
    const move = (event: PointerEvent): void =>
    {
        const changed = pointer?.x !== event.clientX || pointer?.y !== event.clientY;
        pointer = { x: event.clientX, y: event.clientY };
        if (changed && !open && event.pointerType !== "touch")
        {
            button.toggleAttribute("data-hovered", true);
        }
    };
    const leave = (): void =>
    {
        if (!open)
        {
            button.removeAttribute("data-hovered");
        }
    };
    const down = (): void =>
    {
        // Prevent pointerup from bouncing back to hover scale before async menu IPC opens.
        button.removeAttribute("data-hovered");
    };
    const focusin = (): void =>
    {
        button.removeAttribute("data-hovered");
    };
    const observer = new MutationObserver(() =>
    {
        const next = button.getAttribute("aria-expanded") === "true";
        if (next !== open)
        {
            button.removeAttribute("data-hovered");
        }
        open = next;
    });
    observer.observe(button, { attributes: true, attributeFilter: ["aria-expanded"] });
    button.addEventListener("pointermove", move);
    button.addEventListener("pointerleave", leave);
    button.addEventListener("pointerdown", down);
    button.addEventListener("focusin", focusin);
    const unsubscribe = uiActivity.subscribe(activity =>
    {
        if (!activity.visible || !activity.focused)
        {
            button.removeAttribute("data-hovered");
            pointer = undefined;
        }
    });
    const cleanup = feedback(element);
    return () =>
    {
        cleanup?.();
        unsubscribe();
        observer.disconnect();
        button.removeEventListener("pointermove", move);
        button.removeEventListener("pointerleave", leave);
        button.removeEventListener("pointerdown", down);
        button.removeEventListener("focusin", focusin);
        button.removeAttribute("data-hovered");
    };
};
