import { realpath } from "node:fs/promises";
import { join } from "node:path";

import { openCodex } from "./codex-helpers.ts";
import { readComposerText } from "../../../../apps/desktop/frontend/verification/composer-text.ts";

import type { SettingsSnapshot } from "../../../../apps/desktop/frontend/src/generated/SettingsSnapshot.ts";
import type { E2eDriver, E2eSession } from "../E2eSession.ts";

/**
 * Verify default workspace onboarding connects Codex cleanly without manual Settings changes.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexOnboardingScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
    await (await driver.$("input[aria-label='Search for apps and commands']")).setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({ timeout: 15000 });
    await session.key("enter", async () =>
    {
        await (await driver.$("input[aria-label='Search agents']")).waitForExist({ timeout: 30000 });
    });
    await driver.waitUntil(async () =>
    {
        const text = await (await driver.$("[role=option][aria-selected=true]")).getText();
        return text.includes("Codex") && /\d+\.\d+/.test(text);
    }, { timeout: 30000 });
    await session.key("enter", async () =>
    {
        await (await driver.$(".setup-paths")).waitForExist({ timeout: 30000 });
    });
    await (await driver.$("button.setup-start")).click();
    await (await driver.$(".setup-paths")).waitForExist({ reverse: true, timeout: 30000 });
    await (await driver.$("[data-composer]")).waitForEnabled({ timeout: 30000 });
    await (await driver.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 30000 });
    await driver.saveScreenshot(join(session.output, "codex-onboarding-ready.png"));
    session.assertions.push("default working folder connects Codex without manual Settings configuration");
}

/**
 * Verify draft non-persistence before submission, real Codex Enter send, active steering,
 * restart resume, question outline jump, and history filtering.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexSendScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
    await (await driver.$("button[aria-label='New conversation']")).waitForEnabled({ timeout: 30000 });
    await (await driver.$("[data-composer]")).setValue("Unsent draft");
    await (await driver.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
    const restarted = await _restartCodex(session);
    await (await restarted.$("button[aria-label='New conversation']")).waitForEnabled({ timeout: 30000 });
    const emptyText = await (await restarted.$(".conversation")).getText();
    if (emptyText.includes("no rollout found") || (await restarted.$$("article[data-role=user]")).length !== 0)
    {
        throw new Error("An unsent draft was restored as a native conversation");
    }
    session.assertions.push("Opening and restarting an unsent draft does not create or restore a native thread");
    const composer = await restarted.$("[data-composer]");
    await composer.setValue("Reply exactly NANIKA_SEND_OK. Do not use tools.");
    await Bun.write(
        join(session.output, "send-state.json"),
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
    await session.key("enter", async () =>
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
    session.assertions.push("Real Codex accepts native Enter submission and replies through the product composer");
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
    session.assertions.push("Explicit New opens a draft and the next message creates a separate CLI conversation");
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
    await session.key("enter", async () =>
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
    await session.wait(async () => !(await session.state()).acceptedWork, "completed CLI work", 30000);
    session.assertions.push(
        "Native Enter submits additional input during an active CLI tool and receives the steered reply"
    );
    await restarted.saveScreenshot(join(session.output, "codex-send.png"));
    const resumed = await _restartCodex(session);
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
    await session.wait(async () => !(await session.state()).acceptedWork, "resumed CLI work", 30000);
    session.assertions.push("A CLI-confirmed conversation restores after process restart and accepts the next message");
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
    session.assertions.push(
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
    await session.key("escape", async () =>
    {
        await (await resumed.$("[data-composer]")).waitForExist({ timeout: 10000 });
    });
    session.assertions.push("Independent history inventory returns sessions and search filters without a loading scan");
    await resumed.saveScreenshot(join(session.output, "codex-restored.png"));
}

/**
 * Run the full flagship Codex E2E scenario: model/policy selection, real tool execution,
 * visible stream geometry stability, rename/history persistence, restart recovery, Stop, and permissions.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
    const search = await driver.$("input[aria-label='Search for apps and commands']");
    await search.setValue("Chat");
    await (await driver.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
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
    await session.key("enter", async () =>
    {
        await (await driver.$(session.resumeDirectory ? ".conversation h1" : "input[aria-label='Search agents']"))
            .waitForExist({ timeout: 30000 });
    });
    await driver.waitUntil(async () => await driver.execute("return window.__nanikaResizeSampleComplete"), {
        timeout: 5000,
        timeoutMsg: "Native window frame sample did not finish"
    });
    const resizeEvidence = await driver.execute(`return window.__nanikaFinishResizeSample()`);
    await Bun.write(join(session.output, "codex-window-transition.json"), JSON.stringify(resizeEvidence, null, 2));
    if (!session.resumeDirectory)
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
        await driver.saveScreenshot(join(session.output, "codex-providers.png"));
        await session.key("enter", async () =>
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
    const workspace = join(session.stateDir, "codex-workspace");
    if (!session.resumeDirectory)
    {
        await (await driver.$("button[role=combobox][aria-label=Model]")).waitForEnabled({ timeout: 30000 });
        const policyBeforeModel = await _executionPolicy(driver);
        const retainedDraft = "Keep this unsent draft while choosing a model 中文";
        await composer.setValue(retainedDraft);
        await (await driver.$("button[role=combobox][aria-label=Model]")).click();
        // The Wry driver's DOM click focuses this trigger, but Bits Select
        // opens on pointerdown. Exercise its actual native keyboard contract.
        await session.key("enter", async () =>
        {
            await (await driver.$("[role=listbox]")).waitForExist({ timeout: 15000 });
        });
        await session.key("down", async () =>
        {
            await driver.waitUntil(async () =>
            {
                const option = await driver.$("[role=option][data-highlighted]");
                return await option.isExisting() && await option.getAttribute("aria-selected") !== "true";
            }, { timeout: 5000, timeoutMsg: "Native model catalog has no alternate keyboard selection" });
        });
        const selectedModel = (await (await driver.$("[role=option][data-highlighted]")).getText()).trim();
        await session.key("enter", async () =>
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
        await driver.saveScreenshot(join(session.output, "codex-model-pending.png"));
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
                await session.key(current ? "escape" : "enter", async () =>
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
        await session.window("launcher", false);
        // Presentation remains hidden while the native provider completes its own accepted turn.
        await new Promise<void>(resolve =>
        {
            setTimeout(resolve, 5000);
        });
        await session.activate();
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
        session.assertions.push(
            "native model selection retains the draft and policy until the first actual turn confirms it"
        );
        await composer.setValue(
            "Work only in the current directory. Read fixture.txt and append the exact line NANIKA_EDIT_OK, preserving its original content. Run the harmless shell command `pwd > command-cwd.txt`. Finally reply with the original first line followed by a space and NANIKA_UI_TOOLS_OK. Do not access other directories or use network tools."
        );
        await sendButton.click();
        await driver.execute("return window.__TAURI_INTERNALS__.invoke('dismiss_launcher')");
        await session.window("launcher", false);
        await session.wait(
            async () =>
            {
                const command = Bun.file(join(workspace, "command-cwd.txt"));
                const fixture = await Bun.file(join(workspace, "fixture.txt")).text();
                return await command.exists() && fixture === "NANIKA_UI_READ_7193\nNANIKA_EDIT_OK\n";
            },
            "hidden native file operations",
            90000
        );
        await session.activate();
        await driver.waitUntil(async () =>
        {
            const conversation = await (await driver.$(".conversation")).getText();
            return conversation.includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK")
                && await (await driver.$("button[aria-label='Open conversation history']")).isEnabled()
                && (await driver.$$(".conversation article[data-role=tool]")).length > 0;
        }, { timeout: 90000, timeoutMsg: "Native local operations and tool status did not complete" });
        const fixture = await Bun.file(join(workspace, "fixture.txt")).text();
        const commandCwd = await Bun.file(join(workspace, "command-cwd.txt")).text();
        const resolvedWorkspace = await realpath(workspace);
        const resolvedCwd = await realpath(commandCwd.trim());
        if (fixture !== "NANIKA_UI_READ_7193\nNANIKA_EDIT_OK\n" || resolvedCwd !== resolvedWorkspace)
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
        await driver.saveScreenshot(join(session.output, "codex-tools.png"));
        session.assertions.push(
            "native read, edit and command execute in the selected workspace with visible tool status"
        );
    }
    else
    {
        await (await driver.$("button[aria-label='Open conversation history']")).waitForEnabled({ timeout: 30000 });
        if (!(await (await driver.$(".conversation")).getText()).includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"))
        {
            throw new Error("Codex continuation did not restore the owned workspace's completed tool turn");
        }
        session.assertions.push(
            "owned prior native session restored; previously passed model/tool gates were not replayed"
        );
    }
    let activeDriver: E2eDriver = driver;
    if (session.resumeStage !== "lifecycle")
    {
        // Empty assistant placeholders are intentionally absent from the UI.
        // Identify this turn by excluding replies that existed before submission.
        await activeDriver.execute(
            "window.__nanikaPreviousReplies = new Set(document.querySelectorAll('article[data-role=assistant]'))"
        );
        await composer.setValue(
            "Output 80 numbered lines, each containing the words Streaming layout verification. End with NANIKA_STREAM_COMPLETE on its own line. Do not use tools, access the network or modify files."
        );
        await sendButton.click();
        await activeDriver.waitUntil(async () => await activeDriver.execute(readComposerText) === "", {
            timeout: 10000
        });
        await session.window("launcher", true, true);
        await activeDriver.execute(`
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
            await activeDriver.waitUntil(async () =>
            {
                if (await activeDriver.execute("return window.__nanikaStreamEvidence.interrupted"))
                {
                    return true;
                }
                const replies = await activeDriver.$$(".conversation article[data-role=assistant]");
                const reply = replies.at(-1);
                return !!reply && (await reply.getText()).includes("NANIKA_STREAM_COMPLETE")
                    && await (await activeDriver.$("button[aria-label='Open conversation history']")).isEnabled();
            }, { timeout: 90000, timeoutMsg: "Native visible stream did not finish" });
        }
        finally
        {
            // A failed wait must retain its samples too. Hidden rendering is never visible-stream evidence.
            streamEvidence = await activeDriver.execute("return window.__nanikaStopStreamSample()");
            await Bun.write(
                join(session.output, "codex-stream-stability.json"),
                JSON.stringify(streamEvidence, null, 2)
            );
        }
        if (streamEvidence.interrupted)
        {
            const native = await session.state();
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
        await activeDriver.saveScreenshot(join(session.output, "codex-stream-complete.png"));
        session.assertions.push(
            "visible native stream preserves message nodes, text length and composer geometry across sampled frames"
        );
        const title = `Nanika Codex UI acceptance ${session.identity}`;
        await (await activeDriver.$("button[aria-label='Rename conversation']")).click();
        await (await activeDriver.$("input[aria-label='Conversation title']")).setValue(title);
        await session.key("enter", async () =>
        {
            await activeDriver.waitUntil(
                async () => (await (await activeDriver.$(".conversation h1")).getText()).trim() === title,
                { timeout: 30000 }
            );
        });
        await (await activeDriver.$("button[aria-label='New conversation']")).click();
        await activeDriver.waitUntil(async () =>
        {
            return (await activeDriver.$$(".conversation article")).length === 0
                && await (await activeDriver.$("button[aria-label='Open conversation history']")).isEnabled();
        }, { timeout: 30000 });
        await activeDriver.saveScreenshot(join(session.output, "codex-empty.png"));
        await (await activeDriver.$("button[aria-label='Open conversation history']")).click();
        await (await activeDriver.$("input[aria-label='Search conversations']")).waitForExist({ timeout: 15000 });
        await session.key("escape", async () =>
        {
            await (await activeDriver.$(".conversation h1")).waitForExist({ timeout: 15000 });
        });
        await (await activeDriver.$("button[aria-label='Open conversation history']")).waitForEnabled({
            timeout: 30000
        });
        await (await activeDriver.$("button[aria-label='Open conversation history']")).click();
        const historySearch = await activeDriver.$("input[aria-label='Search conversations']");
        await historySearch.waitForExist({ timeout: 15000 });
        await historySearch.setValue(title);
        const restored = await activeDriver.$(`.collection-title=${title}`);
        await restored.waitForExist({ timeout: 30000 });
        await activeDriver.saveScreenshot(join(session.output, "codex-history.png"));
        await restored.click();
        await session.key("enter", async () =>
        {
            await (await activeDriver.$(".conversation h1")).waitForExist({ timeout: 30000 });
        });
        await activeDriver.waitUntil(async () =>
        {
            return (await (await activeDriver.$(".conversation h1")).getText()).trim() === title
                && (await (await activeDriver.$(".conversation")).getText()).includes(
                    "NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"
                )
                && (await activeDriver.$$("[role=alert]")).length === 0;
        }, { timeout: 30000 });
        for (let visit = 0; visit < 3; visit++)
        {
            const visitDriver = activeDriver;
            const history = await visitDriver.$("button[aria-label='Open conversation history']");
            await history.waitForEnabled({ timeout: 15000 });
            await history.click();
            const query = await visitDriver.$("input[aria-label='Search conversations']");
            await query.waitForExist({ timeout: 15000 });
            if (visit === 0)
            {
                await session.key("escape", async () =>
                {
                    await (await visitDriver.$(".conversation h1")).waitForExist({ timeout: 15000 });
                });
            }
            else
            {
                await query.setValue(title);
                const entry = await visitDriver.$(`.collection-title=${title}`);
                await entry.waitForExist({ timeout: 15000 });
                await entry.click();
                await session.key("enter", async () =>
                {
                    await (await visitDriver.$(".conversation h1")).waitForExist({ timeout: 30000 });
                });
            }
            await visitDriver.waitUntil(async () =>
            {
                const text = await (await visitDriver.$(".conversation")).getText();
                return text.includes("NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK")
                    && !text.includes("Text source authority was revoked")
                    && !text.includes("The text source changed")
                    && !text.includes("active writer")
                    && await (await visitDriver.$("button[aria-label='Open conversation history']")).isEnabled();
            }, {
                timeout: 30000,
                timeoutMsg: "Repeated history navigation lost text authority or native ownership"
            });
        }
        session.assertions.push(
            "history Escape and repeated restoration preserve readable messages and available controls"
        );
        session.assertions.push(
            "native rename, new session, history and restored transcript work through the actual Chat UI"
        );
        await activeDriver.saveScreenshot(join(session.output, "codex-conversation.png"));
        session.assertions.push(
            "actual Codex CLI turn streams through the extension UI and survives hide/OS-shortcut restoration"
        );
        activeDriver = await _restartCodex(session, "restart.log");
        if (await (await activeDriver.$("input[aria-label='Search agents']")).isExisting())
        {
            throw new Error("Remembered provider reopened the inventory after restart");
        }
        await activeDriver.waitUntil(async () =>
        {
            return (await (await activeDriver.$(".conversation h1")).getText()).trim() === title
                && (await (await activeDriver.$(".conversation")).getText()).includes(
                    "NANIKA_UI_READ_7193 NANIKA_UI_TOOLS_OK"
                )
                && await (await activeDriver.$("button[aria-label='Open conversation history']")).isEnabled()
                && (await activeDriver.$$("[role=alert]")).length === 0;
        }, { timeout: 30000, timeoutMsg: "Restart did not restore the selected native session and title" });
        await activeDriver.saveScreenshot(join(session.output, "codex-restarted.png"));
        session.assertions.push(
            "full application restart restores the selected native conversation, title and transcript"
        );
    }
    const restarted = activeDriver;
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
    await session.key("settings", async () => session.window("settings", true, true));
    await restarted.switchToWindow("settings");
    const providerEnabled = await restarted.$('[id="setting-chat.codex.enabled"]');
    await providerEnabled.waitForExist({ timeout: 10000 });
    const extensionEnabled = await restarted.$('[aria-labelledby="extension-enabled-title"] [role=switch]');
    const beforeSettings = await restarted.execute<SettingsSnapshot, []>(
        "return window.__TAURI_INTERNALS__.invoke('read_settings', {updates:null})"
    );
    const beforeChat = beforeSettings.extensions.find(extension => extension.id === "com.nanika.chat");
    if (!beforeChat?.enabled || !beforeChat.configuration || !(await session.state()).acceptedWork)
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
        join(session.output, "codex-active-lifecycle-state.json"),
        JSON.stringify(
            {
                before: beforeChat.configuration,
                configuration: guardedChat?.configuration,
                native: await session.state()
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
        || !(await session.state()).acceptedWork
    )
    {
        throw new Error("Rejected lifecycle changes altered configuration or stopped accepted work");
    }
    await restarted.saveScreenshot(join(session.output, "codex-active-lifecycle-rejected.png"));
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
    await session.window("settings", false);
    await session.activate();
    if (await restarted.execute(readComposerText) !== activeDraft)
    {
        throw new Error("Active lifecycle rejection lost the unsent draft");
    }
    session.assertions.push(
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
    await restarted.saveScreenshot(join(session.output, "codex-after-stop.png"));
    session.assertions.push("native Stop interrupts an executing command and permits the next turn");
    const policyBeforeMode = await _executionPolicy(restarted);
    await _codexPermissions(restarted);
    await (await restarted.$("input[aria-label='Search execution modes']")).waitForExist({ timeout: 15000 });
    await restarted.saveScreenshot(join(session.output, "codex-modes.png"));
    await (await restarted.$(".collection-title=Read-only")).click();
    await session.key("enter", async () =>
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
        await restarted.saveScreenshot(join(session.output, `codex-permission-${allow ? "allow" : "deny"}.png`));
        const buttons = await permission.$$("button");
        let selected = false;
        for (const button of buttons)
        {
            const label = (await button.getText()).trim();
            if (allow ? label === "Allow once" : label === "Decline and continue")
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
    session.assertions.push("native Read-only mode and one-shot permission denial/allowance match actual file effects");
}

async function _codexPermissions(driver: E2eDriver): Promise<void>
{
    await (await driver.$("[data-composer]")).setValue("/permissions");
    await (await driver.$("button[type=submit][aria-label=Send]")).click();
}

async function _executionPolicy(driver: E2eDriver): Promise<string[]>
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

async function _restartCodex(session: E2eSession, logName?: string): Promise<E2eDriver>
{
    const restarted = await session.restart({ NANIKA_E2E_CODEX: "1" }, logName);
    const restartSearch = await restarted.$("input[aria-label='Search for apps and commands']");
    await restartSearch.waitForExist({ timeout: 15000 });
    await restartSearch.setValue("Chat");
    await (await restarted.$("[role=option][aria-selected=true] .title[title='Chat']")).waitForExist({
        timeout: 15000
    });
    await session.key("enter", async () =>
    {
        await (await restarted.$(".conversation h1")).waitForExist({ timeout: 30000 });
    });
    return restarted;
}
