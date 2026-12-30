import { join } from "node:path";

import { openCodex } from "./codex-helpers.ts";
import { runCodexMotionScenario } from "./codex-lifecycle.ts";

import type { E2eDriver, E2eSession } from "../E2eSession.ts";

/**
 * Verify real-backend Markdown streaming, fixture images, CJK emphasis, text selection,
 * history search continuity, and long-transcript virtual navigation.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runMarkdownScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await runCodexMotionScenario(session, driver);
    await openCodex(session, driver);
    const composer = await driver.$("[data-composer]");
    await driver.execute(() =>
    {
        const samples: number[] = [];
        let request = 0;
        let previous = performance.now();
        const frame = (now: number): void =>
        {
            samples.push(now - previous);
            previous = now;
            request = requestAnimationFrame(frame);
        };
        request = requestAnimationFrame(frame);
        Object.assign(window, {
            finishMarkdownFrames: () =>
            {
                cancelAnimationFrame(request);
                return samples;
            }
        });
    });
    await composer.setValue("Render the deterministic Markdown fixture");
    await (await driver.$("button[type=submit][aria-label=Send]")).click();
    await (await driver.$(".markdown-body h1")).waitForExist({ timeout: 30000 });
    await composer.setValue("Input remains available during output");
    await driver.waitUntil(
        async () => (await (await driver.$(".conversation")).getText()).includes("DUMMY_MARKDOWN_COMPLETE"),
        { timeout: 30000 }
    );
    const result = await driver.execute(() => ({
        heading: document.querySelector(".markdown-body h1")?.textContent,
        table: !!document.querySelector(".markdown-body table"),
        code: !!document.querySelector(".markdown-body .markdown-code"),
        unsafe: !!document.querySelector(".markdown-body script"),
        draft: document.querySelector<HTMLElement>("[data-composer]")?.textContent
    }));
    if (
        !result.heading?.includes("Markdown coverage") || !result.table || !result.code || result.unsafe
        || result.draft !== "Input remains available during output"
    )
    {
        throw new Error(`Dummy Markdown acceptance failed: ${JSON.stringify(result)}`);
    }
    const image = await driver.$('.markdown-body img[alt="Nanika fixture image"]');
    await image.scrollIntoView();
    await driver.waitUntil(async () =>
        driver.execute(() =>
        {
            const element = document.querySelector<HTMLImageElement>(
                '.markdown-body img[alt="Nanika fixture image"]'
            );
            return !!element?.complete && element.naturalWidth > 0;
        }), { timeout: 10000 });
    const cjk = await driver.execute(() =>
    {
        return Array.from(document.querySelectorAll(".markdown-body strong")).some(node =>
        {
            return node.textContent?.trim() === "开服前检查 PoB 的装备依赖。";
        });
    });
    if (!cjk)
    {
        throw new Error("Native CJK emphasis did not render");
    }
    await driver.waitUntil(
        async () =>
            await driver.execute(() =>
            {
                return Array.from(
                    document.querySelectorAll<HTMLImageElement>('article[data-role="user"] .attachment img')
                ).some(attachment => attachment.naturalWidth > 0);
            }),
        { timeout: 10000 }
    );
    await (await driver.$("[data-composer]")).setValue("Native select all");
    await session.key("select-all", async () =>
    {
        await driver.waitUntil(async () =>
            await driver.execute(() =>
            {
                const input = document.querySelector<HTMLElement>("[data-composer]");
                if (!input)
                {
                    throw new Error("Missing native composer");
                }
                return window.getSelection()?.toString() === input.textContent;
            }), { timeout: 5000 });
    });
    await (await driver.$("[data-composer]")).clearValue();
    await driver.execute(() =>
    {
        const body = document.querySelector(".markdown-body");
        const walker = document.createTreeWalker(body ?? document.body, NodeFilter.SHOW_TEXT);
        let node = walker.nextNode();
        while (node && (node.textContent?.length ?? 0) < 5)
        {
            node = walker.nextNode();
        }
        if (!node)
        {
            throw new Error("Missing selectable native message text");
        }
        const range = document.createRange();
        range.setStart(node, 1);
        range.setEnd(node, 4);
        const selection = getSelection();
        if (!selection)
        {
            throw new Error("Missing native selection");
        }
        selection.removeAllRanges();
        selection.addRange(range);
    });
    await session.key("select-all", async () =>
    {
        await driver.waitUntil(async () =>
            await driver.execute(() =>
            {
                const selection = getSelection();
                const body = document.querySelector('article[data-role="assistant"] .message-body');
                return !!selection && selection.toString().length > 100
                    && body?.contains(selection.anchorNode) === true
                    && body.contains(selection.focusNode);
            }), { timeout: 5000 });
    });
    await driver.execute(() => getSelection()?.removeAllRanges());
    const activity = await driver.$(".activity-summary");
    await activity.click();
    await driver.waitUntil(
        async () => (await driver.$(".activity-details").getText()).includes("RICH_TOOL_OUTPUT"),
        { timeout: 5000 }
    );
    session.assertions.push(
        "Native Cmd+A selects the message block; rich image and tool output survive the real provider bridge"
    );
    await driver.saveScreenshot(join(session.output, "markdown.png"));
    const frames = await driver.execute(() =>
    {
        return (window as unknown as { finishMarkdownFrames: () => number[]; }).finishMarkdownFrames();
    });
    frames.sort((left, right) => left - right);
    await Bun.write(
        join(session.output, "markdown-performance.json"),
        JSON.stringify(
            {
                platform: process.platform,
                workload: "Dummy CLI streamed approximately 19 KB through the real backend",
                frameCount: frames.length,
                frameP95Ms: frames[Math.floor(frames.length * 0.95)] ?? null,
                maxFrameMs: Math.max(0, ...frames),
                limitation:
                    "Observed WebView frame callbacks, not display presentation timestamps or native keyboard latency"
            },
            null,
            2
        )
    );

    session.assertions.push("CJK emphasis and the fixture image rendered through the real backend");
    session.assertions.push(
        "Dummy CLI streamed Markdown through the real backend without a real AI service; GFM rendered and input remained editable"
    );
    await (await driver.$("button[aria-label='Open conversation history']")).click();
    const navigationHistory = await driver.$(
        "//*[contains(@class,'collection-row') and contains(.,'Navigation continuity fixture')]"
    );
    await navigationHistory.waitForExist({ timeout: 15000 });
    const historySearch = await driver.$("input[aria-label='Search conversation history']");
    await historySearch.setValue("NO_MATCH");
    await (await driver.$(".list-empty .empty-state")).waitForExist({ timeout: 15000 });
    for (const query of ["NO_MATC", "NO_MAT", "NO_MA", "NO_M", "NO_", "NO", "N"])
    {
        await historySearch.setValue(query);
        await driver.waitUntil(async () =>
            await driver.execute(() =>
            {
                const scan = document.querySelector(".extension-view .scan-progress");
                return !!scan && Number(getComputedStyle(scan).opacity) > 0
                    && !document.querySelector(".list-empty .empty-state");
            }), { timeout: 10000, timeoutMsg: "Deleting history text lost pending search feedback" });
    }
    await historySearch.setValue("");
    if (!(await navigationHistory.isExisting()) || (await driver.$$(".extension-view .scan-progress")).length > 0)
    {
        throw new Error("Clearing history search failed to restore cached inventory immediately and quietly");
    }
    session.assertions.push(
        "History search shows pending feedback; clearing restores cached inventory immediately without a scan"
    );
    await navigationHistory.click();
    await (await driver.$('article[data-message-id="question-3"]')).waitForExist({ timeout: 15000 });
    await driver.execute(() =>
    {
        Object.assign(window, {
            navigationMessageNodes: Array.from(document.querySelectorAll("article[data-message-id]"))
        });
    });
    await (await driver.$(".question-rail")).click();
    await driver.waitUntil(async () => (await driver.$$(".question-entry")).length === 3, { timeout: 15000 });
    const naturalHeight = await driver.execute(() =>
    {
        return document.querySelector(".question-directory")?.getBoundingClientRect().height ?? 0;
    });
    for (let cycle = 0; cycle < 4; cycle++)
    {
        await (await driver.$(".question-filter")).setValue("NO_MATCH_NAVIGATION");
        await driver.waitUntil(async () =>
            driver.execute((fullHeight: number) =>
            {
                const panel = document.querySelector(".question-directory");
                return !!document.querySelector(".question-empty") && !!panel
                    && panel.getBoundingClientRect().height < fullHeight - 10;
            }, naturalHeight), { timeout: 5000 });
        await (await driver.$(".question-filter")).setValue("");
        await driver.waitUntil(async () =>
            driver.execute((fullHeight: number) =>
            {
                const panel = document.querySelector(".question-directory");
                return document.querySelectorAll(".question-entry").length === 3 && !!panel
                    && Math.abs(panel.getBoundingClientRect().height - fullHeight) < 1;
            }, naturalHeight), { timeout: 5000 });
    }

    await driver.execute(() => document.querySelector<HTMLButtonElement>(".question-rail")?.focus());
    await session.key("up", async () =>
    {
        await driver.waitUntil(
            async () =>
                driver.execute(() =>
                {
                    return document.querySelectorAll(".question-entry")[1]?.getAttribute("aria-selected")
                        === "true";
                }),
            { timeout: 5000 }
        );
    });
    await session.key("enter", async () =>
    {
        await (await driver.$('article[data-message-id="question-2"].question-highlight')).waitForExist({
            timeout: 5000
        });
    });
    if (!await (await driver.$(".question-directory")).isExisting())
    {
        throw new Error("Trigger-focused Enter closed the outline");
    }

    for (const index of [0, 1, 2, 0, 2])
    {
        await driver.execute(() =>
        {
            const samples: number[] = [];
            const viewport = document.querySelector(".conversation-scroll .scroll-viewport");
            if (!viewport)
            {
                throw new Error("Missing conversation viewport");
            }
            const sample = (): void =>
            {
                samples.push(viewport.scrollTop);
                if (samples.length < 45)
                {
                    requestAnimationFrame(sample);
                }
            };
            Object.assign(window, { navigationScrollSamples: samples });
            requestAnimationFrame(sample);
        });
        const entry = (await driver.$$(".question-entry"))[index];
        if (!entry)
        {
            throw new Error(`Missing navigation entry ${index}`);
        }
        await entry.click();
        await driver.waitUntil(async () =>
            driver.execute((selected: number) =>
            {
                const target = document.querySelector(`article[data-message-id="question-${selected + 1}"]`);
                return !!target?.classList.contains("question-highlight");
            }, index), { timeout: 5000 });
        const continuity = await driver.execute(() =>
        {
            const evidence = window as unknown as {
                navigationMessageNodes: Element[];
                navigationScrollSamples: number[];
            };
            const nodes = Array.from(document.querySelectorAll("article[data-message-id]"));
            const viewport = document.querySelector(".conversation-scroll .scroll-viewport");
            if (!viewport)
            {
                throw new Error("Missing conversation viewport");
            }
            return {
                count: nodes.length,
                stable: nodes.every((node, i) => node === evidence.navigationMessageNodes[i]),
                scrollable: viewport.scrollHeight > viewport.clientHeight,
                open: !!document.querySelector(".question-directory"),
                positions: new Set(evidence.navigationScrollSamples.map(value => Math.round(value))).size
            };
        });
        if (
            continuity.count !== 6 || !continuity.stable || !continuity.scrollable || !continuity.open
            || continuity.positions < 3
        )
        {
            throw new Error(`Native navigation lost continuity: ${JSON.stringify(continuity)}`);
        }
    }
    await driver.execute(async () =>
    {
        const viewport = document.querySelector<HTMLElement>(".conversation-scroll .scroll-viewport");
        if (!viewport)
        {
            throw new Error("Missing conversation viewport");
        }
        for (let step = 0; step < 8 && viewport.scrollTop > 0; step++)
        {
            const delta = -Math.max(40, Math.ceil(viewport.scrollTop / Math.max(1, 8 - step)));
            viewport.dispatchEvent(new WheelEvent("wheel", { deltaY: delta, bubbles: true, cancelable: true }));
            viewport.scrollTop = Math.max(0, viewport.scrollTop + delta);
            await new Promise<void>(resolve =>
            {
                requestAnimationFrame(() =>
                {
                    setTimeout(resolve, 0);
                });
            });
        }
        viewport.scrollTop = 0;
        viewport.dispatchEvent(new Event("scroll"));
    });
    await driver.waitUntil(async () =>
        driver.execute(() =>
        {
            return document.querySelectorAll(".rail-mark")[0]?.classList.contains("current");
        }), { timeout: 5000 });
    await driver.execute(async () =>
    {
        const viewport = document.querySelector<HTMLElement>(".conversation-scroll .scroll-viewport");
        if (!viewport)
        {
            throw new Error("Missing conversation viewport");
        }
        const maxTop = viewport.scrollHeight - viewport.clientHeight;
        for (let step = 0; step < 8 && viewport.scrollTop < maxTop; step++)
        {
            const delta = Math.max(40, Math.ceil((maxTop - viewport.scrollTop) / Math.max(1, 8 - step)));
            viewport.dispatchEvent(new WheelEvent("wheel", { deltaY: delta, bubbles: true, cancelable: true }));
            viewport.scrollTop = Math.min(maxTop, viewport.scrollTop + delta);
            await new Promise<void>(resolve =>
            {
                requestAnimationFrame(() =>
                {
                    setTimeout(resolve, 0);
                });
            });
        }
        viewport.scrollTop = viewport.scrollHeight;
        viewport.dispatchEvent(new Event("scroll"));
    });
    await driver.waitUntil(async () =>
        driver.execute(() =>
        {
            return document.querySelectorAll(".rail-mark")[2]?.classList.contains("current")
                && !document.querySelector(".latest-message");
        }), { timeout: 5000 });
    session.assertions.push(
        "Restored native CLI IDs navigate three questions smoothly without replacing any message node; scroll position drives rail selection and the bottom arrow hides"
    );
    await session.key(
        "escape",
        async () =>
        {
            await driver.waitUntil(async () => !await (await driver.$(".question-directory")).isExisting(), {
                timeout: 5000
            });
        }
    );
    await (await driver.$("button[aria-label='Open conversation history']")).click();
    const longHistory = await driver.$(
        "//*[contains(@class,'collection-row') and contains(.,'Long transcript fixture')]"
    );
    await longHistory.waitForExist({ timeout: 15000 });
    await longHistory.click();
    await (await driver.$('article[data-message-id="question-80"]')).waitForExist({ timeout: 15000 });
    await (await driver.$(".question-rail")).click();
    await (await driver.$(".question-filter")).setValue("Navigation question 50");
    await driver.waitUntil(async () => (await driver.$$(".question-entry")).length === 1, { timeout: 15000 });
    await (await driver.$(".question-entry")).click();
    await (await driver.$('article[data-message-id="question-50"].question-highlight')).waitForExist({
        timeout: 15000
    });
    await session.key(
        "escape",
        async () =>
        {
            await driver.waitUntil(async () => !await (await driver.$(".question-directory")).isExisting(), {
                timeout: 5000
            });
        }
    );
    for (const direction of [-1, -1, 1, 1])
    {
        const previous = await driver.execute((scrollDirection: number) =>
        {
            const viewport = document.querySelector<HTMLElement>(".conversation-scroll .scroll-viewport");
            const first = document.querySelector<HTMLElement>("article[data-message-id]")?.dataset.messageId;
            if (!viewport || !first)
            {
                throw new Error("Missing transcript viewport");
            }
            viewport.scrollTop = scrollDirection < 0 ? 0 : viewport.scrollHeight;
            viewport.dispatchEvent(new WheelEvent("wheel", { deltaY: scrollDirection * 100, bubbles: true }));
            return first;
        }, direction);
        await driver.waitUntil(async () =>
            driver.execute((previousId: string) =>
            {
                return document.querySelector<HTMLElement>("article[data-message-id]")?.dataset.messageId
                    !== previousId;
            }, previous), { timeout: 15000 });
        const count = await driver.$$("article[data-message-id]");
        if (count.length < 32)
        {
            throw new Error("Native transcript edge loading isolated a question");
        }
    }
    await driver.execute(async () =>
    {
        const viewport = document.querySelector<HTMLElement>(".conversation-scroll .scroll-viewport");
        if (!viewport)
        {
            throw new Error("Missing transcript viewport");
        }
        for (let step = 0; step < 6; step++)
        {
            const delta = step < 3 ? -36 : 36;
            const vpRect = viewport.getBoundingClientRect();
            const anchor = Array.from(viewport.querySelectorAll<HTMLElement>("article[data-message-id]"))
                .find(node =>
                {
                    const box = node.getBoundingClientRect();
                    return box.height > 0 && box.bottom > vpRect.top + 2 && box.top < vpRect.bottom - 2;
                });
            if (!anchor)
            {
                throw new Error("Missing visible transcript anchor before wheel scroll");
            }
            const beforeTop = anchor.getBoundingClientRect().top;
            const beforeScrollTop = viewport.scrollTop;
            const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
            const clampedDelta = Math.max(-beforeScrollTop, Math.min(maxScroll - beforeScrollTop, delta));
            viewport.dispatchEvent(new WheelEvent("wheel", { deltaY: delta, bubbles: true, cancelable: true }));
            viewport.scrollTop += delta;
            let previousTop = beforeTop;
            for (let frame = 0; frame < 4; frame++)
            {
                await new Promise<void>(resolve =>
                {
                    requestAnimationFrame(() =>
                    {
                        setTimeout(resolve, 0);
                    });
                });
                if (!anchor.isConnected)
                {
                    throw new Error("Transcript anchor detached during small wheel scroll");
                }
                const currentTop = anchor.getBoundingClientRect().top;
                if (frame === 0)
                {
                    const expectedTop = beforeTop - clampedDelta;
                    if (Math.abs(currentTop - expectedTop) > 2)
                    {
                        throw new Error(`Transcript anchor jumped ${currentTop - expectedTop}px on first frame`);
                    }
                }
                else if (Math.abs(currentTop - previousTop) > 2)
                {
                    throw new Error(`Transcript anchor jumped ${currentTop - previousTop}px during scroll`);
                }
                previousTop = currentTop;
            }
        }
    });
    session.assertions.push(
        "An unloaded native question loads a contiguous window; repeated backward and forward edge loads keep the same conversation scrollable"
    );
}
