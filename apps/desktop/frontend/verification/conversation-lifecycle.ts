import { invoke } from "@tauri-apps/api/core";
import { settled } from "svelte";

import { completeConversationRestore, publishConversationFeedback } from "./fixtures/tauriBridge";

/**
 * Measure the product conversation under visible and genuinely hidden native rendering.
 * Uses fixture publications, not a live provider; resource coverage comes from the native sampler.
 */
export async function verifyConversationLifecycle()
{
    await _wait(() => !!document.querySelector('.launcher input[role="combobox"]'));
    const search = document.querySelector<HTMLInputElement>('.launcher input[role="combobox"]');
    search?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await _wait(() => !!document.querySelector("textarea[data-composer]"));
    completeConversationRestore(true);
    await settled();
    const conversation = document.querySelector(".conversation");
    const composer = document.querySelector<HTMLTextAreaElement>("textarea[data-composer]");
    if (!conversation || !composer)
    {
        throw new Error("Conversation controls are missing");
    }
    composer.value = "Preserve this draft 中文";
    composer.dispatchEvent(new Event("input", { bubbles: true }));
    await settled();
    const visibleUpdates: number[] = [];
    for (let index = 0; index < 20; index++)
    {
        const start = performance.now();
        publishConversationFeedback(index % 2 === 1);
        await settled();
        visibleUpdates.push(performance.now() - start);
        await _frame();
    }
    let hiddenAt = Infinity;
    let hiddenMutations = 0;
    let hiddenPublications = 0;
    let timer: ReturnType<typeof setInterval> | undefined;
    const changed = (): void =>
    {
        if (document.visibilityState === "hidden")
        {
            hiddenAt = performance.now();
            timer = setInterval(() =>
            {
                publishConversationFeedback(hiddenPublications++ % 2 === 1);
            }, 100);
        }
        else
        {
            clearInterval(timer);
        }
    };
    const observer = new MutationObserver(records =>
    {
        if (document.visibilityState === "hidden" && performance.now() - hiddenAt > 250)
        {
            hiddenMutations += records.length;
        }
    });
    observer.observe(conversation, { subtree: true, childList: true, characterData: true, attributes: true });
    document.addEventListener("visibilitychange", changed);
    let hiddenResources: unknown;
    try
    {
        hiddenResources = await invoke("verification_resources", { idleMs: 2000, hidden: true });
    }
    finally
    {
        clearInterval(timer);
        document.removeEventListener("visibilitychange", changed);
        observer.disconnect();
    }
    await _wait(() => document.visibilityState === "visible");
    await settled();
    if (!Number.isFinite(hiddenAt) || hiddenPublications === 0 || hiddenMutations !== 0)
    {
        throw new Error(
            `Hidden conversation did not remain idle: ${JSON.stringify({ hiddenPublications, hiddenMutations })}`
        );
    }
    if (document.querySelector("textarea[data-composer]") !== composer || composer.value !== "Preserve this draft 中文")
    {
        throw new Error("Native hide/restore lost the composer or draft");
    }
    const visibleResources = await invoke("verification_resources", { idleMs: 2000, hidden: false });
    return { visibleUpdates, hiddenPublications, hiddenMutations, hiddenResources, visibleResources };
}

async function _wait(predicate: () => boolean): Promise<void>
{
    const deadline = performance.now() + 10000;
    while (!predicate())
    {
        if (performance.now() > deadline)
        {
            throw new Error("Conversation lifecycle readiness timed out");
        }
        await _frame();
    }
}

async function _frame(): Promise<void>
{
    await new Promise<void>(resolve =>
    {
        requestAnimationFrame(() =>
        {
            resolve();
        });
    });
}
