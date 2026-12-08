import { chmod, copyFile, realpath } from "node:fs/promises";
import { join } from "node:path";

import { openCodex } from "./codex-helpers.ts";
import { readComposerText } from "../../../../apps/desktop/frontend/verification/composer-text.ts";
import { NativeFixture } from "../NativeFixture.ts";

import type { E2eDriver, E2eSession } from "../E2eSession.ts";

/**
 * Exercise native quit confirmation with an accepted task and an unsent draft.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexQuitScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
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
                return (await session.state()).acceptedWork;
            }
        }
        return false;
    }, { timeout: 30000, timeoutMsg: "Quit acceptance requires an executing native command" });
    const draft = "Preserve this unsent draft after cancelling quit 中文";
    await composer.setValue(draft);
    const modalOpen = async () => await session.command("quit-notification", "query") === "true";
    if (await modalOpen())
    {
        throw new Error("Unexpected native dialog before requesting quit");
    }
    session.setQuitDialogRequested(true);
    await session.key("quit", async () => session.wait(modalOpen, "native quit confirmation", 3000));
    if (await session.command("quit-notification", "cancel") !== "true")
    {
        throw new Error("The native quit confirmation disappeared before cancellation");
    }
    await session.wait(async () => !await modalOpen(), "quit cancellation", 3000);
    session.setQuitDialogRequested(false);
    await session.activate();
    if (!(await session.state()).acceptedWork || await driver.execute(readComposerText) !== draft)
    {
        throw new Error("Cancelling quit lost accepted work or the draft");
    }
    session.assertions.push("observed native quit confirmation; cancellation preserves accepted work and unsent draft");
    session.setQuitDialogRequested(true);
    await session.key("quit", async () => session.wait(modalOpen, "second native quit confirmation", 3000));
    if (await session.command("quit-notification", "confirm") !== "true")
    {
        throw new Error("The native quit confirmation disappeared before confirmation");
    }
    await session.waitForChildExit(15000);
    await session.dismissQuitDialog();
    session.setQuitDialogRequested(false);
    session.assertions.push(
        "confirmed native quit exits successfully and shared supervisor settles the entire owned process tree"
    );
}

/**
 * Verify native composer editing, IME composition, and explicit Enter submission.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexEditingScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
    const composer = await driver.$("[data-composer]");
    const draft = Array.from({ length: 32 }, (_, index) => `Draft line ${index} 中文`).join("\n");
    const clipboard = new NativeFixture([session.executable, "clipboard", draft], "clipboard");
    session.setClipboard(clipboard);
    await clipboard.expect("seeded", session.signal);
    await composer.click();
    await session.key("paste", async () =>
    {
        await session.wait(async () => await driver.execute(readComposerText) === draft, "native multiline paste");
    });
    await session.key("primary-enter", async () =>
    {
        await session.wait(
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
    if ((await session.state()).acceptedWork)
    {
        throw new Error("Native modified Enter submitted a draft");
    }
    await driver.saveScreenshot(join(session.output, "codex-native-long-draft.png"));
    await session.key("select-all", async () =>
    {});
    await session.key("backspace", async () =>
    {
        await session.wait(async () => await driver.execute(readComposerText) === "", "native selected draft deletion");
    });
    await driver.waitUntil(async () =>
        await driver.execute(() =>
        {
            const input = document.querySelector<HTMLElement>("[data-composer]");
            return !!input && input.clientHeight < 70 && document.activeElement === input;
        }), { timeout: 5000 });
    session.assertions.push(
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
    const ime = new NativeFixture([session.executable, "ime", String(session.pid)], "input source");
    session.setIme(ime);
    await ime.expect("selected", session.signal);
    await session.key("n", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.active"),
            "native composer composition"
        );
    });
    await session.key("i", async () =>
    {});
    await session.key("enter", async () =>
    {
        await session.wait(
            async () => await driver.execute<boolean, []>("return window.__nanikaE2eComposition.ends === 1"),
            "native composer IME commit"
        );
    });
    const committed = await driver.execute<string, []>("return window.__nanikaE2eComposition.committed");
    if (
        !committed || !(await driver.execute(readComposerText)).includes(committed)
        || (await session.state()).acceptedWork
    )
    {
        throw new Error("Native IME commit lost text or submitted a message");
    }
    await ime.close();
    session.setIme(undefined);
    session.assertions.push("trusted native IME Enter commits text without sending; original input source restored");
    await composer.setValue("Reply exactly NANIKA_NATIVE_KEYBOARD_OK. Do not use tools.");
    await (await driver.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
    await composer.click();
    await session.key("enter", async () =>
    {
        await session.wait(async () => await driver.execute(readComposerText) === "", "native Enter admission", 15000);
    });
    await driver.waitUntil(async () =>
    {
        const replies = await driver.$$("article[data-role=assistant]");
        for (const reply of replies)
        {
            if ((await reply.getText()).includes("NANIKA_NATIVE_KEYBOARD_OK") && !(await session.state()).acceptedWork)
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
    session.setClipboard(undefined);
    session.assertions.push("native Enter submits exactly one real Codex turn; clipboard restored");
}

/**
 * Interrupt real native expansion through the rendered Back control before it finishes.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexMotionScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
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
        await session.key("enter", async () =>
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
        await Bun.write(
            join(session.output, `codex-window-interruption-${attempt}.json`),
            JSON.stringify(evidence, null, 2)
        );
        const last = evidence.samples.at(-1);
        const reversedAt = evidence.reversedAt;
        if (!last || !reversedAt)
        {
            throw new Error("Native interruption did not produce frame evidence");
        }
        if (reversedAt.width >= 960 || last.width !== evidence.initial || last.height !== evidence.initialHeight)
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
    session.assertions.push(
        "three native window expansions reverse through Back before completion and settle without stale-frame changes; DOM navigation, not native shortcut timing"
    );
}

/**
 * Hide during native expansion, then restore through the configured OS shortcut.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexHiddenMotionScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await session.activate();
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
    await session.key("enter", async () =>
    {
        await driver.waitUntil(async () =>
            await driver.execute<boolean, []>(
                "return innerWidth > window.__hiddenMotion.initial && innerWidth < 960"
            ), { timeout: 10000, interval: 10, timeoutMsg: "Did not observe native expansion before hiding" });
    });
    await session.key("launcher", async () => session.window("launcher", false));
    await driver.waitUntil(async () =>
        await driver.execute<boolean, []>(
            "return document.visibilityState === 'hidden' && innerWidth === 960 && innerHeight === 720"
        ), { timeout: 10000, timeoutMsg: "Hidden native transition did not settle" });
    const hidden = await driver.execute("return window.__hiddenMotion");
    await session.activate();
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
    await Bun.write(join(session.output, "hidden-transition.json"), JSON.stringify({ hidden, restored }, null, 2));
    session.assertions.push(
        "native expansion settles while hidden; OS shortcut restores a focused expanded window without stale geometry"
    );
}

/**
 * Restore a draft through native hide/show without clicking the composer to repair focus.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexFocusScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
    const draft = "Unsent draft 中文";
    await (await driver.$("[data-composer]")).setValue(draft);
    await (await driver.$("button[type=submit][aria-label=Send]")).waitForEnabled({ timeout: 30000 });
    for (let cycle = 0; cycle < 3; cycle++)
    {
        await session.key("launcher", async () => session.window("launcher", false));
        await session.activate();
        await driver.waitUntil(async () =>
            await driver.execute(() =>
            {
                const input = document.querySelector("[data-composer]");
                return !!input && document.activeElement === input && document.hasFocus();
            }), { timeout: 5000, timeoutMsg: "Restored Chat did not automatically focus the composer" });
        await session.key("primary-enter", async () =>
        {
            await session.wait(async () =>
            {
                const value = await driver.execute(readComposerText);
                return value === draft + "\n".repeat(cycle + 1);
            }, "restored composer native primary-Enter");
        });
        if ((await session.state()).acceptedWork || (await driver.$$("article[data-role=user]")).length)
        {
            throw new Error("Restoring a draft or pressing primary-Enter submitted a prompt");
        }
    }
    await driver.saveScreenshot(join(session.output, "codex-focus-restoration.png"));
    session.assertions.push(
        "three OS shortcut hide/show cycles preserve the draft, automatically focus the composer and accept native primary-Enter without submitting"
    );
}

/**
 * Exercise idle executable replacement or reconnect failure through Settings and explicit recovery.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexReconnectScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
    const composer = () => driver.$("[data-composer]");
    await (await composer()).setValue("Reply exactly NANIKA_RECONNECT_ORIGINAL. Do not use tools.");
    const send = () => driver.$("button[type=submit][aria-label=Send]");
    await (await send()).waitForEnabled({ timeout: 30000 });
    await (await send()).click();
    await driver.waitUntil(
        async () =>
            (await (await driver.$(".conversation")).getText()).includes("NANIKA_RECONNECT_ORIGINAL")
            && !(await session.state()).acceptedWork
            && (await driver.$$("article[data-role=assistant]")).length > 0,
        { timeout: 60000 }
    );
    const draft = "Unsent reconnect draft 中文";
    await (await composer()).setValue(draft);
    await session.key("settings", async () => session.window("settings", true, true));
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
    const invalid = join(session.stateDir, "missing-codex-executable");
    const replacement = join(session.stateDir, "codex-replacement");
    const replacing = session.scenario === "codex-replace";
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
            join(session.output, "replacement-source.json"),
            JSON.stringify({ source: await realpath(installed), replacement })
        );
    }
    const values = [replacing ? replacement : invalid, original];
    for (const value of values)
    {
        await driver.switchToWindow("settings");
        await (await executableField()).setValue(value);
        await (await driver.$("input[aria-label='Search settings']")).click();
        await session.wait(
            async () =>
            {
                const file = Bun.file(join(session.stateDir, "data/config/extensions/com.nanika.chat/settings.jsonc"));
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
        await session.activate();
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
                        && !(await session.state()).acceptedWork, { timeout: 30000 });
                }
                else
                {
                    await (await send()).waitForEnabled({ timeout: 30000 });
                }
            }
            catch (error)
            {
                await Bun.write(join(session.output, "replacement-failure.html"), await driver.getPageSource());
                throw error;
            }
        }
        if (
            await driver.execute(readComposerText) !== (replacing ? "" : draft)
            || (!replacing
                && !(await (await driver.$(".conversation")).getText()).includes("NANIKA_RECONNECT_ORIGINAL"))
            || (await driver.$$("article[data-role=user]")).length !== (replacing ? 0 : 1)
            || (await session.state()).acceptedWork
        )
        {
            throw new Error("Executable replacement lost conversation/draft or automatically submitted work");
        }
        if (value === values[0])
        {
            await session.key("settings", async () => session.window("settings", true, true));
        }
    }
    session.assertions.push(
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
            && !(await session.state()).acceptedWork
            && (await driver.$$("article[data-role=assistant]")).length === (replacing ? 1 : 2),
        { timeout: 60000 }
    );
    if ((await driver.$$("article[data-role=user]")).length !== (replacing ? 1 : 2))
    {
        throw new Error("Recovered session duplicated submissions");
    }
    session.assertions.push("explicit next prompt succeeds after executable recovery without duplicating prior turns");
}

/**
 * Verify installed CLI authentication admission with an isolated empty credential store.
 * @param session Active isolated E2E session
 * @param driver Connected WebDriver client
 */
export async function runCodexSignInScenario(session: E2eSession, driver: E2eDriver): Promise<void>
{
    await openCodex(session, driver);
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
        await session.key("enter", async () =>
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
            return (await alert.getText()).includes("401") && !(await session.state()).acceptedWork;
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
    await Bun.write(join(session.output, "signed-out-errors.json"), JSON.stringify(errors, null, 2));
    await driver.saveScreenshot(join(session.output, "codex-signin.png"));
    session.assertions.push(
        "An isolated signed-out CLI accepts both GUI submissions and returns errors inside the conversation stream"
    );
    session.assertions.push("Repeated CLI errors leave input editable and nonempty Send enabled");
}

async function _conversationAction(driver: E2eDriver, title: string): Promise<void>
{
    await (await driver.$(`button[aria-label='${title}']`)).click();
}
