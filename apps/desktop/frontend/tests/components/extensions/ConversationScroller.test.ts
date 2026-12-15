import { expect, test, vi } from "vitest";

import { ConversationScroller } from "../../../src/components/extensions/ConversationScroller.svelte";

function _createViewport(scrollHeight: number, clientHeight: number): HTMLDivElement
{
    let currentScrollTop = 0;
    return {
        clientHeight,
        scrollHeight,
        get scrollTop()
        {
            return currentScrollTop;
        },
        set scrollTop(value: number)
        {
            const max = Math.max(0, scrollHeight - clientHeight);
            currentScrollTop = Math.max(0, Math.min(value, max));
        },
        closest: () => null,
        focus: vi.fn(),
        getBoundingClientRect:
            () => ({ top: 0, bottom: clientHeight, left: 0, right: 400, width: 400, height: clientHeight } as DOMRect)
    } as unknown as HTMLDivElement;
}

test("defers saved reading scrollTop restoration until switched transcript hydrates and cancels on user scroll", async () =>
{
    vi.stubGlobal("cancelAnimationFrame", vi.fn());
    try
    {
        let viewport = _createViewport(1000, 400);
        const scroller = new ConversationScroller({
            anchors: () => [],
            messageById: () => undefined,
            messagesElement: () => undefined,
            motionAvailable: () => false,
            root: () => undefined,
            viewport: () => viewport,
            virtualRows: () => undefined,
            visible: () => true
        });

        scroller.switchBinding("1:session-a");
        viewport.scrollTop = 280;
        scroller.pauseFollowing(false);
        scroller.currentQuestion = "q-2";

        // Switch away while session-a's viewport still reflects reading position, then clear height before switching back.
        scroller.switchBinding("1:session-b");
        expect(scroller.scrollMode).toEqual({ kind: "following" });
        viewport = _createViewport(0, 400);

        scroller.switchBinding("1:session-a");
        expect(scroller.scrollMode).toEqual({ kind: "reading" });
        expect(viewport.scrollTop).toBe(0);

        // Ignored when count is 0, then applied once transcript rows exist.
        await scroller.applyPendingRestore("1:session-a", 0);
        expect(viewport.scrollTop).toBe(0);

        viewport = _createViewport(1000, 400);
        await scroller.applyPendingRestore("1:session-a", 4);
        expect(viewport.scrollTop).toBe(280);
        expect(scroller.currentQuestion).toBe("q-2");
        expect(scroller.hasLaterMessages).toBe(true);

        // If the user explicitly interrupts before hydration finishes, delayed hydration must not snap back.
        scroller.switchBinding("1:session-b");
        viewport = _createViewport(0, 400);
        scroller.switchBinding("1:session-a");
        viewport = _createViewport(1000, 400);
        viewport.scrollTop = 550;
        scroller.pauseFollowing(false);
        await scroller.applyPendingRestore("1:session-a", 4);
        expect(viewport.scrollTop).toBe(550);

        scroller.dispose();
    }
    finally
    {
        vi.unstubAllGlobals();
    }
});

test("clamps animation progress when motion duration is zero and settles hidden question jumps to reading", () =>
{
    let visible = true;
    const viewport = _createViewport(1200, 400);
    const scheduledFrames: Array<(now: number) => void> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: (now: number) => void) =>
    {
        scheduledFrames.push(cb);
        return scheduledFrames.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());
    vi.stubGlobal("getComputedStyle", () => ({ getPropertyValue: () => "0ms" }));

    try
    {
        const scroller = new ConversationScroller({
            anchors: () => [{ id: "q-1", text: "Question 1" }],
            messageById: () => ({
                id: "q-1",
                role: "user",
                severity: null,
                label: null,
                document: {
                    id: "doc-q1",
                    revision: "1",
                    utf16Length: 10,
                    lineCount: 1,
                    maxLineLength: 10,
                    totalChunks: 1
                }
            }),
            messagesElement: () => undefined,
            motionAvailable: () => true,
            root: () => undefined,
            viewport: () => viewport,
            virtualRows: () => ({
                destination: () => 500,
                questionAt: () => "q-1",
                scrollToOffset: top =>
                {
                    viewport.scrollTop = top;
                }
            }),
            visible: () => visible
        });

        // With no CSS custom property (--motion-selection = 0ms), progress settles at 1 immediately.
        scroller.jumpToQuestion("q-1");
        expect(scheduledFrames).toHaveLength(1);
        scheduledFrames.shift()?.(performance.now());
        expect(viewport.scrollTop).toBe(500);
        expect(scroller.highlightedQuestion).toBe("q-1");

        // When window hides mid-jump before reaching frame, scrollMode falls back cleanly to reading.
        visible = false;
        scroller.jumpToQuestion("q-1");
        expect(scroller.scrollMode).toEqual({ kind: "question", id: "q-1" });
        scheduledFrames.shift()?.(performance.now());
        expect(scroller.scrollMode).toEqual({ kind: "reading" });

        scroller.dispose();
    }
    finally
    {
        vi.unstubAllGlobals();
    }
});

test("normalizes transient latest jump mode to following across binding switches", () =>
{
    const scheduledFrames: Array<(now: number) => void> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: (now: number) => void) =>
    {
        scheduledFrames.push(cb);
        return scheduledFrames.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());
    vi.stubGlobal("getComputedStyle", () => ({ getPropertyValue: () => "220ms" }));
    vi.stubGlobal("document", { activeElement: null });

    try
    {
        const viewport = _createViewport(1200, 400);
        const scroller = new ConversationScroller({
            anchors: () => [],
            messageById: () => undefined,
            messagesElement: () => undefined,
            motionAvailable: () => true,
            root: () => undefined,
            viewport: () => viewport,
            virtualRows: () => undefined,
            visible: () => true
        });

        scroller.switchBinding("1:session-a");
        scroller.pauseFollowing(false);
        scroller.jumpToLatest();
        expect(scroller.scrollMode).toEqual({ kind: "latest" });

        scroller.switchBinding("1:session-b");
        scroller.switchBinding("1:session-a");
        expect(scroller.scrollMode).toEqual({ kind: "following" });

        scroller.dispose();
    }
    finally
    {
        vi.unstubAllGlobals();
    }
});

test("suppresses jump-to-latest button while following despite transient transcript growth", () =>
{
    const scheduledFrames: Array<(now: number) => void> = [];
    vi.stubGlobal("requestAnimationFrame", (cb: (now: number) => void) =>
    {
        scheduledFrames.push(cb);
        return scheduledFrames.length;
    });
    vi.stubGlobal("cancelAnimationFrame", vi.fn());
    vi.stubGlobal("getComputedStyle", () => ({ getPropertyValue: () => "220ms" }));
    vi.stubGlobal("document", { activeElement: null });

    try
    {
        let scrollHeight = 800;
        let currentScrollTop = 400;
        const viewport = {
            clientHeight: 400,
            get scrollHeight()
            {
                return scrollHeight;
            },
            get scrollTop()
            {
                return currentScrollTop;
            },
            set scrollTop(value: number)
            {
                const max = Math.max(0, scrollHeight - 400);
                currentScrollTop = Math.max(0, Math.min(value, max));
            },
            closest: () => null,
            focus: vi.fn(),
            getBoundingClientRect:
                () => ({ top: 0, bottom: 400, left: 0, right: 400, width: 400, height: 400 } as DOMRect)
        } as unknown as HTMLDivElement;

        const scroller = new ConversationScroller({
            anchors: () => [],
            messageById: () => undefined,
            messagesElement: () => undefined,
            motionAvailable: () => true,
            root: () => undefined,
            viewport: () => viewport,
            virtualRows: () => undefined,
            visible: () => true
        });

        // 1. Growing transcript in following mode keeps showJumpToLatest false even before spring catches up.
        scrollHeight = 1000;
        scroller.handleScroll();
        expect(scroller.hasLaterMessages).toBe(true);
        expect(scroller.showJumpToLatest).toBe(false);

        // 2. Calling jumpToLatest() while already following stays in following and never flashes.
        scroller.jumpToLatest();
        expect(scroller.scrollMode).toEqual({ kind: "following" });
        expect(scroller.showJumpToLatest).toBe(false);

        // 3. Explicit user scroll up transfers ownership to reading and immediately shows the button.
        scroller.pauseFollowing(false);
        expect(scroller.scrollMode).toEqual({ kind: "reading" });
        expect(scroller.showJumpToLatest).toBe(true);

        // 4. Clicking jump-to-latest enters latest (keeps button visible mid-scroll) and hides once at bottom.
        scroller.jumpToLatest();
        expect(scroller.scrollMode).toEqual({ kind: "latest" });
        expect(scroller.showJumpToLatest).toBe(true);
        const start = performance.now();
        scheduledFrames.shift()?.(start + 100);
        expect(scroller.scrollMode).toEqual({ kind: "latest" });
        expect(scroller.showJumpToLatest).toBe(true);
        scheduledFrames.shift()?.(start + 300);
        expect(scroller.scrollMode).toEqual({ kind: "following" });
        expect(scroller.showJumpToLatest).toBe(false);

        scroller.dispose();
    }
    finally
    {
        vi.unstubAllGlobals();
    }
});
