import { appendFile, chmod, copyFile, mkdir, realpath } from "node:fs/promises";
import { basename, dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { Readable } from "node:stream";
import { fileURLToPath } from "node:url";
import { remote } from "webdriverio";

import { FileRevealFixture } from "./FileRevealFixture.ts";
import { NativeFixture } from "./NativeFixture.ts";
import { readComposerText } from "../../../apps/desktop/frontend/verification/composer-text.ts";
import { OwnedProcess } from "../../quality/OwnedProcess.ts";
import { processRunner, stopProcessTree } from "../../quality/process-tree.ts";

import type { NativeState } from "./NativeState.ts";
import type { SettingsSnapshot } from "../../../apps/desktop/frontend/src/generated/SettingsSnapshot.ts";

const scenario = process.argv[2] ?? "application";
const ownsCodexSession = [
    "codex",
    "codex-send",
    "codex-quit",
    "codex-editing",
    "codex-reconnect",
    "codex-replace",
    "codex-signin"
].includes(scenario);
if (
    ![
        "application",
        "markdown",
        "activation",
        "ime",
        "shortcuts",
        "codex",
        "codex-send",
        "codex-onboarding",
        "codex-quit",
        "codex-editing",
        "codex-motion",
        "codex-hidden-motion",
        "codex-focus",
        "codex-reconnect",
        "codex-replace",
        "codex-signin"
    ]
        .includes(scenario)
)
{
    throw new Error(
        "Expected application, activation, ime, shortcuts, codex, codex-send, codex-onboarding, codex-quit, codex-editing, codex-motion, codex-hidden-motion, codex-focus, codex-reconnect, codex-replace or codex-signin scenario"
    );
}
if (
    [
        "codex-quit",
        "codex-editing",
        "codex-motion",
        "codex-hidden-motion",
        "codex-focus",
        "codex-reconnect",
        "codex-replace",
        "codex-signin",
        "markdown"
    ].includes(scenario)
    && process.platform !== "darwin"
)
{
    throw new Error("This scenario currently verifies macOS native behavior; Windows acceptance remains open");
}
// Some Windows installations start Pinyin in Latin mode. The optional shortcut
// is an explicit session preference, not an assumption about every user's IME.
const imeShortcut = process.env.NANIKA_E2E_IME_SHORTCUT;
if (imeShortcut && (process.platform !== "win32" || imeShortcut !== "ctrl-space"))
{
    throw new Error("NANIKA_E2E_IME_SHORTCUT supports ctrl-space on Windows only");
}
const cancellation = new AbortController();
const interrupt = () =>
{
    cancellation.abort(new Error("E2E interrupted"));
};
process.on("SIGINT", interrupt);
process.on("SIGTERM", interrupt);
const control = createInterface({ input: process.stdin });
control.on("line", value =>
{
    if (value === "shutdown")
    {
        interrupt();
    }
});
control.on("close", interrupt);
let quitDialogRequested = false;
const root = fileURLToPath(new URL("../../../", import.meta.url));
const suffix = process.platform === "win32" ? ".exe" : "";
const executable = process.env.NANIKA_E2E_EXECUTABLE ?? join(root, `target/cargo/debug/nanika-e2e${suffix}`);
const resumeDirectory = process.env.NANIKA_E2E_CODEX_RESUME;
const resumeStage = process.env.NANIKA_E2E_CODEX_RESUME_STAGE;
if (resumeStage && (resumeStage !== "lifecycle" || !resumeDirectory))
{
    throw new Error("NANIKA_E2E_CODEX_RESUME_STAGE supports lifecycle only with an owned resume directory");
}

if (resumeDirectory && scenario !== "codex")
{
    throw new Error("NANIKA_E2E_CODEX_RESUME applies only to the Codex scenario");
}
// A continuation may reuse only an explicitly selected test-owned directory.
const state = resumeDirectory
    ? await realpath(resumeDirectory)
    : join(root, `target/e2e-${process.pid}-${Date.now().toString(36)}`);
if (resumeDirectory && (dirname(state) !== join(root, "target") || !/^e2e-\d+-[a-z0-9]+$/.test(basename(state))))
{
    throw new Error("Codex continuation requires an owned target/e2e directory");
}
const identity = resumeDirectory
    ? (await Bun.file(join(state, "e2e-owner")).text()).trim()
    : `app.nanika.e2e.${process.pid}.${Date.now()}`;
if (!/^app\.nanika\.e2e\.\d+\.\d+$/.test(identity))
{
    throw new Error("Invalid native test owner identity");
}
const output = join(root, "target/verification/e2e", resumeDirectory ? `${identity}-resume-${Date.now()}` : identity);
await mkdir(output, { recursive: true });
cancellation.signal.throwIfAborted();
const reservation = Bun.listen({
    hostname: "127.0.0.1",
    port: 0,
    socket: {
        data()
        {}
    }
});
const port = reservation.port;
reservation.stop(true);
console.log(`E2E requires visible native windows and OS input. Output: ${output}`);
const log = Bun.file(join(output, "app.log"));
const applicationEnvironment = Object.fromEntries(
    Object.entries(process.env).filter(([key]) => scenario !== "codex-signin" || !/^(CODEX|OPENAI|CHATGPT)_/.test(key))
);
if (scenario === "codex-signin")
{
    // A fresh file-backed credential store cannot consult the user's keychain or auth file.
    const home = join(output, "codex-home");
    await mkdir(home, { recursive: true });
    await Bun.write(join(home, "config.toml"), 'cli_auth_credentials_store = "file"\n');
    applicationEnvironment.CODEX_HOME = home;
}

const markdownServer = scenario === "markdown"
    ? Bun.serve({
        hostname: "127.0.0.1",
        port: 0,
        fetch(request)
        {
            const path = new URL(request.url).pathname;
            if (path === "/image.svg")
            {
                return new Response(Bun.file(join(root, "apps/desktop/frontend/verification/markdown/image.svg")));
            }
            return new Response("Missing fixture", { status: 404 });
        }
    })
    : null;
if (markdownServer)
{
    applicationEnvironment.NANIKA_E2E_MARKDOWN_ORIGIN = markdownServer.url.origin;
}

let child = await OwnedProcess.spawn(
    await processRunner(),
    [executable, resumeDirectory ? "restart" : "run", state, identity, String(port)],
    root,
    {
        ...applicationEnvironment,
        NANIKA_E2E_CODEX: ({
            codex: "1",
            markdown: "markdown",
            "codex-send": "1",
            "codex-onboarding": "setup",
            "codex-quit": "1",
            "codex-editing": "1",
            "codex-motion": "1",
            "codex-hidden-motion": "1",
            "codex-focus": "1",
            "codex-reconnect": "1",
            "codex-replace": "1",
            "codex-signin": "1"
        } as Record<
            string,
            string
        >)[scenario]
    },
    true,
    log
);
let browser: Awaited<ReturnType<typeof remote>> | undefined;
let clipboard: NativeFixture | undefined;
let ime: NativeFixture | undefined;
let fileReveal: FileRevealFixture | undefined;
let imeShortcutActive = false;
const assertions: string[] = [];
const failures: unknown[] = [];
let restoring = false;
try
{
    await _wait(async () =>
    {
        if (!(await Bun.file(join(state, "native-state.json")).exists()))
        {
            return false;
        }
        const native = await _state();
        if (native.identity !== identity)
        {
            throw new Error("Native instance identity mismatch");
        }
        if (native.pid !== child.pid)
        {
            // Restart leaves the prior snapshot until the new native event loop is ready.
            return false;
        }
        try
        {
            return (await fetch(`http://127.0.0.1:${port}/status`, {
                signal: AbortSignal.any([cancellation.signal, AbortSignal.timeout(2000)])
            })).ok;
        }
        catch
        {
            return false;
        }
    }, "driver and native state readiness");
    await _activate();
    browser = await remote({
        hostname: "127.0.0.1",
        port,
        path: "/",
        logLevel: "warn",
        connectionRetryCount: 0,
        connectionRetryTimeout: 10000,
        capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true }
    });
    const driver = browser;
    await browser.switchToWindow("launcher");
    const search = await browser.$("input[aria-label='Search for apps and commands']");
    await search.waitForExist({ timeout: 15000 });
    await browser.execute(`
        window.__nanikaE2eInput = [];
        window.__nanikaE2eErrors = [];
        const originalError = console.error;
        console.error = (...values) => {
            window.__nanikaE2eErrors.push(values.map(value => value instanceof Error ? String(value) + '\\n' + value.stack : String(value)).join(' '));
            window.__nanikaE2eErrors = window.__nanikaE2eErrors.slice(-32);
            originalError.apply(console, values);
        };
        for (const type of ['keydown', 'keyup', 'focus', 'blur', 'visibilitychange', 'compositionstart', 'compositionupdate', 'compositionend']) {
            window.addEventListener(type, event => {
                window.__nanikaE2eInput.push({ type, key: event.key, code: event.code, keyCode: event.keyCode,
                    trusted: event.isTrusted, repeat: event.repeat, composing: event.isComposing,
                    meta: event.metaKey, control: event.ctrlKey, alt: event.altKey, shift: event.shiftKey,
                    visible: document.visibilityState, focused: document.hasFocus(),
                    data: event.data, time: performance.now() });
                window.__nanikaE2eInput = window.__nanikaE2eInput.slice(-32);
            }, true);
        }
    `);
    const shellLayout = await driver.execute(`
        const frame = document.querySelector('#__tauri_isolation__');
        const injected = [...document.querySelectorAll('style')].find(style => style.textContent.includes('#__tauri_isolation__'));
        if (!frame) throw new Error('Missing isolation frame');
        const layout = { display: getComputedStyle(frame).display, height: frame.getBoundingClientRect().height,
            scrollY, injectedStyleAccepted: !!injected?.sheet };
        if (layout.display !== 'none' || layout.height !== 0 || layout.scrollY !== 0 || !layout.injectedStyleAccepted) {
            throw new Error('Framework isolation style was blocked or window root participates in layout');
        }
        return layout;
    `);
    await Bun.write(join(output, "shell-layout.json"), JSON.stringify(shellLayout, null, 2));
    assertions.push("isolated product shell and driver ready");
    await _key("escape", async () => _window("launcher", false));
    for (let index = 0; index < 2; index++)
    {
        await _activate();
        await _key("escape", async () => _window("launcher", false));
    }
    assertions.push(
        `native Escape hides; repeated ${
            scenario === "activation" ? "Rust activation" : "OS shortcut"
        } restores the same instance`
    );
    if (scenario === "ime")
    {
        await _activate();
        await _key("settings", async () => _window("settings", true, true));
        await browser.switchToWindow("settings");
        await (await browser.$('[role=combobox][aria-label="Language"]')).waitForExist({ timeout: 10000 });
        await _activate();
        const imeSearch = await browser.$(".launcher input[role=combobox]");
        await imeSearch.setValue("Clipboard History");
        await (await browser.$("[role=option] .title[title='Clipboard History']")).waitForExist({ timeout: 15000 });
        await imeSearch.click();
        await browser.execute(`
            window.__nanikaE2eComposition = { active: false, starts: 0, updates: 0, ends: 0, committed: '' };
            for (const type of ['compositionstart', 'compositionupdate', 'compositionend']) {
                window.addEventListener(type, event => {
                    const state = window.__nanikaE2eComposition;
                    // WebView2 can report an untrusted compositionend after a native
                    // IME commit. Only accept it following a trusted native start.
                    if (!event.isTrusted && (type !== 'compositionend' || !state.active)) return;
                    if (type === 'compositionstart') { state.active = true; state.starts++; }
                    else if (type === 'compositionupdate') state.updates++;
                    else { state.active = false; state.ends++; state.committed = event.data; }
                }, true);
            }
        `);
        ime = new NativeFixture([executable, "ime", String(child.pid)], "input source");
        await ime.expect("selected", cancellation.signal);
        if (imeShortcut)
        {
            await _launcherReady();
            await imeSearch.click();
            await _key(imeShortcut, async () =>
            {
                imeShortcutActive = true;
                await _launcherReady();
            });
        }
        await _key("n", async () =>
        {
            await _wait(
                async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.active === true"),
                "trusted native IME composition start"
            );
        });
        await _key("i", async () =>
        {
            await _wait(
                async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.updates >= 2"),
                "native IME composition update"
            );
        });
        await _switchImeLanguage("zh-Hans");
        await _key("enter", async () =>
        {
            await _wait(
                async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 1"),
                "native IME composition commit"
            );
        });
        await _window("launcher", true, true);
        const committed = await driver.execute<string, []>("return window.__nanikaE2eComposition.committed");
        if (
            typeof committed !== "string" || !committed || !await imeSearch.isExisting()
            || !(await imeSearch.getValue()).includes(committed)
        )
        {
            throw new Error("IME Enter submitted a launcher action or discarded the composed text");
        }
        assertions.push("trusted native IME composition commits with Enter without invoking a launcher action");
        await imeSearch.setValue("Clipboard History");
        await _key("n", async () =>
        {
            await _wait(
                async () =>
                    await driver.execute<boolean, []>(
                        "return window.__nanikaE2eComposition.active && window.__nanikaE2eComposition.starts === 2"
                    ),
                "second native IME composition"
            );
        });
        await _switchImeLanguage("en");
        await _key("escape", async () =>
        {
            await _wait(
                async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 2"),
                "native IME composition cancellation"
            );
        });
        await _window("launcher", true, true);
        if (!await imeSearch.isExisting())
        {
            throw new Error("IME Escape left the launcher search");
        }
        assertions.push("native IME Escape cancels composition without hiding the launcher");
        await _key("escape", async () => _window("launcher", false));
        assertions.push("ordinary Escape after composition still hides the launcher");
        await Bun.write(
            join(output, "composition.json"),
            JSON.stringify(
                await driver.execute("return window.__nanikaE2eInput"),
                null,
                2
            )
        );
    }
    if (scenario === "shortcuts")
    {
        await _verifyApplicationReveal();
    }
    if (scenario === "codex-onboarding")
    {
        await _verifyCodexOnboarding(driver);
    }
    if (scenario === "codex-reconnect" || scenario === "codex-replace")
    {
        await _verifyCodexReconnect(driver);
    }
    if (scenario === "codex-signin")
    {
        await _verifyCodexSignIn(driver);
    }
    if (scenario === "codex-hidden-motion")
    {
        await _verifyCodexHiddenMotion(driver);
    }
    if (scenario === "codex-focus")
    {
        await _verifyCodexFocus(driver);
    }
    if (scenario === "codex-motion")
    {
        await _verifyChatMotion(driver);
    }
    if (scenario === "codex-editing")
    {
        await _verifyCodexEditing(driver);
    }
    if (scenario === "codex-quit")
    {
        await _verifyCodexQuit(driver);
    }
    if (scenario === "markdown")
    {
        await _verifyChatMotion(driver);
        await _openCodex(browser);
        const composer = await browser.$("[data-composer]");
        await browser.execute(() =>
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
        await (await browser.$("button[type=submit][aria-label=Send]")).click();
        await (await browser.$(".markdown-body h1")).waitForExist({ timeout: 30000 });
        await composer.setValue("Input remains available during output");
        await browser.waitUntil(
            async () => (await (await driver.$(".conversation")).getText()).includes("DUMMY_MARKDOWN_COMPLETE"),
            { timeout: 30000 }
        );
        const result = await browser.execute(() => ({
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
        const image = await browser.$('.markdown-body img[alt="Nanika fixture image"]');
        await image.scrollIntoView();
        await browser.waitUntil(async () =>
            driver.execute(() =>
            {
                const element = document.querySelector<HTMLImageElement>(
                    '.markdown-body img[alt="Nanika fixture image"]'
                );
                return !!element?.complete && element.naturalWidth > 0;
            }), { timeout: 10000 });
        const cjk = await browser.execute(() =>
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
        await _key("select-all", async () =>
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
        await _key("select-all", async () =>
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
        assertions.push(
            "Native Cmd+A selects the message block; rich image and tool output survive the real provider bridge"
        );
        await browser.saveScreenshot(join(output, "markdown.png"));
        const frames = await browser.execute(() =>
        {
            return (window as unknown as { finishMarkdownFrames: () => number[]; }).finishMarkdownFrames();
        });
        frames.sort((left, right) => left - right);
        await Bun.write(
            join(output, "markdown-performance.json"),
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

        assertions.push("CJK emphasis and the fixture image rendered through the real backend");
        assertions.push(
            "Dummy CLI streamed Markdown through the real backend without a real AI service; GFM rendered and input remained editable"
        );
        await (await driver.$("button[aria-label='Open conversation history']")).click();
        const navigationHistory = await driver.$(
            "//*[contains(@class,'collection-row') and contains(.,'Navigation continuity fixture')]"
        );
        await navigationHistory.waitForExist({ timeout: 15000 });
        const historySearch = await driver.$("input[aria-label='Search conversations']");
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
        await driver.waitUntil(async () => !(await (await driver.$(".extension-view .scan-progress")).isExisting()), {
            timeout: 15000
        });
        assertions.push(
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
        await _key("up", async () =>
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
        await _key("enter", async () =>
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
        await driver.execute(() =>
        {
            const viewport = document.querySelector(".conversation-scroll .scroll-viewport");
            if (!viewport)
            {
                throw new Error("Missing conversation viewport");
            }
            viewport.scrollTop = 0;
            viewport.dispatchEvent(new Event("scroll"));
        });
        await driver.waitUntil(async () =>
            driver.execute(() =>
            {
                return document.querySelectorAll(".rail-mark")[0]?.classList.contains("current");
            }), { timeout: 5000 });
        await driver.execute(() =>
        {
            const viewport = document.querySelector(".conversation-scroll .scroll-viewport");
            if (!viewport)
            {
                throw new Error("Missing conversation viewport");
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
        assertions.push(
            "Restored native CLI IDs navigate three questions smoothly without replacing any message node; scroll position drives rail selection and the bottom arrow hides"
        );
        await _key(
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
        await _key(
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
        assertions.push(
            "An unloaded native question loads a contiguous window; repeated backward and forward edge loads keep the same conversation scrollable"
        );
    }
    if (scenario === "codex-send")
    {
        await _openCodex(browser);
        await (await browser.$("button[aria-label='New conversation']")).waitForEnabled({ timeout: 30000 });
        await (await browser.$("[data-composer]")).setValue("Unsent draft");
        await (await browser.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
        const restarted = await _restartCodex();
        await (await restarted.$("button[aria-label='New conversation']")).waitForEnabled({ timeout: 30000 });
        const emptyText = await (await restarted.$(".conversation")).getText();
        if (emptyText.includes("no rollout found") || (await restarted.$$("article[data-role=user]")).length !== 0)
        {
            throw new Error("An unsent draft was restored as a native conversation");
        }
        assertions.push("Opening and restarting an unsent draft does not create or restore a native thread");
        const composer = await restarted.$("[data-composer]");
        await composer.setValue("Reply exactly NANIKA_SEND_OK. Do not use tools.");
        await Bun.write(
            join(output, "send-state.json"),
            JSON.stringify(
                await restarted.execute(() => ({
                    text: document.querySelector(".conversation")?.textContent,
                    sendDisabled: document.querySelector<HTMLButtonElement>("button[type=submit]")?.disabled,
                    input: document.querySelector<HTMLElement>("[data-composer]")?.textContent
                })),
                null,
                2
            )
        );
        await (await restarted.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
        await composer.click();
        await _key("enter", async () =>
        {
            await restarted.waitUntil(async () => (await restarted.$$("article[data-role=user]")).length > 0, {
                timeout: 15000
            });
        });
        await restarted.waitUntil(async () =>
        {
            const [error] = await restarted.$$("article[data-role=system][data-severity=error]");
            if (error)
            {
                throw new Error(`First Codex submission failed: ${await error.getText()}`);
            }
            const [reply] = await restarted.$$("article[data-role=assistant]");
            return Boolean(reply && (await reply.getText()).includes("NANIKA_SEND_OK"));
        }, { timeout: 90000 });
        assertions.push("Real Codex accepts native Enter submission and replies through the product composer");
        const newConversation = await restarted.$("button[aria-label='New conversation']");
        await newConversation.waitForEnabled({ timeout: 30000 });
        await newConversation.click();
        await restarted.waitUntil(async () => (await restarted.$$("article[data-role=user]")).length === 0, {
            timeout: 10000
        });
        await composer.setValue("Reply exactly NANIKA_NEW_DRAFT_OK. Do not use tools.");
        await (await restarted.$("button[type=submit][aria-label=Send]")).click();
        await restarted.waitUntil(async () =>
            (await restarted.$$("article[data-role=assistant]")).length > 0
            && (await (await restarted.$("article[data-role=assistant]")).getText()).includes("NANIKA_NEW_DRAFT_OK"), {
            timeout: 90000
        });
        assertions.push("Explicit New opens a draft and the next message creates a separate CLI conversation");
        await (await restarted.$("button[aria-label='New conversation']")).waitForEnabled({ timeout: 30000 });
        await composer.setValue(
            "Run exactly the harmless shell command `sleep 12` in the current directory. Do not read or modify files or use network tools. Wait for it to finish."
        );
        await (await restarted.$("button[type=submit][aria-label=Send]")).click();
        await restarted.waitUntil(async () =>
        {
            for (const label of await restarted.$$("article[data-role=tool] .message-label"))
            {
                if ((await label.getText()).trim() === "Running")
                {
                    return true;
                }
            }
            return false;
        }, { timeout: 90000, timeoutMsg: "CLI did not start the isolated sleep command" });
        await composer.setValue(
            "After the current command finishes, reply exactly NANIKA_STEER_OK. Do not use any additional tools."
        );
        if (!await (await restarted.$("button[type=submit][aria-label=Send]")).isEnabled())
        {
            throw new Error("Active CLI work disabled the send button");
        }
        await composer.click();
        await _key("enter", async () =>
        {
            await restarted.waitUntil(async () => (await restarted.$$("article[data-role=user]")).length === 3, {
                timeout: 15000
            });
        });
        await restarted.waitUntil(async () =>
        {
            const replies = await restarted.$$("article[data-role=assistant]");
            for (const reply of replies)
            {
                if ((await reply.getText()).includes("NANIKA_STEER_OK"))
                {
                    return true;
                }
            }
            return false;
        }, { timeout: 90000, timeoutMsg: "CLI did not handle the additional message" });
        await _wait(async () => !(await _state()).acceptedWork, "completed CLI work", 30000);
        assertions.push(
            "Native Enter submits additional input during an active CLI tool and receives the steered reply"
        );
        await restarted.saveScreenshot(join(output, "codex-send.png"));
        const resumed = await _restartCodex();
        await resumed.waitUntil(async () =>
        {
            // Native history may group multiple steered inputs into one turn's user message.
            // Verify retained content rather than imposing Nanika's live bubble boundaries.
            const content = await (await resumed.$(".conversation")).getText();
            return ["NANIKA_NEW_DRAFT_OK", "sleep 12", "After the current command finishes", "NANIKA_STEER_OK"]
                .every(text => content.includes(text));
        }, { timeout: 30000, timeoutMsg: "Completed CLI conversation was not restored after restart" });
        await (await resumed.$("[data-composer]")).setValue(
            "Reply exactly NANIKA_RESUME_OK. Do not use tools."
        );
        await (await resumed.$("button[type=submit][aria-label=Send]")).click();
        await resumed.waitUntil(async () =>
        {
            for (const reply of await resumed.$$("article[data-role=assistant]"))
            {
                if ((await reply.getText()).includes("NANIKA_RESUME_OK"))
                {
                    return true;
                }
            }
            return false;
        }, { timeout: 90000 });
        await _wait(async () => !(await _state()).acceptedWork, "resumed CLI work", 30000);
        assertions.push("A CLI-confirmed conversation restores after process restart and accepts the next message");
        await (await resumed.$(".question-rail")).click();
        await (await resumed.$(".question-filter")).waitForExist({ timeout: 10000 });
        await (await resumed.$(".question-filter")).setValue("NANIKA_NEW_DRAFT_OK");
        await resumed.waitUntil(async () => (await resumed.$$(".question-entry")).length === 1, { timeout: 15000 });
        const liveMessage = await (await resumed.$("article[data-role=user]")).getAttribute("data-message-id");
        await (await resumed.$(".question-entry")).click();
        await resumed.waitUntil(
            async () =>
                (await (await resumed.$("article[data-role=user]")).getAttribute("data-message-id")) !== liveMessage,
            { timeout: 15000 }
        );
        await (await resumed.$(".latest-message")).waitForExist({ timeout: 15000 });
        await resumed.waitUntil(
            async () => (await (await resumed.$("article[data-role=user]")).getText()).includes("NANIKA_NEW_DRAFT_OK"),
            { timeout: 15000 }
        );
        await (await resumed.$(".latest-message")).click();
        await resumed.waitUntil(
            async () => (await (await resumed.$(".conversation")).getText()).includes("NANIKA_RESUME_OK"),
            { timeout: 15000 }
        );
        if ((await resumed.$$(".conversation .status-bar")).length !== 0)
        {
            throw new Error("Conversation shortcut footer reappeared");
        }
        assertions.push(
            "Provider question navigation reads a native question and returns to the live transcript without reconnecting"
        );

        await (await resumed.$("button[aria-label='Open conversation history']")).click();
        const historySearch = await resumed.$("input[aria-label='Search conversations']");
        await historySearch.waitForExist({ timeout: 10000 });
        await resumed.waitUntil(async () => (await resumed.$$(".collection-row")).length > 0, {
            timeout: 15000,
            timeoutMsg: "History inventory did not return any sessions"
        });
        await historySearch.setValue("NANIKA_NO_MATCH_1794479999999");
        await resumed.waitUntil(async () => (await resumed.$$(".collection-row")).length === 0, { timeout: 10000 });
        if ((await resumed.$$(".scan-progress")).length !== 0)
        {
            throw new Error("Filtering loaded history displayed a blocking loading scan");
        }
        await _key("escape", async () =>
        {
            await (await resumed.$("[data-composer]")).waitForExist({ timeout: 10000 });
        });
        assertions.push("Independent history inventory returns sessions and search filters without a loading scan");
        await resumed.saveScreenshot(join(output, "codex-restored.png"));
    }
    if (scenario === "codex")
    {
        await _activate();
        await search.setValue("Chat");
        await (await browser.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
            timeout: 15000
        });
        await driver.execute(`
            const samples = [];
            const started = performance.now();
            const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
            window.__nanikaResizeSampleComplete = false;
            let frame;
            let running = true;
            const sample = () => {
                if (!running) return;
                samples.push({time: performance.now() - started, width: innerWidth, height: innerHeight});
                if (samples.length < 240 && performance.now() - started < 2000) frame = requestAnimationFrame(sample);
                else window.__nanikaResizeSampleComplete = true;
            };
            window.__nanikaFinishResizeSample = () => {
                running = false;
                cancelAnimationFrame(frame);
                return {samples, reducedMotion, pixelRatio: devicePixelRatio, width: innerWidth, height: innerHeight};
            };
            sample();
        `);
        await _key("enter", async () =>
        {
            await (await driver.$(resumeDirectory ? ".conversation h1" : "input[aria-label='Search agents']"))
                .waitForExist({ timeout: 30000 });
        });
        await driver.waitUntil(async () => await driver.execute("return window.__nanikaResizeSampleComplete"), {
            timeout: 5000,
            timeoutMsg: "Native window frame sample did not finish"
        });
        const resizeEvidence = await driver.execute(`return window.__nanikaFinishResizeSample()`);
        await Bun.write(join(output, "codex-window-transition.json"), JSON.stringify(resizeEvidence, null, 2));
        if (!resumeDirectory)
        {
            await driver.waitUntil(async () =>
            {
                const text = await (await driver.$("[role=option][aria-selected=true]")).getText();
                return text.includes("Codex") && /\d+\.\d+/.test(text);
            }, { timeout: 30000 });
            await driver.waitUntil(async () =>
                await driver.execute(() =>
                {
                    const icons = [...document.querySelectorAll<HTMLImageElement>(".collection-icon img")];
                    return icons.length > 0 && icons.every(image => image.complete && image.naturalWidth > 0);
                }), { timeout: 15000 });
            await driver.saveScreenshot(join(output, "codex-providers.png"));
            await _key("enter", async () =>
            {
                await (await driver.$("[data-composer]")).waitForExist({ timeout: 30000 });
            });
        }
        else if (await (await driver.$("input[aria-label='Search agents']")).isExisting())
        {
            throw new Error("Remembered provider reopened the inventory during continuation");
        }
        await driver.execute(`
            const frame = document.querySelector('#__tauri_isolation__');
            if (!frame || getComputedStyle(frame).display !== 'none' || frame.getBoundingClientRect().height !== 0) {
                throw new Error('Native isolation frame participates in window layout');
            }
        `);
        const composer = await driver.$("[data-composer]");
        await driver.waitUntil(
            async () =>
                await driver.execute(() =>
                {
                    return document.activeElement === document.querySelector("[data-composer]");
                }),
            { timeout: 5000, timeoutMsg: "Chat entry did not focus the composer" }
        );
        const sendButton = await driver.$("button[type=submit][aria-label=Send]");
        const workspace = join(state, "codex-workspace");
        if (!resumeDirectory)
        {
            await (await driver.$("button[role=combobox][aria-label=Model]")).waitForEnabled({ timeout: 30000 });
            const policyBeforeModel = await _executionPolicy(driver);
            const retainedDraft = "Keep this unsent draft while choosing a model 中文";
            await composer.setValue(retainedDraft);
            await (await driver.$("button[role=combobox][aria-label=Model]")).click();
            // The Wry driver's DOM click focuses this trigger, but Bits Select
            // opens on pointerdown. Exercise its actual native keyboard contract.
            await _key("enter", async () =>
            {
                await (await driver.$("[role=listbox]")).waitForExist({ timeout: 15000 });
            });
            await _key("down", async () =>
            {
                await driver.waitUntil(async () =>
                {
                    const option = await driver.$("[role=option][data-highlighted]");
                    return await option.isExisting() && await option.getAttribute("aria-selected") !== "true";
                }, { timeout: 5000, timeoutMsg: "Native model catalog has no alternate keyboard selection" });
            });
            const selectedModel = (await (await driver.$("[role=option][data-highlighted]")).getText()).trim();
            await _key("enter", async () =>
            {
                await (await driver.$("[role=listbox]")).waitForExist({ reverse: true, timeout: 15000 });
            });
            await driver.waitUntil(
                async () =>
                {
                    const label = await (await driver.$(".conversation-summary .select-trigger .selected-label"))
                        .getText();
                    return label.trim() === selectedModel;
                },
                { timeout: 15000, timeoutMsg: "Model choice was not reflected in the composer model selector" }
            );
            const policyAfterModel = await _executionPolicy(driver);
            if (
                await driver.execute(readComposerText) !== retainedDraft
                || JSON.stringify(policyBeforeModel) !== JSON.stringify(policyAfterModel)
            )
            {
                throw new Error("Model selection lost the draft or changed effective execution policy before a turn");
            }
            await driver.saveScreenshot(join(output, "codex-model-pending.png"));
            // Make the isolated workspace's tool policy explicit without touching global CLI settings.
            await _codexPermissions(driver);
            await (await driver.$("input[aria-label='Search execution modes']")).waitForExist({ timeout: 15000 });
            let workspaceFound = false;
            for (const row of await driver.$$("[role=option]"))
            {
                if ((await (await row.$(".collection-title")).getText()).trim() === "Workspace")
                {
                    workspaceFound = true;
                    const text = await row.getText();
                    const current = text.includes("Current mode") || text.includes("Selected for the next message");
                    await row.click();
                    await _key(current ? "escape" : "enter", async () =>
                    {
                        await (await driver.$(".conversation h1")).waitForExist({ timeout: 15000 });
                    });
                    break;
                }
            }
            if (!workspaceFound)
            {
                throw new Error("Workspace mode is unavailable");
            }
            await composer.setValue("Reply with exactly NANIKA_UI_CODEX_OK. Do not use tools or modify files.");
            await sendButton.waitForEnabled({ timeout: 30000 });
            await sendButton.click();
            await driver.waitUntil(async () => await driver.execute(readComposerText) === "", { timeout: 10000 });
            await (await driver.$("button[aria-label='Stop']")).waitForEnabled({ timeout: 5000 });
            await driver.execute("return window.__TAURI_INTERNALS__.invoke('dismiss_launcher')");
            await _window("launcher", false);
            // Presentation remains hidden while the native provider completes its own accepted turn.
            await new Promise<void>(resolve =>
            {
                setTimeout(resolve, 5000);
            });
            await _activate();
            await driver.waitUntil(async () =>
            {
                const content = await (await driver.$(".conversation")).getText();
                const reply = await (await driver.$(".conversation article[data-role=assistant]")).getText();
                return reply.trim().endsWith("NANIKA_UI_CODEX_OK")
                    && content.includes("Send a message to start a task.")
                    && (await driver.$$(".conversation [role=alert]")).length === 0;
            }, { timeout: 90000, timeoutMsg: "Codex reply did not survive launcher hiding" });
            await driver.waitUntil(
                async () =>
                {
                    const currentModel = (
                        await (await driver.$(".conversation-summary .select-trigger .selected-label")).getText()
                    ).trim();
                    return currentModel === selectedModel
                        && (await _executionPolicy(driver)).some(row => row.includes("Workspace"));
                },
                {
                    timeout: 15000,
                    timeoutMsg: "Completed native turn did not acknowledge the selected model and workspace policy"
                }
            );
            assertions.push(
                "native model selection retains the draft and policy until the first actual turn confirms it"
            );
            await composer.setValue(
                "Work only in the current directory. Read fixture.txt and append the exact line NANIKA_EDIT_OK, preserving its original content. Run the harmless shell command `pwd > command-cwd.txt`. Finally reply with the original first line followed by a space and NANIKA_UI_TOOLS_OK. Do not access other directories or use network tools."
            );
            await sendButton.click();
            await driver.execute("return window.__TAURI_INTERNALS__.invoke('dismiss_launcher')");
            await _window("launcher", false);
            await _wait(
                async () =>
                {
                    const command = Bun.file(join(workspace, "command-cwd.txt"));
                    const fixture = await Bun.file(join(workspace, "fixture.txt")).text();
                    return await command.exists() && fixture === "NANIKA_UI_READ_7193\nNANIKA_EDIT_OK\n";
                },
                "hidden native file operations",
                90000
            );
            await _activate();
            await driver.waitUntil(async () =>
            {
                const conversation = await (await driver.$(".conversation")).getText();
                return conversation.includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK")
                    && await (await driver.$("button[aria-label='Open conversation history']")).isEnabled()
                    && (await driver.$$(".conversation article[data-role=tool]")).length > 0;
            }, { timeout: 90000, timeoutMsg: "Native local operations and tool status did not complete" });
            const fixture = await Bun.file(join(workspace, "fixture.txt")).text();
            const commandCwd = await realpath((await Bun.file(join(workspace, "command-cwd.txt")).text()).trim());
            if (fixture !== "NANIKA_UI_READ_7193\nNANIKA_EDIT_OK\n" || commandCwd !== await realpath(workspace))
            {
                throw new Error("Native tool execution changed the fixture incorrectly or used a different cwd");
            }
            if ((await driver.$$("[role=alert]")).length > 0)
            {
                throw new Error("Chat displayed an error after native tool execution");
            }
            await driver.execute(`
                const bounds = document.querySelector('.conversation').getBoundingClientRect();
                if (Math.abs(bounds.top) > 1 || Math.abs(bounds.bottom - innerHeight) > 1 || scrollY !== 0) {
                    throw new Error('Native window root scrolled during conversation input');
                }
            `);
            await driver.saveScreenshot(join(output, "codex-tools.png"));
            assertions.push("native read, edit and command execute in the selected workspace with visible tool status");
        }
        else
        {
            await (await driver.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 30000 });
            if (!(await (await driver.$(".conversation")).getText()).includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"))
            {
                throw new Error("Codex continuation did not restore the owned workspace's completed tool turn");
            }
            assertions.push(
                "owned prior native session restored; previously passed model/tool gates were not replayed"
            );
        }
        if (resumeStage !== "lifecycle")
        {
            // Empty assistant placeholders are intentionally absent from the UI.
            // Identify this turn by excluding replies that existed before submission.
            await driver.execute(
                "window.__nanikaPreviousReplies = new Set(document.querySelectorAll('article[data-role=assistant]'))"
            );
            await composer.setValue(
                "Output 80 numbered lines, each containing the words Streaming layout verification. End with NANIKA_STREAM_COMPLETE on its own line. Do not use tools, access the network or modify files."
            );
            await sendButton.click();
            await driver.waitUntil(async () => await driver.execute(readComposerText) === "", { timeout: 10000 });
            await _window("launcher", true, true);
            await driver.execute(`
                const texts = new Map();
                const composer = document.querySelector('[data-composer]');
                const initial = composer.getBoundingClientRect();
                const previousReplies = window.__nanikaPreviousReplies;
                delete window.__nanikaPreviousReplies;
                const evidence = { frames: 0, changes: 0, failures: [], running: true, interrupted: false };
                for (const article of document.querySelectorAll('article[data-role=assistant]')) {
                    const text = article.querySelector('.markdown-body');
                    if (text) texts.set(article, {node: text, length: text.textContent.length});
                }
                window.__nanikaStreamEvidence = evidence;
                const activity = () => {
                    if (document.visibilityState !== 'visible' || !document.hasFocus()) evidence.interrupted = true;
                };
                window.addEventListener('blur', activity);
                document.addEventListener('visibilitychange', activity);
                window.__nanikaStopStreamSample = () => {
                    evidence.running = false;
                    window.removeEventListener('blur', activity);
                    document.removeEventListener('visibilitychange', activity);
                    return evidence;
                };
                const sample = () => {
                    if (!evidence.running) return;
                    evidence.frames++;
                    const bounds = composer.getBoundingClientRect();
                    if (!composer.isConnected || Math.abs(bounds.top - initial.top) > 1 || Math.abs(bounds.height - initial.height) > 1) {
                        if (!evidence.failures.includes('composer moved')) evidence.failures.push('composer moved');
                    }
                    for (const article of document.querySelectorAll('article[data-role=assistant]')) {
                        const text = article.querySelector('.markdown-body');
                        const previous = texts.get(article);
                        if (previous && (!text || previous.node !== text || text.textContent.length < previous.length)) {
                            if (!evidence.failures.includes('text replaced or shortened')) evidence.failures.push('text replaced or shortened');
                        }
                        if (text) {
                            if (!previousReplies.has(article) && (!previous || previous.length !== text.textContent.length)) evidence.changes++;
                            texts.set(article, {node: text, length: text.textContent.length});
                        }
                    }
                    requestAnimationFrame(sample);
                };
                requestAnimationFrame(sample);
            `);
            let streamEvidence: { changes: number; failures: string[]; frames: number; interrupted: boolean; };
            try
            {
                await driver.waitUntil(async () =>
                {
                    if (await driver.execute("return window.__nanikaStreamEvidence.interrupted"))
                    {
                        return true;
                    }
                    const replies = await driver.$$(".conversation article[data-role=assistant]");
                    const reply = replies.at(-1);
                    return !!reply && (await reply.getText()).includes("NANIKA_STREAM_COMPLETE")
                        && await (await driver.$("button[aria-label='Open conversation history']")).isEnabled();
                }, { timeout: 90000, timeoutMsg: "Native visible stream did not finish" });
            }
            finally
            {
                // A failed wait must retain its samples too. Hidden rendering is never visible-stream evidence.
                streamEvidence = await driver.execute("return window.__nanikaStopStreamSample()");
                await Bun.write(join(output, "codex-stream-stability.json"), JSON.stringify(streamEvidence, null, 2));
            }
            if (streamEvidence.interrupted)
            {
                const native = await _state();
                throw new Error(
                    `Visible stream lost native focus or visibility; foreground PID ${
                        native.foregroundPid ?? "unknown"
                    }, test PID ${native.pid}`
                );
            }
            if (streamEvidence.frames < 2 || streamEvidence.changes < 2 || streamEvidence.failures.length > 0)
            {
                throw new Error(`Native stream stability failed: ${JSON.stringify(streamEvidence)}`);
            }
            await driver.saveScreenshot(join(output, "codex-stream-complete.png"));
            assertions.push(
                "visible native stream preserves message nodes, text length and composer geometry across sampled frames"
            );
            const title = `Nanika Codex UI acceptance ${identity}`;
            await (await driver.$("button[aria-label='Rename conversation']")).click();
            await (await driver.$("input[aria-label='Conversation title']")).setValue(title);
            await _key("enter", async () =>
            {
                await driver.waitUntil(
                    async () => (await (await driver.$(".conversation h1")).getText()).trim() === title,
                    {
                        timeout: 30000
                    }
                );
            });
            await (await driver.$("button[aria-label='New conversation']")).click();
            await driver.waitUntil(async () =>
            {
                return (await driver.$$(".conversation article")).length === 0
                    && await (await driver.$("button[aria-label='Open conversation history']")).isEnabled();
            }, { timeout: 30000 });
            await driver.saveScreenshot(join(output, "codex-empty.png"));
            await (await driver.$("button[aria-label='Open conversation history']")).click();
            await (await driver.$("input[aria-label='Search conversations']")).waitForExist({ timeout: 15000 });
            await _key("escape", async () =>
            {
                await (await driver.$(".conversation h1")).waitForExist({ timeout: 15000 });
            });
            await (await driver.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 30000 });
            await (await driver.$("button[aria-label='Open conversation history']")).click();
            const historySearch = await driver.$("input[aria-label='Search conversations']");
            await historySearch.waitForExist({ timeout: 15000 });
            await historySearch.setValue(title);
            const restored = await driver.$(`.collection-title=${title}`);
            await restored.waitForExist({ timeout: 30000 });
            await driver.saveScreenshot(join(output, "codex-history.png"));
            await restored.click();
            await _key("enter", async () =>
            {
                await (await driver.$(".conversation h1")).waitForExist({ timeout: 30000 });
            });
            await driver.waitUntil(async () =>
            {
                return (await (await driver.$(".conversation h1")).getText()).trim() === title
                    && (await (await driver.$(".conversation")).getText()).includes(
                        "NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"
                    )
                    && (await driver.$$("[role=alert]")).length === 0;
            }, { timeout: 30000 });
            for (let visit = 0; visit < 3; visit++)
            {
                const history = await driver.$("button[aria-label='Open conversation history']");
                await history.waitForEnabled({ timeout: 15000 });
                await history.click();
                const query = await driver.$("input[aria-label='Search conversations']");
                await query.waitForExist({ timeout: 15000 });
                if (visit === 0)
                {
                    await _key("escape", async () =>
                    {
                        await (await driver.$(".conversation h1")).waitForExist({ timeout: 15000 });
                    });
                }
                else
                {
                    await query.setValue(title);
                    const entry = await driver.$(`.collection-title=${title}`);
                    await entry.waitForExist({ timeout: 15000 });
                    await entry.click();
                    await _key("enter", async () =>
                    {
                        await (await driver.$(".conversation h1")).waitForExist({ timeout: 30000 });
                    });
                }
                await driver.waitUntil(async () =>
                {
                    const text = await (await driver.$(".conversation")).getText();
                    return text.includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK")
                        && !text.includes("Text source authority was revoked")
                        && !text.includes("The text source changed")
                        && !text.includes("active writer")
                        && await (await driver.$("button[aria-label='Open conversation history']")).isEnabled();
                }, {
                    timeout: 30000,
                    timeoutMsg: "Repeated history navigation lost text authority or native ownership"
                });
            }
            assertions.push(
                "history Escape and repeated restoration preserve readable messages and available controls"
            );
            assertions.push(
                "native rename, new session, history and restored transcript work through the actual Chat UI"
            );
            await driver.saveScreenshot(join(output, "codex-conversation.png"));
            assertions.push(
                "actual Codex CLI turn streams through the extension UI and survives hide/OS-shortcut restoration"
            );
            await browser.deleteSession();
            browser = undefined;
            await _closeApplication();
            child = await OwnedProcess.spawn(
                await processRunner(),
                [executable, "restart", state, identity, String(port)],
                root,
                { ...process.env, NANIKA_E2E_CODEX: "1" },
                true,
                Bun.file(join(output, "restart.log"))
            );
            await _wait(async () =>
            {
                const native = await _state().catch(() => null);
                if (native?.pid !== child.pid || native.identity !== identity)
                {
                    return false;
                }
                try
                {
                    return (await fetch(`http://127.0.0.1:${port}/status`, {
                        signal: AbortSignal.any([cancellation.signal, AbortSignal.timeout(2000)])
                    })).ok;
                }
                catch
                {
                    return false;
                }
            }, "restarted driver and native state readiness");
            await _activate();
            browser = await remote({
                hostname: "127.0.0.1",
                port,
                path: "/",
                logLevel: "warn",
                connectionRetryCount: 0,
                connectionRetryTimeout: 10000,
                capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true }
            });
            await browser.switchToWindow("launcher");
            const restarted = browser;
            const restartSearch = await restarted.$("input[aria-label='Search for apps and commands']");
            await restartSearch.waitForExist({ timeout: 15000 });
            await restartSearch.setValue("Chat");
            await (await restarted.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
                timeout: 15000
            });
            await _key("enter", async () =>
            {
                await (await restarted.$(".conversation h1")).waitForExist({ timeout: 30000 });
            });
            if (await (await restarted.$("input[aria-label='Search agents']")).isExisting())
            {
                throw new Error("Remembered provider reopened the inventory after restart");
            }
            await restarted.waitUntil(async () =>
            {
                return (await (await restarted.$(".conversation h1")).getText()).trim() === title
                    && (await (await restarted.$(".conversation")).getText()).includes(
                        "NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"
                    )
                    && await (await restarted.$("button[aria-label='Open conversation history']")).isEnabled()
                    && (await restarted.$$("[role=alert]")).length === 0;
            }, { timeout: 30000, timeoutMsg: "Restart did not restore the selected native session and title" });
            await restarted.saveScreenshot(join(output, "codex-restarted.png"));
            assertions.push("full application restart restores the selected native conversation, title and transcript");
        }
        const restarted = browser;
        const restoredComposer = await restarted.$("[data-composer]");
        await restoredComposer.setValue(
            "Run exactly the harmless shell command `sleep 30` in the current directory. Do not read or modify files, access other directories, or use network tools. Wait for the command to finish."
        );
        await (await restarted.$("button[type=submit][aria-label=Send]")).click();
        await restarted.waitUntil(async () =>
        {
            const labels = await restarted.$$("article[data-role=tool] .message-label");
            for (const label of labels)
            {
                if ((await label.getText()).trim() === "Running")
                {
                    return true;
                }
            }
            return false;
        }, { timeout: 30000, timeoutMsg: "Native command did not enter running state before Stop" });
        if (
            !(await (await restarted.$("button[aria-label='New conversation']")).isEnabled())
            || !(await (await restarted.$("button[aria-label='Open conversation history']")).isEnabled())
        )
        {
            throw new Error("Active native turn blocked modeless session navigation");
        }
        const activeDraft = "Keep this draft while active lifecycle changes are rejected 中文";
        await restoredComposer.setValue(activeDraft);
        await _key("settings", async () => _window("settings", true, true));
        await restarted.switchToWindow("settings");
        const providerEnabled = await restarted.$('[id="setting-chat.codex.enabled"]');
        await providerEnabled.waitForExist({ timeout: 10000 });
        const extensionEnabled = await restarted.$('[aria-labelledby="extension-enabled-title"] [role=switch]');
        const beforeSettings = await restarted.execute<SettingsSnapshot, []>(
            "return window.__TAURI_INTERNALS__.invoke('read_settings', {updates:null})"
        );
        const beforeChat = beforeSettings.extensions.find(extension => extension.id === "com.nanika.chat");
        if (!beforeChat?.enabled || !beforeChat.configuration || !(await _state()).acceptedWork)
        {
            throw new Error("Lifecycle rejection requires an enabled Chat with accepted work");
        }
        await extensionEnabled.click();
        await restarted.waitUntil(async () =>
            await extensionEnabled.getAttribute("aria-checked") === "true"
            && await extensionEnabled.isEnabled(), { timeout: 5000 });
        await (await restarted.$(".toast")).waitForExist({ timeout: 5000 });
        await (await restarted.$(".toast button")).click();
        await providerEnabled.click();
        await (await restarted.$(".toast")).waitForExist({ timeout: 5000 });
        await providerEnabled.waitForEnabled({ timeout: 5000 });
        const guardedSettings = await restarted.execute<SettingsSnapshot, []>(
            "return window.__TAURI_INTERNALS__.invoke('read_settings', {updates:null})"
        );
        const guardedChat = guardedSettings.extensions.find(extension => extension.id === "com.nanika.chat");
        await Bun.write(
            join(output, "codex-active-lifecycle-state.json"),
            JSON.stringify(
                {
                    before: beforeChat.configuration,
                    configuration: guardedChat?.configuration,
                    native: await _state()
                },
                null,
                2
            )
        );
        const beforeConfig = beforeChat.configuration;
        const afterConfig = guardedChat?.configuration;
        if (
            !guardedChat?.enabled
            || JSON.stringify(afterConfig?.saved) !== JSON.stringify(beforeConfig.saved)
            || JSON.stringify(afterConfig?.effective) !== JSON.stringify(beforeConfig.effective)
            || !(await _state()).acceptedWork
        )
        {
            throw new Error("Rejected lifecycle changes altered configuration or stopped accepted work");
        }
        await restarted.saveScreenshot(join(output, "codex-active-lifecycle-rejected.png"));
        // Settings keeps a failed edit as a draft. Restore this test's control
        // without confusing that draft with the saved/effective configuration.
        if (await providerEnabled.getAttribute("aria-checked") !== "true")
        {
            await providerEnabled.click();
            await providerEnabled.waitForEnabled({ timeout: 5000 });
        }
        await restarted.execute(
            "return window.__TAURI_INTERNALS__.invoke('settings_window_action', {action:{kind:'close'}})"
        );
        await _window("settings", false);
        await _activate();
        if (await restarted.execute(readComposerText) !== activeDraft)
        {
            throw new Error("Active lifecycle rejection lost the unsent draft");
        }
        assertions.push(
            "active native work rejects disable and provider configuration changes without losing work, settings or draft"
        );
        // Composer morphs Send into Stop only when empty; clear the draft to invoke Stop.
        await restoredComposer.setValue("");
        await (await restarted.$("button[aria-label=Stop]")).waitForEnabled({ timeout: 5000 });
        await (await restarted.$("button[aria-label=Stop]")).click();
        await (await restarted.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 15000 });
        await restarted.waitUntil(async () =>
        {
            const labels = await restarted.$$("article[data-role=tool] .message-label");
            for (const label of labels)
            {
                if ((await label.getText()).trim() === "Running")
                {
                    return false;
                }
            }
            return true;
        }, { timeout: 5000, timeoutMsg: "Cancelled tool still displayed as Running" });
        await restoredComposer.setValue("Reply with exactly NANIKA_AFTER_STOP_OK. Do not use tools or modify files.");
        await (await restarted.$("button[type=submit][aria-label=Send]")).click();
        await restarted.waitUntil(async () =>
        {
            const replies = await restarted.$$(".conversation article[data-role=assistant]");
            const lastReply = replies.at(-1);
            return !!lastReply && (await lastReply.getText()).trim().endsWith("NANIKA_AFTER_STOP_OK")
                && await (await restarted.$("button[aria-label='Open conversation history']")).isEnabled()
                && (await restarted.$$("[role=alert]")).length === 0;
        }, { timeout: 90000, timeoutMsg: "Conversation did not recover after native Stop" });
        await restarted.waitUntil(async () =>
            await restarted.execute(() =>
            {
                const viewport = document.querySelector<HTMLElement>(".conversation-scroll .scroll-viewport");
                return !!viewport && Math.abs(viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop) <= 2;
            }), { timeout: 3000, timeoutMsg: "Native transcript did not follow the completed reply" });
        await restarted.saveScreenshot(join(output, "codex-after-stop.png"));
        assertions.push("native Stop interrupts an executing command and permits the next turn");
        const policyBeforeMode = await _executionPolicy(restarted);
        await _codexPermissions(restarted);
        await (await restarted.$("input[aria-label='Search execution modes']")).waitForExist({ timeout: 15000 });
        await restarted.saveScreenshot(join(output, "codex-modes.png"));
        await (await restarted.$(".collection-title=Read-only")).click();
        await _key("enter", async () =>
        {
            await (await restarted.$(".conversation h1")).waitForExist({ timeout: 15000 });
        });
        await (await restarted.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 15000 });
        const policyAfterMode = await _executionPolicy(restarted);
        if (JSON.stringify(policyBeforeMode) !== JSON.stringify(policyAfterMode))
        {
            throw new Error("Execution mode was committed before native confirmation or changed unrelated context");
        }
        for (const allow of [false, true])
        {
            const filename = allow ? "permission-allowed.txt" : "permission-denied.txt";
            await restoredComposer.setValue(
                `In the current directory, run exactly \`printf NANIKA_APPROVED > ${filename}\` using the shell tool. Request approval if required by the sandbox. Respect a denied approval and do not retry or use another tool to write the file. Do not read or change any other files or use network tools. Then reply briefly with the result.`
            );
            await (await restarted.$("button[type=submit][aria-label=Send]")).click();
            const permission = await restarted.$(".permissions fieldset");
            await permission.waitForExist({ timeout: 60000 });
            if (!(await permission.getText()).includes(filename))
            {
                throw new Error("Native permission does not describe the expected test file");
            }
            await restarted.saveScreenshot(join(output, `codex-permission-${allow ? "allow" : "deny"}.png`));
            const buttons = await permission.$$("button");
            let selected = false;
            for (const button of buttons)
            {
                const label = (await button.getText()).trim();
                if (
                    allow
                        ? label === "Allow once"
                        : label === "Decline and continue"
                )
                {
                    await button.click();
                    selected = true;
                    break;
                }
            }
            if (!selected)
            {
                throw new Error("Native permission omitted the expected one-shot choice");
            }
            await (await restarted.$("button[aria-label='Open conversation history']")).waitForEnabled({
                timeout: 60000
            });
            if ((await restarted.$$(".permissions fieldset")).length || (await restarted.$$("[role=alert]")).length)
            {
                throw new Error("Permission decision did not settle cleanly");
            }
            await restarted.waitUntil(
                async () => (await _executionPolicy(restarted)).some(row => row.includes("Read-only")),
                { timeout: 15000, timeoutMsg: "Completed native turn did not confirm the read-only policy" }
            );
            const file = Bun.file(join(workspace, filename));
            if (allow ? !await file.exists() || await file.text() !== "NANIKA_APPROVED" : await file.exists())
            {
                throw new Error("Filesystem effects did not match the permission decision");
            }
        }
        assertions.push("native Read-only mode and one-shot permission denial/allowance match actual file effects");
    }
    if (scenario === "application")
    {
        await _key("launcher", async () => _window("launcher", true, true));
        await _launcherReady();
        assertions.push("OS global shortcut restores the launcher");
        await search.setValue("System");
        await (await browser.$("[role=option][aria-posinset='2']")).waitForExist({ timeout: 15000 });
        const selected = () => driver.$("[role=option][aria-selected=true]");
        const firstSelection = await (await selected()).getAttribute("id");
        await _key("down", async () =>
        {
            await _wait(
                async () => (await (await selected()).getAttribute("id")) !== firstSelection,
                "next search result"
            );
        });
        await _key("up", async () =>
        {
            await _wait(
                async () => (await (await selected()).getAttribute("id")) === firstSelection,
                "previous search result"
            );
        });
        assertions.push("native arrow keys navigate actual search results");
        await search.setValue("Empty Trash");
        const trash = await browser.$("[role=option] .title[title='Empty Trash']");
        await trash.waitForExist({ timeout: 15000 });
        await trash.click();
        await (await browser.$("[role=alertdialog]")).waitForExist({ timeout: 5000 });
        await _key("escape", async () =>
        {
            await (await driver.$("[role=alertdialog]")).waitForExist({ reverse: true, timeout: 5000 });
        });
        await _window("launcher", true, true);
        assertions.push("system confirmation cancels through native Escape without hiding launcher");
        await trash.click();
        await (await browser.$("[role=alertdialog]")).waitForExist({ timeout: 5000 });
        await _key("switch-app", async () => _window("launcher", false));
        await _key("launcher", async () => _window("launcher", true, true));
        await _launcherReady();
        await _wait(
            async () =>
                await driver.execute(
                    "return document.activeElement === document.querySelector('.launcher input[role=combobox]')"
                ) === true,
            "native restoration of search input focus"
        );
        await (await browser.$("[role=alertdialog]")).waitForExist({ reverse: true, timeout: 5000 });
        if (await search.getValue() !== "Empty Trash")
        {
            throw new Error("Focus loss discarded the launcher's query");
        }
        assertions.push(
            "OS app switching dismisses confirmation; shortcut restores the previous query without a stale dialog"
        );
        await _key("settings", async () => _window("settings", true, true));
        await browser.switchToWindow("settings");
        await (await browser.$("input[aria-label='Search settings']")).waitForExist({ timeout: 10000 });
        await browser.saveScreenshot(join(output, "settings.png"));
        assertions.push("native settings shortcut opens the actual Settings window");
        await browser.switchToWindow("launcher");
        await browser.execute(`
            window.__nanikaLocalizationBaseline = {
                input: document.querySelector('input[aria-label="Search for apps and commands"]'),
                query: document.querySelector('input[aria-label="Search for apps and commands"]').value,
                selected: document.querySelector('[role=option][aria-selected=true]')
            };
        `);
        await browser.switchToWindow("settings");
        await _selectLanguage("zh-Hans", "zh-Hans");
        await browser.execute(`
            const names = [...document.querySelectorAll('.sidebar button')].map(button => button.textContent.trim());
            for (const name of ['应用程序', '脚本', '计算器', '剪贴板历史', '系统']) {
                if (!names.includes(name)) throw new Error('Missing packaged extension translation: ' + name);
            }
        `);
        assertions.push("all built-in names render Chinese from packaged resources through authorized metadata reads");
        await browser.saveScreenshot(join(output, "settings-chinese.png"));
        await browser.switchToWindow("launcher");
        await _wait(
            async () => await driver.execute("return document.documentElement.lang === 'zh-Hans'") === true,
            "launcher localization delivery"
        );
        await browser.execute(`
            const before = window.__nanikaLocalizationBaseline;
            if (document.querySelector('input[aria-label="搜索应用和命令"]') !== before.input
                || before.input.value !== before.query
                || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
                throw new Error('Language switching replaced launcher state');
            }
            if (before.selected.querySelector('.collection-title').textContent !== '清倒废纸篓'
                || before.selected.querySelector('.subtitle').textContent !== '系统'
                || before.selected.querySelector('mark')) {
                throw new Error('Packaged root candidate did not translate coherently');
            }
        `);
        await browser.switchToWindow("settings");
        await _selectLanguage("en", "en");
        assertions.push(
            "real language saves update both retained WebViews, native title and tray labels without replacing launcher query or selection"
        );
        const systemLanguage = await Bun.file(join(state, "system-language.json")).json() as { locale: string; };
        if (systemLanguage.locale !== "en" && systemLanguage.locale !== "zh-Hans")
        {
            throw new Error("Native system-language observation returned an unsupported locale");
        }
        await _selectLanguage("system", systemLanguage.locale);
        await browser.switchToWindow("launcher");
        await _wait(
            async () => await driver.execute("return document.documentElement.lang") === systemLanguage.locale,
            "Follow System delivery to Launcher"
        );
        await browser.execute(`
            const before = window.__nanikaLocalizationBaseline;
            if (document.querySelector('.launcher input[role=combobox]') !== before.input
                || before.input.value !== before.query
                || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
                throw new Error('Follow System replaced retained launcher state');
            }
        `);
        await Bun.write(join(output, "system-language.json"), Bun.file(join(state, "system-language.json")));
        assertions.push(
            "Follow System saves the preference and converges both retained WebViews and native title on the current OS language"
        );
        await browser.switchToWindow("settings");
        await _selectLanguage("en", "en");
        await _verifyApplicationReveal();
        if (process.platform === "darwin")
        {
            await _verifyApplicationNames();
        }
        const marker = identity;
        const copiedHtml = (await Bun.file(
            join(root, "apps/desktop/frontend/tests/syntax/fixtures/inline-chart.txt")
        ).text()).replace("<title>", `<title>${marker} `);
        clipboard = new NativeFixture([executable, "clipboard", copiedHtml], "clipboard");
        await clipboard.expect("seeded", cancellation.signal);
        await _key("launcher", async () => _window("launcher", true, true));
        await _launcherReady();
        await search.setValue("Clipboard History");
        await (await browser.$("[role=option][aria-selected=true] .title[title='Clipboard History']"))
            .waitForExist({ timeout: 15000 });
        await _key("enter", async () =>
        {
            await (await driver.$("button[aria-label='\u2068Clipboard History\u2069 menu']")).waitForExist({
                timeout: 10000
            });
        });
        assertions.push("native Enter opens the selected extension through the real runtime");
        const filter = await browser.$("input[aria-label='Search clipboard history']");
        await filter.setValue(marker);
        await browser.waitUntil(async () =>
        {
            const items = await driver.$$("[role=option]");
            const item = items[0];
            return items.length === 1 && item !== undefined && (await item.getText()).includes(marker);
        }, { timeout: 15000 });
        await browser.waitUntil(async () =>
        {
            return (await driver.$$(".text-document [class^='syntax-token-']")).length > 0;
        }, { timeout: 5000 });
        const preview = await browser.$(".text-document");
        if (await preview.getProperty("textContent") !== copiedHtml)
        {
            throw new Error("First Clipboard HTML preview changed the copied source");
        }
        assertions.push("first Clipboard HTML preview highlights from a cold worker without copying again");
        const openedAt = await browser.execute<number, []>("return performance.timeOrigin");
        // The first preview previously triggered a delayed document reload in dev.
        // Keep the real runtime open beyond that delay to cover packaged behavior too.
        await Bun.sleep(3000);
        cancellation.signal.throwIfAborted();
        if (
            await browser.execute<number, []>("return performance.timeOrigin") !== openedAt
            || !await filter.isExisting() || await filter.getValue() !== marker
        )
        {
            throw new Error("First Clipboard preview reloaded or returned to the launcher");
        }
        assertions.push("first Clipboard preview remains in the same document and extension after three seconds");
        await (await browser.$("button[aria-label='\u2068Clipboard History\u2069 menu']")).click();
        await (await browser.$("[role=menu]")).waitForExist({ timeout: 5000 });
        await browser.execute(`
            const areas = [...document.querySelectorAll('.scroll-area')].filter(area => area.clientWidth && area.clientHeight);
            if (areas.length < 3) throw new Error('Native list, detail and menu scroll areas were not present');
            for (const area of areas) {
                const viewport = area.querySelector(':scope > .scroll-viewport');
                const rail = area.querySelector(':scope > .scroll-track');
                if (viewport.getBoundingClientRect().right > rail.getBoundingClientRect().left - 2)
                    throw new Error('Native scrollbar overlaps content: ' + area.className);
            }
        `);
        assertions.push("native list, detail and menu scrollbars have separate content boundaries");
        const menuItems = await browser.$$("[role=menuitem]");
        const settingsItem = await menuItems.find(async item => (await item.getText()).startsWith("Settings"));
        if (!settingsItem)
        {
            throw new Error("Extension menu has no Settings item");
        }
        await settingsItem.click();
        await _window("settings", true, true);
        await browser.switchToWindow("settings");
        await (await browser.$("input[aria-label='Maximum history entries']")).waitForExist({ timeout: 10000 });
        await browser.saveScreenshot(join(output, "extension-settings.png"));
        assertions.push("extension menu Settings navigates the actual Settings window to Clipboard");
        const sections = await browser.$$("nav[aria-label='Settings sections'] button");
        const applications = await sections.find(async item => (await item.getText()).trim() === "Applications");
        if (!applications)
        {
            throw new Error("Settings has no Applications section");
        }
        await applications.click();
        const directories = await browser.$("[role=group][aria-label=Folders]");
        await directories.waitForExist({ timeout: 10000 });
        const previousPaths = await directories.getText();
        const configFile = Bun.file(join(state, "data/config/extensions/com.nanika.application/settings.jsonc"));
        const previousConfig = await configFile.exists() ? await configFile.text() : null;
        await (await directories.$(".directory-toolbar button")).click();
        await _wait(async () => _pickerOpen(), "native folder picker");
        await _key("escape", async () =>
        {
            await _wait(
                async () => !await _pickerOpen(),
                "folder picker cancellation"
            );
        });
        await _window("settings", true, true);
        const currentConfig = await configFile.exists() ? await configFile.text() : null;
        if (await directories.getText() !== previousPaths || currentConfig !== previousConfig)
        {
            throw new Error("Cancelling the folder picker changed configured folders");
        }
        assertions.push("native folder picker opens and cancels without changing configuration");
        await _key("launcher", async () => _window("launcher", true, true));
        await _launcherReady();
        await filter.setValue(marker);
        await browser.waitUntil(async () =>
        {
            const items = await driver.$$("[role=option]");
            const item = items[0];
            return items.length === 1 && item !== undefined && (await item.getText()).includes(marker);
        }, { timeout: 15000 });
        await clipboard.command("replace", "replaced", cancellation.signal);
        await _key("enter", async () => _window("launcher", false));
        await clipboard.command("verify", "verified", cancellation.signal);
        assertions.push("real clipboard capture and selected-entry copy round trip preserve the fixture text");
    }
}
catch (error)
{
    failures.push(error);
    if (quitDialogRequested)
    {
        try
        {
            await _dismissQuitDialog();
        }
        catch (cleanupError)
        {
            failures.push(cleanupError);
        }
    }
    if (
        [
            "codex-quit",
            "codex-editing",
            "codex-motion",
            "codex-hidden-motion",
            "codex-focus",
            "codex-reconnect",
            "codex-replace",
            "codex-signin"
        ].includes(
            scenario
        )
        && (child.exitCode === null && child.signalCode === null)
    )
    {
        // A native modal can block WebDriver and the app's own event snapshots.
        // Release the desktop before collecting diagnostics or waiting on UI cleanup.
        try
        {
            await stopProcessTree(child, "SIGTERM");
        }
        catch (cleanupError)
        {
            failures.push(cleanupError);
        }
    }
    if (browser && (child.exitCode === null && child.signalCode === null))
    {
        try
        {
            await browser.saveScreenshot(join(output, "failure.png"));
            await Bun.write(join(output, "failure.html"), await browser.getPageSource());
            await Bun.write(
                join(output, "input.json"),
                JSON.stringify(
                    await browser.execute(`
                return { events: window.__nanikaE2eInput, errors: window.__nanikaE2eErrors, visible: document.visibilityState,
                    focused: document.hasFocus(), active: document.activeElement?.outerHTML };
            `),
                    null,
                    2
                )
            );
        }
        catch (captureError)
        {
            failures.push(captureError);
        }
    }
}
finally
{
    await markdownServer?.stop(true);
    // Cancellation stops the scenario, but must not cancel OS-state restoration.
    restoring = true;
    if (fileReveal)
    {
        try
        {
            await fileReveal.close();
            assertions.push("owned file reveal windows closed");
        }
        catch (error)
        {
            failures.push(error);
        }
    }
    if (process.platform === "win32" && (child.exitCode === null && child.signalCode === null))
    {
        try
        {
            // Close only this test process's native dialogs before requesting
            // shutdown, which otherwise waits behind the modal message loop.
            await _command("cancel-picker", String(child.pid));
        }
        catch (error)
        {
            failures.push(error);
        }
    }
    if (ime)
    {
        try
        {
            try
            {
                if (imeShortcutActive && imeShortcut)
                {
                    if (!(await _state()).windows.launcher?.visible)
                    {
                        await _activate();
                    }
                    await _launcherReady();
                    await _key(imeShortcut, async () => _window("launcher", true, true));
                    imeShortcutActive = false;
                }
            }
            finally
            {
                await ime.close();
            }
            assertions.push("original OS input source restored");
        }
        catch (error)
        {
            failures.push(error);
        }
    }
    try
    {
        if (
            ownsCodexSession
            && (child.exitCode === null && child.signalCode === null)
            && (await _state()).acceptedWork
        )
        {
            // This cancels only the isolated test's turn. Hiding the product UI
            // must never cancel accepted work or open an exit confirmation.
            // A failed Settings scenario leaves WebDriver in another WebView.
            // Select the launcher document without activating the native window.
            await browser?.switchToWindow("launcher");
            await browser?.execute(() =>
            {
                document.querySelector<HTMLButtonElement>('button[aria-label="Stop"]')?.click();
            });
            await _wait(async () => !(await _state()).acceptedWork, "test turn stopped before cleanup", 15000);
        }
    }
    catch (error)
    {
        failures.push(error);
    }
    try
    {
        if ((child.exitCode === null && child.signalCode === null))
        {
            await browser?.deleteSession();
        }
    }
    catch (error)
    {
        failures.push(error);
    }
    try
    {
        await _closeApplication();
    }
    catch (error)
    {
        failures.push(error);
    }
    if (quitDialogRequested)
    {
        try
        {
            await _dismissQuitDialog();
            quitDialogRequested = false;
        }
        catch (error)
        {
            failures.push(error);
        }
    }
    if (clipboard)
    {
        try
        {
            await clipboard.close();
            assertions.push("original OS clipboard restored");
        }
        catch (error)
        {
            failures.push(error);
        }
    }
    await Bun.write(
        join(output, "report.json"),
        JSON.stringify(
            {
                scenario,
                resumedFrom: resumeDirectory ? state : null,
                assertions,
                failures: failures.map(_describeError),
                platform: process.platform,
                native: await _state().catch(() => null),
                state,
                identity
            },
            null,
            2
        )
    );
    process.removeListener("SIGINT", interrupt);
    process.removeListener("SIGTERM", interrupt);
    control.removeAllListeners();
    control.close();
}
if (failures.length)
{
    throw new AggregateError(failures, `E2E failed: ${output}`);
}
console.log(`E2E passed: ${assertions.length} assertions; ${output}`);

/**
 * Invoke a visible conversation action using selectors supported by Wry.
 * @param driver Owned application driver
 * @param title Localized action title
 */
async function _conversationAction(driver: Awaited<ReturnType<typeof remote>>, title: string): Promise<void>
{
    await (await driver.$(`button[aria-label='${title}']`)).click();
}

/**
 * Open the native provider's permission choices through its supported slash command.
 * @param driver Owned application driver
 */
async function _codexPermissions(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await (await driver.$("[data-composer]")).setValue("/permissions");
    await (await driver.$("button[type=submit][aria-label=Send]")).click();
}

/**
 * Compare effective execution scope independently of model intent and account refresh timing.
 * @param driver Owned application driver
 */
async function _executionPolicy(driver: Awaited<ReturnType<typeof remote>>): Promise<string[]>
{
    const details = await driver.$("button[aria-label=Details]");
    await details.click();
    try
    {
        await (await driver.$(".conversation-details")).waitForDisplayed({ timeout: 5000 });
        return await driver.execute(() =>
        {
            const titles = [
                "Working directory",
                "File access",
                "Approval",
                "Reviewer",
                "Network",
                "Writable locations"
            ];
            return [...document.querySelectorAll(".conversation-context > div")]
                .filter(row => titles.includes(row.querySelector("dt")?.textContent?.trim() ?? ""))
                .map(row => row.textContent ?? "");
        });
    }
    finally
    {
        await details.click();
        await (await driver.$(".conversation-details")).waitForExist({ reverse: true, timeout: 5000 });
    }
}

async function _closeApplication(): Promise<void>
{
    // Failure cleanup may already have settled the owned process tree.
    if (child.exitCode !== null || child.signalCode !== null)
    {
        return;
    }
    if (
        ownsCodexSession
        && (child.exitCode === null && child.signalCode === null)
    )
    {
        // Unsettled or unobservable test work must not trigger a native modal
        // during cleanup. The shared supervisor still owns the entire tree.
        const native = await _state().catch(() => null);
        if (!native || native.acceptedWork)
        {
            await stopProcessTree(child, "SIGTERM");
            throw new Error(
                "Test work did not settle; terminated the owned process tree without requesting interactive quit."
            );
        }
    }
    let deadline: ReturnType<typeof setTimeout> | undefined;
    try
    {
        await child.control("close");
        await Promise.race([
            child.exited,
            new Promise<void>(resolve =>
            {
                deadline = setTimeout(resolve, 10000);
            })
        ]);
    }
    finally
    {
        clearTimeout(deadline);
        await stopProcessTree(child, "SIGTERM");
    }
    if (child.exitCode !== 0)
    {
        throw new Error(`E2E app exited with ${child.signalCode ?? child.exitCode}`);
    }
}

function _describeError(error: unknown): string
{
    if (error instanceof AggregateError)
    {
        return `${error.stack}\n${error.errors.map(_describeError).join("\n")}`;
    }
    return error instanceof Error ? error.stack ?? error.message : String(error);
}

async function _command(...args: string[]): Promise<string>
{
    if (!restoring)
    {
        cancellation.signal.throwIfAborted();
    }
    const process = Bun.spawn([executable, ...args], {
        stdin: "ignore",
        stdout: "pipe",
        stderr: "pipe",
        windowsHide: true,
        signal: restoring ? undefined : cancellation.signal,
        timeout: 15000
    });
    const [exitCode, stderr, stdout] = await Promise.all([
        process.exited,
        new Response(process.stderr).text(),
        new Response(process.stdout).text()
    ]);
    await appendFile(join(output, "native-input.log"), `${args.join(" ")}: ${exitCode}\n${stderr}`);
    if (exitCode !== 0)
    {
        throw new Error(`Native command failed (${args[0]}): ${stderr}`);
    }
    return stdout.trim();
}

/**
 * Restart only the owned application, preserving its isolated extension state.
 */
async function _restartCodex(): Promise<Awaited<ReturnType<typeof remote>>>
{
    if (!browser)
    {
        throw new Error("No owned browser session to restart");
    }
    await browser.deleteSession();
    browser = undefined;
    await _closeApplication();
    child = await OwnedProcess.spawn(
        await processRunner(),
        [executable, "restart", state, identity, String(port)],
        root,
        { ...process.env, NANIKA_E2E_CODEX: "1" },
        true,
        Bun.file(join(output, `restart-${Date.now()}.log`))
    );
    await _wait(async () =>
    {
        const native = await _state().catch(() => null);
        if (native?.pid !== child.pid || native.identity !== identity)
        {
            return false;
        }
        try
        {
            return (await fetch(`http://127.0.0.1:${port}/status`, {
                signal: AbortSignal.any([cancellation.signal, AbortSignal.timeout(2000)])
            })).ok;
        }
        catch
        {
            return false;
        }
    }, "restarted driver and native state readiness");
    await _activate();
    browser = await remote({
        hostname: "127.0.0.1",
        port,
        path: "/",
        logLevel: "warn",
        connectionRetryCount: 0,
        connectionRetryTimeout: 10000,
        capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true }
    });
    await browser.switchToWindow("launcher");
    const restarted = browser;
    const restartSearch = await restarted.$("input[aria-label='Search for apps and commands']");
    await restartSearch.waitForExist({ timeout: 15000 });
    await restartSearch.setValue("Chat");
    await (await restarted.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
        timeout: 15000
    });
    await _key("enter", async () =>
    {
        await (await restarted.$(".conversation h1")).waitForExist({ timeout: 30000 });
    });

    return restarted;
}

/**
 * Open the detected Codex provider in an isolated test instance.
 * @param driver Owned application driver
 */
async function _openCodex(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _activate();
    await (await driver.$("input[aria-label='Search for apps and commands']")).setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({ timeout: 15000 });
    await _key("enter", async () =>
    {
        await (await driver.$("input[aria-label='Search agents']")).waitForExist({ timeout: 30000 });
    });
    await driver.waitUntil(
        async () => (await (await driver.$("[role=option][aria-selected=true]")).getText()).includes("Codex"),
        { timeout: 30000 }
    );
    await _key("enter", async () =>
    {
        await (await driver.$("[data-composer]")).waitForEnabled({ timeout: 30000 });
    });
    await driver.waitUntil(
        async () => !(await (await driver.$(".conversation > header .scan-progress")).isExisting()),
        {
            timeout: 30000,
            timeoutMsg: "Connected draft still displays the connection loading indicator"
        }
    );
    await (await driver.$('.conversation-status-bar [role="combobox"]')).waitForEnabled({ timeout: 30000 });
}

/**
 * Exercise native quit confirmation with an accepted task and an unsent draft.
 * @param driver Owned application driver
 */
async function _verifyCodexQuit(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _openCodex(driver);
    const composer = await driver.$("[data-composer]");
    await composer.setValue(
        "Run exactly the harmless shell command `sleep 60` in the current directory. Do not read or modify files, access other directories, or use network tools. Wait for the command to finish."
    );
    // Draft editing is available during connection; submission is not admitted until ready.
    const send = await driver.$("button[type=submit][aria-label=Send]");
    await send.waitForEnabled({ timeout: 30000 });
    await send.click();
    await driver.waitUntil(async () =>
    {
        for (const label of await driver.$$("article[data-role=tool] .message-label"))
        {
            if ((await label.getText()).trim() === "Running")
            {
                return (await _state()).acceptedWork;
            }
        }
        return false;
    }, { timeout: 30000, timeoutMsg: "Quit acceptance requires an executing native command" });
    const draft = "Preserve this unsent draft after cancelling quit 中文";
    await composer.setValue(draft);
    const modalOpen = async () => await _command("quit-notification", "query") === "true";
    if (await modalOpen())
    {
        throw new Error("Unexpected native dialog before requesting quit");
    }
    quitDialogRequested = true;
    await _key("quit", async () => _wait(modalOpen, "native quit confirmation", 3000));
    if (await _command("quit-notification", "cancel") !== "true")
    {
        throw new Error("The native quit confirmation disappeared before cancellation");
    }
    await _wait(async () => !await modalOpen(), "quit cancellation", 3000);
    quitDialogRequested = false;
    await _activate();
    if (!(await _state()).acceptedWork || await driver.execute(readComposerText) !== draft)
    {
        throw new Error("Cancelling quit lost accepted work or the draft");
    }
    assertions.push("observed native quit confirmation; cancellation preserves accepted work and unsent draft");
    quitDialogRequested = true;
    await _key("quit", async () => _wait(modalOpen, "second native quit confirmation", 3000));
    if (await _command("quit-notification", "confirm") !== "true")
    {
        throw new Error("The native quit confirmation disappeared before confirmation");
    }
    {
        let timer: ReturnType<typeof setTimeout> | undefined;
        try
        {
            await Promise.race([
                child.exited,
                new Promise<never>((_, reject) =>
                {
                    timer = setTimeout(
                        () =>
                        {
                            reject(new Error("Confirmed quit did not settle the owned process tree"));
                        },
                        15000
                    );
                })
            ]);
        }
        finally
        {
            clearTimeout(timer);
        }
        if (child.exitCode !== 0)
        {
            throw new Error(`Confirmed quit exited with ${child.signalCode ?? child.exitCode}`);
        }
    }
    await _dismissQuitDialog();
    assertions.push(
        "confirmed native quit exits successfully and shared supervisor settles the entire owned process tree"
    );
}

/**
 * Close the exact system-hosted quit dialog before terminating its requesting test process.
 */
async function _dismissQuitDialog(): Promise<void>
{
    if (!quitDialogRequested)
    {
        return;
    }
    const previous = restoring;
    restoring = true;
    try
    {
        await _command("quit-notification", "cancel");
        const deadline = Date.now() + 3000;
        while (await _command("quit-notification", "query") === "true")
        {
            if (Date.now() >= deadline)
            {
                throw new Error("Native quit notification remained visible after cancellation");
            }
            await Bun.sleep(50);
        }
    }
    finally
    {
        restoring = previous;
    }
}

async function _verifyCodexOnboarding(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _activate();
    await (await driver.$("input[aria-label='Search for apps and commands']")).setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({ timeout: 15000 });
    await _key("enter", async () =>
    {
        await (await driver.$("input[aria-label='Search agents']")).waitForExist({ timeout: 30000 });
    });
    await driver.waitUntil(async () =>
    {
        const text = await (await driver.$("[role=option][aria-selected=true]")).getText();
        return text.includes("Codex") && /\d+\.\d+/.test(text);
    }, { timeout: 30000 });
    await _key("enter", async () =>
    {
        await (await driver.$(".setup-paths")).waitForExist({ timeout: 30000 });
    });
    await (await driver.$("button.setup-start")).click();
    await (await driver.$(".setup-paths")).waitForExist({ reverse: true, timeout: 30000 });
    await (await driver.$("[data-composer]")).waitForEnabled({ timeout: 30000 });
    await (await driver.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 30000 });
    await driver.saveScreenshot(join(output, "codex-onboarding-ready.png"));
    assertions.push("default working folder connects Codex without manual Settings configuration");
}

async function _pickerOpen(window = "settings"): Promise<boolean>
{
    return process.platform === "win32"
        ? await _command("picker", String(child.pid)) === "true"
        : (await _state()).windows[window]?.pickerOpen === true;
}

async function _state(): Promise<NativeState>
{
    return await Bun.file(join(state, "native-state.json")).json() as NativeState;
}

async function _window(label: string, visible: boolean, focused?: boolean): Promise<void>
{
    await _wait(async () =>
    {
        const window = (await _state()).windows[label];
        return window?.visible === visible && (focused === undefined || window.focused === focused);
    }, `${label} visible=${visible} focused=${focused}`);
}

async function _wait(predicate: () => Promise<boolean>, description: string, timeout = 15000): Promise<void>
{
    const deadline = Date.now() + timeout;
    while (true)
    {
        if (!restoring)
        {
            cancellation.signal.throwIfAborted();
        }
        if (child.exitCode !== null || child.signalCode !== null)
        {
            throw new Error(`App exited while waiting for ${description}`);
        }
        if (await predicate())
        {
            return;
        }
        if (Date.now() >= deadline)
        {
            throw new Error(`Timed out waiting for ${description}`);
        }
        await Bun.sleep(50);
    }
}

async function _key(key: string, observe: () => Promise<void>): Promise<void>
{
    if (!restoring)
    {
        cancellation.signal.throwIfAborted();
    }
    const ownedInput = [
        "codex-quit",
        "codex-editing",
        "codex-motion",
        "codex-hidden-motion",
        "codex-focus",
        "codex-reconnect",
        "codex-replace",
        "codex-signin",
        "markdown"
    ].includes(
        scenario
    );
    const target = ownedInput && key !== "launcher" ? [String(child.pid)] : [];
    const sender = Bun.spawn([executable, "key", key, ...target], {
        stdin: "pipe",
        stdout: "pipe",
        stderr: "pipe",
        windowsHide: true,
        // Finish posting key-up events even if the scenario is cancelled during a chord.
        timeout: 30000
    });
    const errors = new Response(sender.stderr).text();
    const problems: unknown[] = [];
    const lines = createInterface({ input: Readable.from(sender.stdout) });
    try
    {
        const first = await lines[Symbol.asyncIterator]().next();
        if (first.value !== "posted")
        {
            throw new Error(`Native key ${key} expected posted, received ${first.value ?? "EOF"}`);
        }
        await observe();
    }
    catch (error)
    {
        problems.push(error);
    }
    finally
    {
        lines.close();
        try
        {
            await sender.stdin.end();
        }
        catch (error)
        {
            problems.push(error);
        }
        const exitCode = await sender.exited;
        await appendFile(join(output, "native-input.log"), `key ${key}: ${exitCode}\n${await errors}`);
        if (exitCode !== 0)
        {
            problems.push(new Error(`Native key sender exited with ${exitCode}`));
        }
    }
    if (problems.length)
    {
        throw new AggregateError(problems, `Native key ${key} failed`);
    }
}

async function _activate(): Promise<void>
{
    if (scenario === "activation")
    {
        await _command("activate", state, identity, String(child.pid));
        await _window("launcher", true, true);
    }
    else
    {
        const launcher = (await _state()).windows.launcher;
        // The OS shortcut toggles an already-focused launcher. Activation helpers must
        // not hide the window between two scenarios that share the same instance.
        if (!launcher?.visible || !launcher.focused)
        {
            await _key("launcher", async () => _window("launcher", true, true));
        }
    }
    if (browser)
    {
        await _launcherReady();
    }
}

async function _launcherReady(): Promise<void>
{
    if (!browser)
    {
        throw new Error("WebDriver session is not ready");
    }
    const driver = browser;
    await driver.switchToWindow("launcher");
    await driver.waitUntil(
        async () => await driver.execute("return document.visibilityState === 'visible' && document.hasFocus()"),
        { timeout: 5000, timeoutMsg: "Launcher WebView did not regain visibility and focus" }
    );
}

async function _switchImeLanguage(locale: "en" | "zh-Hans"): Promise<void>
{
    if (!browser)
    {
        throw new Error("WebDriver session is not ready");
    }
    const driver = browser;
    await driver.execute(`
        const input = document.querySelector('.launcher input[role=combobox]');
        const composition = window.__nanikaE2eComposition;
        if (!composition.active || document.activeElement !== input || !document.hasFocus()) {
            throw new Error('Expected focused native composition before language save');
        }
        window.__nanikaE2eImeBaseline = {
            input, value: input.value, start: input.selectionStart, end: input.selectionEnd,
            direction: input.selectionDirection, starts: composition.starts, ends: composition.ends,
            updates: composition.updates
        };
    `);
    // The maintained driver's window switch selects a WebView without changing OS focus.
    // Invoke from Settings because the real command authorizes that window as its caller.
    await driver.switchToWindow("settings");
    await driver.execute(
        `
        const locale = arguments[0];
        window.__nanikaE2eLanguageSave = null;
        const done = result => { window.__nanikaE2eLanguageSave = result; };
        window.__TAURI_INTERNALS__.invoke('save_host_settings', {
            request: { key: 'language', value: locale }
        }).then(result => {
            done(!result.error && result.saved.language === locale && result.effective?.language === locale
                ? 'saved' : JSON.stringify(result));
        }, error => done(JSON.stringify(error)));
    `,
        locale
    );
    await _wait(
        async () => await driver.execute("return window.__nanikaE2eLanguageSave !== null"),
        "language save completion during native composition"
    );
    const result = await driver.execute<string, []>("return window.__nanikaE2eLanguageSave");
    if (result !== "saved")
    {
        throw new Error(`Language save during native composition failed: ${result}`);
    }
    await driver.switchToWindow("launcher");
    await _wait(
        async () => await driver.execute("return document.documentElement.lang") === locale,
        "language delivery during native composition"
    );
    await _window("launcher", true, true);
    await driver.execute(`
        const before = window.__nanikaE2eImeBaseline;
        const input = document.querySelector('.launcher input[role=combobox]');
        const composition = window.__nanikaE2eComposition;
        if (input !== before.input || document.activeElement !== input || !document.hasFocus()
            || input.value !== before.value || input.selectionStart !== before.start
            || input.selectionEnd !== before.end || input.selectionDirection !== before.direction
            || !composition.active || composition.starts !== before.starts
            || composition.ends !== before.ends || composition.updates !== before.updates) {
            throw new Error('Language save interrupted native composition or replaced its input state');
        }
    `);
    assertions.push(
        `real language save to ${locale} preserves native composition, input identity, focus and selection`
    );
}

async function _selectLanguage(preference: "en" | "system" | "zh-Hans", locale: "en" | "zh-Hans"): Promise<void>
{
    if (!browser)
    {
        throw new Error("WebDriver session is not ready");
    }
    const driver = browser;
    // Driver click focuses the control; native keys exercise the actual Select contract.
    await (await driver.$('[role=combobox][aria-label="Language"], [role=combobox][aria-label="语言"]')).click();
    const highlighted = () => driver.$("[role=option][data-highlighted]");
    await _key("enter", async () =>
    {
        await (await highlighted()).waitForExist({ timeout: 5000 });
    });
    const options = ["system", "en", "zh-Hans"];
    let current = options.indexOf(await (await highlighted()).getAttribute("data-value") ?? "");
    const target = options.indexOf(preference);
    if (current < 0)
    {
        throw new Error("Language selector has no recognized highlighted option");
    }
    while (current !== target)
    {
        const direction = current < target ? "down" : "up";
        current += current < target ? 1 : -1;
        const expected = options[current];
        await _key(direction, async () =>
        {
            await _wait(
                async () => await (await highlighted()).getAttribute("data-value") === expected,
                "language option"
            );
        });
    }
    await driver.execute(`
        const trigger = document.querySelector('[role=combobox][aria-label="Language"], [role=combobox][aria-label="语言"]');
        const measure = () => { const {x,y,width,height} = trigger.getBoundingClientRect(); return {x,y,width,height}; };
        const layout = window.__nanikaLanguageLayout = { trigger, initial: measure(), frames: [], done: false };
        const started = performance.now();
        const sample = () => {
            layout.frames.push(measure());
            if (performance.now() - started < 700) requestAnimationFrame(sample);
            else layout.done = true;
        };
        requestAnimationFrame(sample);
    `);
    await _key("enter", async () =>
    {
        await _wait(
            async () =>
                (await Bun.file(join(state, "data/config/nanika.jsonc")).text())
                    .match(/"language"\s*:\s*"([^"]+)"/u)?.[1] === preference,
            "persisted language preference"
        );
    });
    await _wait(
        async () => await driver.execute("return document.documentElement.lang") === locale,
        "Settings language delivery"
    );
    await _wait(
        async () => await driver.execute("return window.__nanikaLanguageLayout.done"),
        "language layout sampling"
    );
    await driver.execute(`
        const layout = window.__nanikaLanguageLayout;
        if (!layout.trigger.isConnected || document.activeElement !== layout.trigger) throw new Error('Language replaced the native select or its focus');
        for (const frame of layout.frames) {
            for (const key of ['x','y','width','height']) {
                if (Math.abs(frame[key] - layout.initial[key]) > 0.5) throw new Error('Native language trigger shifted: ' + JSON.stringify({initial:layout.initial, frame}));
            }
        }
        delete window.__nanikaLanguageLayout;
    `);
    await _wait(
        async () =>
        {
            const native = await _state();
            return native.windows.settings?.title === (locale === "en" ? "Nanika Settings" : "Nanika 设置")
                && native.trayLabels[0] === (locale === "en" ? "Open Nanika" : "打开 Nanika")
                && native.trayLabels[1] === (locale === "en" ? "Quit" : "退出");
        },
        "localized native Settings title and tray labels"
    );
}

async function _verifyApplicationReveal(): Promise<void>
{
    const driver = browser;
    if (!driver)
    {
        throw new Error("Application driver is unavailable");
    }
    const macos = process.platform === "darwin";
    const query = macos ? "Nanika NetEaseMusic" : "Nanika Reveal";
    const file = macos ? "Nanika Music.app" : "Nanika Reveal.exe";
    const fixture = await FileRevealFixture.open(join(state, "applications", file));
    fileReveal = fixture;
    await _key("launcher", async () => _window("launcher", true, true));
    await _launcherReady();
    const search = await driver.$(".launcher input[role=combobox]");
    await search.setValue(query);
    await (await driver.$(`[role=option][aria-selected=true] .title[title='${query}']`))
        .waitForExist({ timeout: 15000 });
    await driver.execute(`
        document.querySelector('[role=option][aria-selected=true]').dispatchEvent(
            new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 80, clientY: 110 })
        );
    `);
    const menu = await driver.$("[role=menu]");
    await menu.waitForDisplayed({ timeout: 5000 });
    await driver.waitUntil(async () =>
        await driver.execute(`
        return getComputedStyle(document.querySelector('[role=menu]')).opacity === '1';
    `) === true, { timeout: 5000 });
    const hints = await menu.$(".shortcut-keys");
    const keys = await hints.$$("kbd");
    // Enter is rendered as an SVG keycap, so getText() cannot observe its glyph.
    if (
        keys.length !== 2 || (await hints.$(".key-label").getText()) !== (macos ? "⌘" : "Ctrl")
        || !await hints.$("kbd:last-child svg").isExisting()
    )
    {
        throw new Error(
            "Application menu did not render its declared reveal shortcut"
        );
    }
    await _key("escape", async () =>
    {
        await menu.waitForExist({ reverse: true, timeout: 5000 });
    });
    try
    {
        await _key("primary-enter", async () => _window("launcher", false));
        await _wait(async () => fixture.selected(), "file manager selection of the fixture application");
        await driver.execute(`
            if (!window.__nanikaE2eInput.some(event => event.type === 'keydown'
                    && event.key === 'Enter' && event.${macos ? "meta" : "control"} && event.trusted)) {
                throw new Error('Reveal did not receive a trusted primary+Enter event');
            }
        `);
    }
    finally
    {
        await fixture.close();
        fileReveal = undefined;
    }
    assertions.push("native primary+Enter reveals the fixture application; owned file manager windows closed");
    await _key("launcher", async () => _window("launcher", true, true));
    await _launcherReady();
    if (await search.getValue() !== query)
    {
        throw new Error("Reveal shortcut discarded the search query");
    }
    assertions.push("OS shortcut restores the retained query after application reveal");
    const secondReveal = await FileRevealFixture.open(join(state, "applications", file));
    fileReveal = secondReveal;
    try
    {
        await driver.execute(`
            document.querySelector('[role=option][aria-selected=true]').dispatchEvent(
                new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 80, clientY: 110 })
            );
        `);
        const revealItem = await driver.$(
            `[role=menuitem] .action-label[title="${macos ? "Show in Finder" : "Open file location"}"]`
        );
        await revealItem.waitForDisplayed({ timeout: 5000 });
        await revealItem.click();
        await _window("launcher", false);
        await _wait(async () => secondReveal.selected(), "context-menu file reveal");
        await _key("launcher", async () => _window("launcher", true, true));
        await _launcherReady();
        // Let queued WebView publications drain before asserting restoration is stable.
        await driver.execute("return new Promise(resolve => setTimeout(resolve, 1000));");
        await _window("launcher", true, true);
        if (await search.getValue() !== query)
        {
            throw new Error("Context-menu reveal discarded the retained query");
        }
    }
    finally
    {
        await secondReveal.close();
        fileReveal = undefined;
    }
    assertions.push("context-menu reveal restores on the first OS shortcut and stays visible");
    await _key("settings", async () => _window("settings", true, true));
    await driver.switchToWindow("settings");
}

async function _verifyApplicationNames(): Promise<void>
{
    const driver = browser;
    if (!driver)
    {
        throw new Error("Application driver is unavailable");
    }
    await _key("launcher", async () => _window("launcher", true, true));
    await _launcherReady();
    const search = await driver.$(".launcher input[role=combobox]");
    await driver.execute(`
        window.__nanikaApplicationNameBaseline = {
            input: document.querySelector('.launcher input[role=combobox]'),
            selected: document.querySelector('[role=option][aria-selected=true]')
        };
    `);
    await _key("settings", async () => _window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage("zh-Hans", "zh-Hans");
    await driver.switchToWindow("launcher");
    await (await driver.$("[role=option] .title[title='Nanika 网易云音乐']"))
        .waitForExist({ timeout: 15000 });
    await driver.execute(`
        const before = window.__nanikaApplicationNameBaseline;
        if (document.querySelector('.launcher input[role=combobox]') !== before.input
            || before.input.value !== 'Nanika NetEaseMusic'
            || document.querySelector('[role=option][aria-selected=true]') !== before.selected) {
            throw new Error('Native application translation replaced query, input or selection');
        }
    `);
    await _key("launcher", async () => _window("launcher", true, true));
    await _launcherReady();
    for (const query of ["网易", "音乐", "wy", "yy", "netease", "music", "ミュージック"])
    {
        await search.setValue(query);
        await (await driver.$("[role=option] .title[title='Nanika 网易云音乐']"))
            .waitForExist({ timeout: 15000 });
    }
    for (
        const [query, title] of [
            ["網易", "Nanika 網易雲音樂"],
            ["traditional", "Nanika 網易雲音樂"],
            ["undetermined", "Nanika 網易雲音樂"],
            ["american", "Nanika 網易雲音樂"],
            ["音楽箱", "Nanika 音楽箱"]
        ] as const
    )
    {
        await search.setValue(query);
        await (await driver.$(`.collection-title=${title}`))
            .waitForExist({ timeout: 15000 });
    }
    await search.setValue("Nanika");
    await _key("settings", async () => _window("settings", true, true));
    await driver.switchToWindow("settings");
    await _selectLanguage("en", "en");
    await driver.switchToWindow("launcher");
    await (await driver.$("[role=option] .title[title='Nanika Traditional Music']"))
        .waitForExist({ timeout: 15000 });
    await (await driver.$("[role=option] .title[title='Nanika 音楽箱']"))
        .waitForExist({ timeout: 15000 });
    await (await driver.$("[role=option] .title[title='Nanika NetEaseMusic']"))
        .waitForExist({ timeout: 15000 });
    assertions.push(
        "English cold-start native App names switch to Chinese without replacing input or selection; all source names remain searchable; Traditional Chinese and Japanese-only entries remain visible; empty defaults survive discovery and unknown languages never outrank English"
    );
    await driver.switchToWindow("settings");
}

/**
 * Verify native composer editing, composition and explicit submission.
 * @param driver Owned application driver
 */
async function _verifyCodexEditing(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _openCodex(driver);
    const composer = await driver.$("[data-composer]");
    const draft = Array.from({ length: 32 }, (_, index) => `Draft line ${index} 中文`).join("\n");
    clipboard = new NativeFixture([executable, "clipboard", draft], "clipboard");
    await clipboard.expect("seeded", cancellation.signal);
    await composer.click();
    await _key("paste", async () =>
    {
        await _wait(async () => await driver.execute(readComposerText) === draft, "native multiline paste");
    });
    await _key("primary-enter", async () =>
    {
        await _wait(
            async () => await driver.execute(readComposerText) === `${draft}\n`,
            "native modified Enter newline"
        );
    });
    await driver.waitUntil(async () =>
        await driver.execute(() =>
        {
            const viewport = document.querySelector<HTMLElement>(".composer-scroll .scroll-viewport");
            return !!viewport && viewport.scrollHeight > viewport.clientHeight && viewport.clientHeight <= 162
                && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop < 30;
        }), { timeout: 5000, timeoutMsg: "Native caret did not follow the bounded long draft" });
    if ((await _state()).acceptedWork)
    {
        throw new Error("Native modified Enter submitted a draft");
    }
    await driver.saveScreenshot(join(output, "codex-native-long-draft.png"));
    await _key("select-all", async () =>
    {});
    await _key("backspace", async () =>
    {
        await _wait(async () => await driver.execute(readComposerText) === "", "native selected draft deletion");
    });
    await driver.waitUntil(async () =>
        await driver.execute(() =>
        {
            const input = document.querySelector<HTMLElement>("[data-composer]");
            return !!input && input.clientHeight < 70 && document.activeElement === input;
        }), { timeout: 5000 });
    assertions.push(
        "native paste, modified Enter newline, caret following, selection and deletion preserve a bounded focused composer without submitting"
    );
    await driver.execute(`
        window.__nanikaE2eComposition = { active: false, starts: 0, ends: 0, committed: '' };
        for (const type of ['compositionstart', 'compositionend']) {
            window.addEventListener(type, event => {
                if (!event.isTrusted) return;
                const state = window.__nanikaE2eComposition;
                if (type === 'compositionstart') { state.active = true; state.starts++; }
                else { state.active = false; state.ends++; state.committed = event.data; }
            }, true);
        }
    `);
    ime = new NativeFixture([executable, "ime", String(child.pid)], "input source");
    await ime.expect("selected", cancellation.signal);
    await _key("n", async () =>
    {
        await _wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.active"),
            "native composer composition"
        );
    });
    await _key("i", async () =>
    {});
    await _key("enter", async () =>
    {
        await _wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 1"),
            "native composer IME commit"
        );
    });
    const committed = await driver.execute<string, []>("return window.__nanikaE2eComposition.committed");
    if (!committed || !(await driver.execute(readComposerText)).includes(committed) || (await _state()).acceptedWork)
    {
        throw new Error("Native IME commit lost text or submitted a message");
    }
    await ime.close();
    ime = undefined;
    assertions.push("trusted native IME Enter commits text without sending; original input source restored");
    await composer.setValue("Reply exactly NANIKA_NATIVE_KEYBOARD_OK. Do not use tools.");
    await (await driver.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
    await composer.click();
    await _key("enter", async () =>
    {
        await _wait(async () => await driver.execute(readComposerText) === "", "native Enter admission", 15000);
    });
    await driver.waitUntil(async () =>
    {
        const replies = await driver.$$("article[data-role=assistant]");
        for (const reply of replies)
        {
            if ((await reply.getText()).includes("NANIKA_NATIVE_KEYBOARD_OK") && !(await _state()).acceptedWork)
            {
                return true;
            }
        }
        return false;
    }, { timeout: 60000, timeoutMsg: "Native Enter reply did not complete" });
    if ((await driver.$$("article[data-role=user]")).length !== 1)
    {
        throw new Error("Editing or Enter admitted duplicate messages");
    }
    await clipboard.close();
    clipboard = undefined;
    assertions.push("native Enter submits exactly one real Codex turn; clipboard restored");
}

/**
 * Interrupt real native expansion through the rendered Back control before it finishes.
 * @param driver Owned application driver
 */
async function _verifyChatMotion(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _activate();
    for (let attempt = 0; attempt < 3; attempt++)
    {
        const search = await driver.$("input[aria-label='Search for apps and commands']");
        await search.waitForExist({ timeout: 10000 });
        await search.setValue("Chat");
        await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
            timeout: 15000
        });
        await driver.execute(`
            if (matchMedia('(prefers-reduced-motion: reduce)').matches) throw new Error('Motion interruption requires normal system motion');
            const state = window.__nanikaMotion = { initial: innerWidth, initialHeight: innerHeight, samples: [], reversedAt: null, done: false };
            const start = performance.now();
            const sample = () => {
                const time = performance.now() - start;
                state.samples.push({time, width: innerWidth, height: innerHeight});
                const back = document.querySelector('button[aria-label="Back to previous view"]');
                if (state.reversedAt === null && innerWidth > state.initial + 10 && back && !back.disabled) {
                    state.reversedAt = {time, width: innerWidth, height: innerHeight};
                    back.click();
                }
                if (time < 1500) requestAnimationFrame(sample);
                else state.done = true;
            };
            sample();
        `);
        await _key("enter", async () =>
        {
            await driver.waitUntil(async () => await driver.execute<boolean, []>("return window.__nanikaMotion.done"), {
                timeout: 5000
            });
        });
        const evidence = await driver.execute<{
            initial: number;
            initialHeight: number;
            reversedAt: { height: number; time: number; width: number; } | null;
            samples: Array<{ height: number; time: number; width: number; }>;
        }, []>("return window.__nanikaMotion");
        await Bun.write(join(output, `codex-window-interruption-${attempt}.json`), JSON.stringify(evidence, null, 2));
        const last = evidence.samples.at(-1);
        const reversedAt = evidence.reversedAt;
        if (!last || !reversedAt)
        {
            throw new Error("Native interruption did not produce frame evidence");
        }
        if (
            reversedAt.width >= 960
            || last.width !== evidence.initial || last.height !== evidence.initialHeight
        )
        {
            throw new Error("Native expansion did not reverse before completion and settle to its original frame");
        }
        const tail = evidence.samples.filter(sample => sample.time >= reversedAt.time + 350);
        if (tail.length < 2 || tail.some(sample => sample.width !== last.width || sample.height !== last.height))
        {
            throw new Error("A superseded native transition changed the settled compact frame");
        }
        await (await driver.$("input[aria-label='Search for apps and commands']")).waitForExist({ timeout: 5000 });
    }
    assertions.push(
        "three native window expansions reverse through Back before completion and settle without stale-frame changes; DOM navigation, not native shortcut timing"
    );
}

/**
 * Exercise idle executable replacement through Settings and explicit native recovery.
 * @param driver Owned application driver
 */
async function _verifyCodexReconnect(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _openCodex(driver);
    const composer = () => driver.$("[data-composer]");
    await (await composer()).setValue("Reply exactly NANIKA_RECONNECT_ORIGINAL. Do not use tools.");
    const send = () => driver.$("button[type=submit][aria-label=Send]");
    await (await send()).waitForEnabled({ timeout: 30000 });
    await (await send()).click();
    await driver.waitUntil(
        async () =>
            (await (await driver.$(".conversation")).getText()).includes("NANIKA_RECONNECT_ORIGINAL")
            && !(await _state()).acceptedWork
            && (await driver.$$("article[data-role=assistant]")).length > 0,
        { timeout: 60000 }
    );
    const draft = "Unsent reconnect draft 中文";
    await (await composer()).setValue(draft);
    await _key("settings", async () => _window("settings", true, true));
    await driver.switchToWindow("settings");
    const sections = await driver.$$("nav[aria-label='Settings sections'] button");
    const chat = await sections.find(async item => (await item.getText()).trim() === "Chat");
    if (!chat)
    {
        throw new Error("Settings has no Chat section");
    }
    await chat.click();
    const executableField = () => driver.$('[id="setting-chat.codex.executable"]');
    await (await executableField()).waitForExist({ timeout: 10000 });
    const original = await (await executableField()).getValue();
    const invalid = join(state, "missing-codex-executable");
    const replacement = join(state, "codex-replacement");
    const replacing = scenario === "codex-replace";
    if (replacing)
    {
        const installed = Bun.which("codex");
        if (!installed)
        {
            throw new Error("Valid replacement requires an installed Codex executable");
        }
        await copyFile(await realpath(installed), replacement);
        await chmod(replacement, 0o755);
        await Bun.write(
            join(output, "replacement-source.json"),
            JSON.stringify({ source: await realpath(installed), replacement })
        );
    }
    const values = [replacing ? replacement : invalid, original];
    for (const value of values)
    {
        await driver.switchToWindow("settings");
        await (await executableField()).setValue(value);
        await (await driver.$("input[aria-label='Search settings']")).click();
        await _wait(
            async () =>
            {
                const file = Bun.file(join(state, "data/config/extensions/com.nanika.chat/settings.jsonc"));
                if (!await file.exists())
                {
                    return false;
                }
                const saved = await file.json() as { values: Record<string, unknown>; };
                return saved.values["chat.codex.executable"] === value;
            },
            "idle executable configuration save",
            15000
        );
        await _activate();
        if (value === invalid)
        {
            await _conversationAction(driver, "Reconnect conversation");
            await (await driver.$(".conversation article[data-role=system][data-severity=error]")).waitForExist({
                timeout: 30000
            });
            if (!await (await send()).isEnabled())
            {
                throw new Error("Unavailable executable disabled subsequent explicit input");
            }
        }
        else
        {
            if (replacing)
            {
                await _conversationAction(driver, "Reconnect conversation");
                // The fixture already has an explicit project directory. A different
                // executable creates a new conversation there instead of importing its locator.
            }
            try
            {
                if (replacing)
                {
                    await driver.waitUntil(async () =>
                        (await driver.$$("article[data-role=user]")).length === 0
                        && await driver.execute(readComposerText) === ""
                        && !(await _state()).acceptedWork, { timeout: 30000 });
                }
                else
                {
                    await (await send()).waitForEnabled({ timeout: 30000 });
                }
            }
            catch (error)
            {
                await Bun.write(join(output, "replacement-failure.html"), await driver.getPageSource());
                throw error;
            }
        }
        if (
            await driver.execute(readComposerText) !== (replacing ? "" : draft)
            || (!replacing
                && !(await (await driver.$(".conversation")).getText()).includes("NANIKA_RECONNECT_ORIGINAL"))
            || (await driver.$$("article[data-role=user]")).length !== (replacing ? 0 : 1)
            || (await _state()).acceptedWork
        )
        {
            throw new Error("Executable replacement lost conversation/draft or automatically submitted work");
        }
        if (value === values[0])
        {
            await _key("settings", async () => _window("settings", true, true));
        }
    }
    assertions.push(
        replacing
            ? "different executable identities start a fresh conversation in the configured folder without importing prior turns or automatically sending the prior draft"
            : "idle invalid executable reconnect fails explicitly; restoring the original configuration retains transcript/draft without automatic resend"
    );
    await (await composer()).setValue("Reply exactly NANIKA_RECONNECT_CONTINUED. Do not use tools.");
    await (await send()).waitForEnabled({ timeout: 30000 });
    await (await send()).click();
    await driver.waitUntil(
        async () =>
            (await (await driver.$(".conversation")).getText()).includes("NANIKA_RECONNECT_CONTINUED")
            && !(await _state()).acceptedWork
            && (await driver.$$("article[data-role=assistant]")).length === (replacing ? 1 : 2),
        { timeout: 60000 }
    );
    if ((await driver.$$("article[data-role=user]")).length !== (replacing ? 1 : 2))
    {
        throw new Error("Recovered session duplicated submissions");
    }
    assertions.push("explicit next prompt succeeds after executable recovery without duplicating prior turns");
}

/**
 * Verify installed CLI authentication admission with an isolated empty credential store.
 * @param driver Owned native application driver
 */
async function _verifyCodexSignIn(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _openCodex(driver);
    const composer = () => driver.$("[data-composer]");
    const send = () => driver.$("button[type=submit][aria-label=Send]");
    const errors: string[] = [];
    for (let attempt = 1; attempt <= 2; attempt++)
    {
        await (await composer()).setValue(`Signed-out attempt ${attempt}: reply briefly. Do not use tools.`);
        if (!await (await send()).isEnabled())
        {
            throw new Error("Login state or the previous CLI error disabled submission");
        }
        await (await composer()).click();
        await _key("enter", async () =>
        {
            await driver.waitUntil(async () => (await driver.$$("article[data-role=user]")).length === attempt, {
                timeout: 15000
            });
        });
        await driver.waitUntil(async () =>
        {
            const alerts = await driver.$$("article[data-role=system]");
            const alert = alerts[attempt - 1];
            if (!alert)
            {
                return false;
            }
            return (await alert.getText()).includes("401") && !(await _state()).acceptedWork;
        }, { timeout: 90000, timeoutMsg: "Signed-out CLI did not return a visible error" });
        const messages = await driver.$$("article[data-role=system]");
        const message = messages[attempt - 1];
        if (!message)
        {
            throw new Error("CLI error message disappeared after publication");
        }
        errors.push(await message.getText());
    }
    if (
        (await (await driver.$(".conversation footer")).getText()).includes("401 Unauthorized")
        || await (await driver.$(".composer-status")).isExisting()
    )
    {
        throw new Error("Composer contains error/status text instead of only input controls");
    }
    if ((await driver.$$("article[data-role=system]")).length !== 2)
    {
        throw new Error("Repeated CLI failures must remain separate messages in the conversation");
    }
    await (await composer()).setValue("Still editable after CLI rejection 中文");
    if (!await (await send()).isEnabled())
    {
        throw new Error("Repeated CLI errors disabled Send");
    }
    await Bun.write(join(output, "signed-out-errors.json"), JSON.stringify(errors, null, 2));
    await driver.saveScreenshot(join(output, "codex-signin.png"));
    assertions.push(
        "An isolated signed-out CLI accepts both GUI submissions and returns errors inside the conversation stream"
    );
    assertions.push("Repeated CLI errors leave input editable and nonempty Send enabled");
}

/**
 * Hide during native expansion, then restore through the configured OS shortcut.
 * @param driver Owned native application driver
 */
async function _verifyCodexHiddenMotion(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _activate();
    const search = await driver.$("input[aria-label='Search for apps and commands']");
    await search.setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({ timeout: 15000 });
    await driver.execute(`
        if (matchMedia('(prefers-reduced-motion: reduce)').matches) throw new Error('Hidden interruption requires normal system motion');
        window.__hiddenMotion = { initial: innerWidth, samples: [], hidden: null };
        const sample = () => {
            const state = window.__hiddenMotion;
            state.samples.push({ time: performance.now(), width: innerWidth, height: innerHeight });
            if (state.hidden === null) requestAnimationFrame(sample);
        };
        document.addEventListener('visibilitychange', () => {
            if (document.visibilityState === 'hidden') window.__hiddenMotion.hidden = performance.now();
        }, { once: true });
        requestAnimationFrame(sample);
    `);
    await _key("enter", async () =>
    {
        await driver.waitUntil(async () =>
            await driver.execute<boolean, []>(
                "return innerWidth > window.__hiddenMotion.initial && innerWidth < 960"
            ), { timeout: 10000, interval: 10, timeoutMsg: "Did not observe native expansion before hiding" });
    });
    await _key("launcher", async () => _window("launcher", false));
    await driver.waitUntil(async () =>
        await driver.execute<boolean, []>(
            "return document.visibilityState === 'hidden' && innerWidth === 960 && innerHeight === 720"
        ), { timeout: 10000, timeoutMsg: "Hidden native transition did not settle" });
    const hidden = await driver.execute("return window.__hiddenMotion");
    await _activate();
    await driver.execute(`
        window.__restoredMotion = { samples: [], done: false };
        const start = performance.now();
        const sample = () => {
            const state = window.__restoredMotion;
            state.samples.push({ width: innerWidth, height: innerHeight, focused: document.hasFocus() });
            if (performance.now() - start < 400) requestAnimationFrame(sample);
            else state.done = true;
        };
        sample();
    `);
    await driver.waitUntil(async () =>
        await driver.execute<boolean, []>(
            "return window.__restoredMotion.done"
        ), { timeout: 5000 });
    const restored = await driver.execute<Array<{ focused: boolean; height: number; width: number; }>, []>(
        "return window.__restoredMotion.samples"
    );
    if (!restored.length || restored.some(frame => frame.width !== 960 || frame.height !== 720 || !frame.focused))
    {
        throw new Error("Restored window applied stale geometry or lost focus");
    }
    await Bun.write(join(output, "hidden-transition.json"), JSON.stringify({ hidden, restored }, null, 2));
    assertions.push(
        "native expansion settles while hidden; OS shortcut restores a focused expanded window without stale geometry"
    );
}

/**
 * Restore a draft through native hide/show without clicking the composer to repair focus.
 * @param driver Owned application driver
 */
async function _verifyCodexFocus(driver: Awaited<ReturnType<typeof remote>>): Promise<void>
{
    await _openCodex(driver);
    const draft = "Unsent draft 中文";
    await (await driver.$("[data-composer]")).setValue(draft);
    await (await driver.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
    for (let cycle = 0; cycle < 3; cycle++)
    {
        await _key("launcher", async () => _window("launcher", false));
        await _activate();
        await driver.waitUntil(async () =>
            await driver.execute(() =>
            {
                const input = document.querySelector("[data-composer]");
                return !!input && document.activeElement === input && document.hasFocus();
            }), { timeout: 5000, timeoutMsg: "Restored Chat did not automatically focus the composer" });
        await _key("primary-enter", async () =>
        {
            await _wait(async () =>
            {
                const value = await driver.execute(readComposerText);
                return value === draft + "\n".repeat(cycle + 1);
            }, "restored composer native primary-Enter");
        });
        if ((await _state()).acceptedWork || (await driver.$$("article[data-role=user]")).length)
        {
            throw new Error("Restoring a draft or pressing primary-Enter submitted a prompt");
        }
    }
    await driver.saveScreenshot(join(output, "codex-focus-restoration.png"));
    assertions.push(
        "three OS shortcut hide/show cycles preserve the draft, automatically focus the composer and accept native primary-Enter without submitting"
    );
}
