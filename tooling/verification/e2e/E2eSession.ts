import { appendFile, mkdir, realpath } from "node:fs/promises";
import { basename, dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { Readable } from "node:stream";
import { remote } from "webdriverio";

import { scenarioSpec } from "./scenarios.ts";
import { OwnedProcess } from "../../quality/OwnedProcess.ts";
import { processRunner, stopProcessTree } from "../../quality/process-tree.ts";
import { createCooperativeShutdown } from "../cooperative-shutdown.ts";

import type { FileRevealFixture } from "./FileRevealFixture.ts";
import type { NativeFixture } from "./NativeFixture.ts";
import type { NativeState } from "./NativeState.ts";
import type { E2eScenario } from "./scenarios.ts";
import type { CooperativeShutdown } from "../cooperative-shutdown.ts";

/**
 * Active WebDriver client connected to the desktop verification host.
 */
export type E2eDriver = Awaited<ReturnType<typeof remote>>;

/**
 * Configuration required to construct an isolated {@link E2eSession}.
 */
interface E2eSessionOptions
{
    executable: string;
    identity: string;
    imeShortcut: string | undefined;
    output: string;
    port: number;
    resumeDirectory: string | undefined;
    resumeStage: string | undefined;
    root: string;
    scenario: E2eScenario;
    stateDir: string;
}

/**
 * Resolves CLI/environment options and constructs a prepared isolated {@link E2eSession}.
 * @param scenario Validated E2E scenario name
 * @param root Repository root directory
 */
export async function createE2eSession(scenario: E2eScenario, root: string): Promise<E2eSession>
{
    // Some Windows installations start Pinyin in Latin mode. The optional shortcut
    // is an explicit session preference, not an assumption about every user's IME.
    const imeShortcut = process.env.NANIKA_E2E_IME_SHORTCUT;
    if (imeShortcut && (process.platform !== "win32" || imeShortcut !== "ctrl-space"))
    {
        throw new Error("NANIKA_E2E_IME_SHORTCUT supports ctrl-space on Windows only");
    }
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
    const stateDir = resumeDirectory
        ? await realpath(resumeDirectory)
        : join(root, `target/e2e-${process.pid}-${Date.now().toString(36)}`);
    if (
        resumeDirectory
        && (dirname(stateDir) !== join(root, "target") || !/^e2e-\d+-[a-z0-9]+$/.test(basename(stateDir)))
    )
    {
        throw new Error("Codex continuation requires an owned target/e2e directory");
    }
    const identity = resumeDirectory
        ? (await Bun.file(join(stateDir, "e2e-owner")).text()).trim()
        : `app.nanika.e2e.${process.pid}.${Date.now()}`;
    if (!/^app\.nanika\.e2e\.\d+\.\d+$/.test(identity))
    {
        throw new Error("Invalid native test owner identity");
    }
    const output = join(
        root,
        "target/verification/e2e",
        resumeDirectory ? `${identity}-resume-${Date.now()}` : identity
    );
    await mkdir(output, { recursive: true });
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
    return new E2eSession({
        executable,
        identity,
        imeShortcut,
        output,
        port,
        resumeDirectory,
        resumeStage,
        root,
        scenario,
        stateDir
    });
}

/**
 * Owns the isolated native application process tree, WebDriver session, native test fixtures,
 * instrumentation, artifact capture, and cooperative teardown for one E2E run.
 */
export class E2eSession
{
    readonly scenario: E2eScenario;
    readonly root: string;
    readonly executable: string;
    readonly stateDir: string;
    readonly identity: string;
    readonly output: string;
    readonly resumeDirectory: string | undefined;
    readonly resumeStage: string | undefined;
    readonly imeShortcut: string | undefined;
    readonly assertions: string[] = [];

    private _child: OwnedProcess | undefined;
    private _clipboard: NativeFixture | undefined;
    private _ime: NativeFixture | undefined;
    private _fileReveal: FileRevealFixture | undefined;
    private _imeShortcutActive = false;
    private _quitDialogRequested = false;

    private readonly _port: number;
    private readonly _ownsCodexSession: boolean;
    private readonly _failures: unknown[] = [];
    private readonly _shutdown: CooperativeShutdown;
    private _env: Record<string, string | undefined> = {};
    private _browser: E2eDriver | undefined;
    private _restoring = false;
    private _markdownServer: ReturnType<typeof Bun.serve> | null = null;

    /**
     * Create an isolated native E2E harness session.
     * @param options Validated directories, identity, port, and scenario flags
     */
    constructor(options: E2eSessionOptions)
    {
        this.scenario = options.scenario;
        this.root = options.root;
        this.executable = options.executable;
        this.stateDir = options.stateDir;
        this.identity = options.identity;
        this.output = options.output;
        this._port = options.port;
        this.resumeDirectory = options.resumeDirectory;
        this.resumeStage = options.resumeStage;
        this.imeShortcut = options.imeShortcut;
        this._ownsCodexSession = Boolean(scenarioSpec(options.scenario).ownsCodexSession);
        this._shutdown = createCooperativeShutdown("E2E interrupted");
    }

    get pid(): number
    {
        if (!this._child)
        {
            throw new Error("App process is not running");
        }
        return this._child.pid;
    }

    get signal(): AbortSignal
    {
        return this._shutdown.signal;
    }

    /**
     * Register or clear the active clipboard fixture for teardown restoration.
     * @param fixture Clipboard fixture instance, or `undefined` once closed
     */
    setClipboard(fixture: NativeFixture | undefined): void
    {
        this._clipboard = fixture;
    }

    /**
     * Register or clear the active input-source fixture for teardown restoration.
     * @param fixture Input-source fixture instance, or `undefined` once closed
     */
    setIme(fixture: NativeFixture | undefined): void
    {
        this._ime = fixture;
    }

    /**
     * Track whether the test toggled a temporary Windows IME shortcut that cleanup must undo.
     * @param active Whether the shortcut toggle is active
     */
    setImeShortcutActive(active: boolean): void
    {
        this._imeShortcutActive = active;
    }

    /**
     * Register or clear the active file-reveal fixture for cleanup window closure.
     * @param fixture File-reveal fixture instance, or `undefined` once closed
     */
    setFileReveal(fixture: FileRevealFixture | undefined): void
    {
        this._fileReveal = fixture;
    }

    /**
     * Track whether a native quit confirmation notification is active and may need cancellation on failure.
     * @param active Whether the native quit confirmation is active
     */
    setQuitDialogRequested(active: boolean): void
    {
        this._quitDialogRequested = active;
    }

    /**
     * Wait for the owned native app process to exit cleanly after an interactive quit confirmation.
     * @param timeoutMs Maximum wait time in milliseconds
     */
    async waitForChildExit(timeoutMs = 15000): Promise<void>
    {
        const activeChild = this._child;
        if (!activeChild)
        {
            throw new Error("App process is not running");
        }
        let timer: ReturnType<typeof setTimeout> | undefined;
        try
        {
            await Promise.race([
                activeChild.exited,
                new Promise<never>((_, reject) =>
                {
                    timer = setTimeout(
                        () =>
                        {
                            reject(new Error("Confirmed quit did not settle the owned process tree"));
                        },
                        timeoutMs
                    );
                })
            ]);
        }
        finally
        {
            clearTimeout(timer);
        }
        if (activeChild.exitCode !== 0)
        {
            throw new Error(`Confirmed quit exited with ${activeChild.signalCode ?? activeChild.exitCode}`);
        }
    }

    /**
     * Spawn the isolated native process, verify isolation shell readiness, and exercise initial activation.
     */
    async start(): Promise<E2eDriver>
    {
        this.signal.throwIfAborted();
        console.log(`E2E requires visible native windows and OS input. Output: ${this.output}`);
        const env = Object.fromEntries(
            Object.entries(process.env).filter(
                ([key]) => this.scenario !== "codex-signin" || !/^(CODEX|OPENAI|CHATGPT)_/.test(key)
            )
        );
        if (this.scenario === "codex-signin")
        {
            // A fresh file-backed credential store cannot consult the user's keychain or auth file.
            const home = join(this.output, "codex-home");
            await mkdir(home, { recursive: true });
            await Bun.write(join(home, "config.toml"), 'cli_auth_credentials_store = "file"\n');
            env.CODEX_HOME = home;
        }
        if (this.scenario === "markdown")
        {
            this._markdownServer = Bun.serve({
                hostname: "127.0.0.1",
                port: 0,
                fetch: request =>
                {
                    const path = new URL(request.url).pathname;
                    if (path === "/image.svg")
                    {
                        return new Response(
                            Bun.file(join(this.root, "apps/desktop/frontend/verification/markdown/image.svg"))
                        );
                    }
                    return new Response("Missing fixture", { status: 404 });
                }
            });
            env.NANIKA_E2E_MARKDOWN_ORIGIN = this._markdownServer.url.origin;
        }
        const codexMode = scenarioSpec(this.scenario).codexMode;
        if (codexMode !== undefined)
        {
            env.NANIKA_E2E_CODEX = codexMode;
        }
        this._env = env;
        this._child = await OwnedProcess.spawn(
            await processRunner(),
            [
                this.executable,
                this.resumeDirectory ? "restart" : "run",
                this.stateDir,
                this.identity,
                String(this._port)
            ],
            this.root,
            this._env,
            true,
            Bun.file(join(this.output, "app.log"))
        );
        await this._waitForReady("driver and native state readiness", false);
        await this.activate();
        const driver = await this._connectWebDriver();
        await driver.execute(`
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
        await Bun.write(join(this.output, "shell-layout.json"), JSON.stringify(shellLayout, null, 2));
        this.assertions.push("isolated product shell and driver ready");
        await this.key("escape", async () => this.window("launcher", false));
        for (let index = 0; index < 2; index++)
        {
            await this.activate();
            await this.key("escape", async () => this.window("launcher", false));
        }
        this.assertions.push(
            `native Escape hides; repeated ${
                this.scenario === "activation" ? "Rust activation" : "OS shortcut"
            } restores the same instance`
        );
        return driver;
    }

    /**
     * Record a scenario failure and collect native/WebDriver diagnostics safely before cleanup.
     * @param error Thrown error or rejection value
     */
    async handleFailure(error: unknown): Promise<void>
    {
        this._failures.push(error);
        if (this._quitDialogRequested)
        {
            try
            {
                await this.dismissQuitDialog();
            }
            catch (cleanupError)
            {
                this._failures.push(cleanupError);
            }
        }
        const activeChild = this._child;
        if (scenarioSpec(this.scenario).modalCleanup && this._hasLiveChild(activeChild))
        {
            // A native modal can block WebDriver and the app's own event snapshots.
            // Release the desktop before collecting diagnostics or waiting on UI cleanup.
            try
            {
                await stopProcessTree(activeChild, "SIGTERM");
            }
            catch (cleanupError)
            {
                this._failures.push(cleanupError);
            }
        }
        if (this._browser && this._hasLiveChild(activeChild))
        {
            try
            {
                await this._browser.saveScreenshot(join(this.output, "failure.png"));
                await Bun.write(join(this.output, "failure.html"), await this._browser.getPageSource());
                await Bun.write(
                    join(this.output, "input.json"),
                    JSON.stringify(
                        await this._browser.execute(`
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
                this._failures.push(captureError);
            }
        }
    }

    /**
     * Restore OS fixtures, settle or terminate the owned app tree, write `report.json`, and release listeners.
     */
    async cleanupAndReport(): Promise<void>
    {
        try
        {
            try
            {
                await this._markdownServer?.stop(true);
            }
            catch (error)
            {
                this._failures.push(error);
            }
            // Cancellation stops the scenario, but must not cancel OS-state restoration.
            this._restoring = true;
            if (this._fileReveal)
            {
                try
                {
                    await this._fileReveal.close();
                    this.assertions.push("owned file reveal windows closed");
                }
                catch (error)
                {
                    this._failures.push(error);
                }
            }
            const activeChild = this._child;
            if (process.platform === "win32" && this._hasLiveChild(activeChild))
            {
                try
                {
                    // Close only this test process's native dialogs before requesting
                    // shutdown, which otherwise waits behind the modal message loop.
                    await this.command("cancel-picker", String(activeChild.pid));
                }
                catch (error)
                {
                    this._failures.push(error);
                }
            }
            if (this._ime)
            {
                try
                {
                    try
                    {
                        if (this._imeShortcutActive && this.imeShortcut)
                        {
                            if (!(await this.state()).windows.launcher?.visible)
                            {
                                await this.activate();
                            }
                            await this.launcherReady();
                            await this.key(this.imeShortcut, async () => this.window("launcher", true, true));
                            this._imeShortcutActive = false;
                        }
                    }
                    finally
                    {
                        await this._ime.close();
                    }
                    this.assertions.push("original OS input source restored");
                }
                catch (error)
                {
                    this._failures.push(error);
                }
            }
            try
            {
                if (
                    this._ownsCodexSession && this._hasLiveChild(activeChild) && (await this.state()).acceptedWork
                )
                {
                    // This cancels only the isolated test's turn. Hiding the product UI
                    // must never cancel accepted work or open an exit confirmation.
                    // A failed Settings scenario leaves WebDriver in another WebView.
                    // Select the launcher document without activating the native window.
                    await this._browser?.switchToWindow("launcher");
                    await this._browser?.execute(() =>
                    {
                        document.querySelector<HTMLButtonElement>('button[aria-label="Stop"]')?.click();
                    });
                    await this.wait(
                        async () => !(await this.state()).acceptedWork,
                        "test turn stopped before cleanup",
                        15000
                    );
                }
            }
            catch (error)
            {
                this._failures.push(error);
            }
            try
            {
                if (this._hasLiveChild(activeChild))
                {
                    await this._browser?.deleteSession();
                }
            }
            catch (error)
            {
                this._failures.push(error);
            }
            try
            {
                await this._closeApplication();
            }
            catch (error)
            {
                this._failures.push(error);
            }
            if (this._quitDialogRequested)
            {
                try
                {
                    await this.dismissQuitDialog();
                    this._quitDialogRequested = false;
                }
                catch (error)
                {
                    this._failures.push(error);
                }
            }
            if (this._clipboard)
            {
                try
                {
                    await this._clipboard.close();
                    this.assertions.push("original OS clipboard restored");
                }
                catch (error)
                {
                    this._failures.push(error);
                }
            }
            await Bun.write(
                join(this.output, "report.json"),
                JSON.stringify(
                    {
                        scenario: this.scenario,
                        resumedFrom: this.resumeDirectory ? this.stateDir : null,
                        assertions: this.assertions,
                        failures: this._failures.map(error => this._describeError(error)),
                        platform: process.platform,
                        native: await this.state().catch(() => null),
                        state: this.stateDir,
                        identity: this.identity
                    },
                    null,
                    2
                )
            );
            if (this._failures.length)
            {
                throw new AggregateError(this._failures, `E2E failed: ${this.output}`);
            }
            console.log(`E2E passed: ${this.assertions.length} assertions; ${this.output}`);
        }
        finally
        {
            this._shutdown.dispose();
        }
    }

    /**
     * Execute a helper subcommand on the `nanika-e2e` binary and append its output to `native-input.log`.
     * @param args Helper subcommand arguments
     */
    async command(...args: string[]): Promise<string>
    {
        if (!this._restoring)
        {
            this.signal.throwIfAborted();
        }
        const proc = Bun.spawn([this.executable, ...args], {
            stdin: "ignore",
            stdout: "pipe",
            stderr: "pipe",
            windowsHide: true,
            signal: this._restoring ? undefined : this.signal,
            timeout: 15000
        });
        const [exitCode, stderr, stdout] = await Promise.all([
            proc.exited,
            new Response(proc.stderr).text(),
            new Response(proc.stdout).text()
        ]);
        await appendFile(join(this.output, "native-input.log"), `${args.join(" ")}: ${exitCode}\n${stderr}`);
        if (exitCode !== 0)
        {
            throw new Error(`Native command failed (${args[0]}): ${stderr}`);
        }
        return stdout.trim();
    }

    /**
     * Read the authoritative native window and session snapshot written by the app.
     */
    async state(): Promise<NativeState>
    {
        return await Bun.file(join(this.stateDir, "native-state.json")).json() as NativeState;
    }

    /**
     * Wait until a native window matches the requested visibility and optional focus state.
     * @param label Window label (`"launcher"` or `"settings"`)
     * @param visible Expected visibility state
     * @param focused Optional expected focus state
     */
    async window(label: string, visible: boolean, focused?: boolean): Promise<void>
    {
        await this.wait(async () =>
        {
            const windowState = (await this.state()).windows[label];
            return windowState?.visible === visible && (focused === undefined || windowState.focused === focused);
        }, `${label} visible=${visible} focused=${focused}`);
    }

    /**
     * Poll a predicate until it succeeds, checking abort status and app process liveness.
     * @param predicate Async condition to wait for
     * @param description Human-readable condition label for errors
     * @param timeout Maximum wait time in milliseconds
     */
    async wait(predicate: () => Promise<boolean>, description: string, timeout = 15000): Promise<void>
    {
        const deadline = Date.now() + timeout;
        while (true)
        {
            if (!this._restoring)
            {
                this.signal.throwIfAborted();
            }
            if (!this._hasLiveChild(this._child))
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

    /**
     * Dispatch one native OS key chord through `nanika-e2e` and run an observation callback once posted.
     * @param key Logical key or shortcut identifier
     * @param observe Observation callback awaiting resulting UI/native effects
     */
    async key(key: string, observe: () => Promise<void>): Promise<void>
    {
        if (!this._restoring)
        {
            this.signal.throwIfAborted();
        }
        const activeChild = this._child;
        if (!activeChild)
        {
            throw new Error("App process is not running");
        }
        const ownedInput = Boolean(scenarioSpec(this.scenario).ownedInput);
        const target = ownedInput && key !== "launcher" ? [String(activeChild.pid)] : [];
        const sender = Bun.spawn([this.executable, "key", key, ...target], {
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
            await appendFile(join(this.output, "native-input.log"), `key ${key}: ${exitCode}\n${await errors}`);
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

    /**
     * Activate the owned launcher window via Rust activation contract or OS shortcut.
     */
    async activate(): Promise<void>
    {
        const activeChild = this._child;
        if (!activeChild)
        {
            throw new Error("App process is not running");
        }
        if (this.scenario === "activation")
        {
            await this.command("activate", this.stateDir, this.identity, String(activeChild.pid));
            await this.window("launcher", true, true);
        }
        else
        {
            const launcher = (await this.state()).windows.launcher;
            // The OS shortcut toggles an already-focused launcher. Activation helpers must
            // not hide the window between two scenarios that share the same instance.
            if (!launcher?.visible || !launcher.focused)
            {
                await this.key("launcher", async () => this.window("launcher", true, true));
            }
        }
        if (this._browser)
        {
            await this.launcherReady();
        }
    }

    /**
     * Focus the launcher WebDriver window and wait for visible DOM focus readiness.
     */
    async launcherReady(): Promise<void>
    {
        if (!this._browser)
        {
            throw new Error("WebDriver session is not ready");
        }
        const driver = this._browser;
        await driver.switchToWindow("launcher");
        await driver.waitUntil(
            async () => await driver.execute("return document.visibilityState === 'visible' && document.hasFocus()"),
            { timeout: 5000, timeoutMsg: "Launcher WebView did not regain visibility and focus" }
        );
    }

    /**
     * Check whether a native folder picker modal is currently open for the target window.
     * @param window Target window label
     */
    async pickerOpen(window = "settings"): Promise<boolean>
    {
        const activeChild = this._child;
        if (!activeChild)
        {
            return false;
        }
        return process.platform === "win32"
            ? await this.command("picker", String(activeChild.pid)) === "true"
            : (await this.state()).windows[window]?.pickerOpen === true;
    }

    /**
     * Restart only the owned application while preserving isolated extension state and reconnecting WebDriver.
     * @param envOverrides Additional environment variables passed to the restarted process
     * @param logName Optional log filename inside the artifact directory
     */
    async restart(
        envOverrides: Record<string, string> = {},
        logName = `restart-${Date.now()}.log`
    ): Promise<E2eDriver>
    {
        if (!this._browser)
        {
            throw new Error("No owned browser session to restart");
        }
        await this._browser.deleteSession();
        this._browser = undefined;
        await this._closeApplication();
        this._child = await OwnedProcess.spawn(
            await processRunner(),
            [this.executable, "restart", this.stateDir, this.identity, String(this._port)],
            this.root,
            { ...this._env, ...envOverrides },
            true,
            Bun.file(join(this.output, logName))
        );
        await this._waitForReady("restarted driver and native state readiness", true);
        await this.activate();
        return await this._connectWebDriver();
    }

    /**
     * Close any active system quit notification before terminating its owning test process.
     */
    async dismissQuitDialog(): Promise<void>
    {
        if (!this._quitDialogRequested)
        {
            return;
        }
        const previous = this._restoring;
        this._restoring = true;
        try
        {
            await this.command("quit-notification", "cancel");
            const deadline = Date.now() + 3000;
            while (await this.command("quit-notification", "query") === "true")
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
            this._restoring = previous;
        }
    }

    private async _closeApplication(): Promise<void>
    {
        const activeChild = this._child;
        if (!this._hasLiveChild(activeChild))
        {
            return;
        }
        if (this._ownsCodexSession && this._hasLiveChild(activeChild))
        {
            // Unsettled or unobservable test work must not trigger a native modal
            // during cleanup. The shared supervisor still owns the entire tree.
            const native = await this.state().catch(() => null);
            if (!native || native.acceptedWork)
            {
                await stopProcessTree(activeChild, "SIGTERM");
                throw new Error(
                    "Test work did not settle; terminated the owned process tree without requesting interactive quit."
                );
            }
        }
        let deadline: ReturnType<typeof setTimeout> | undefined;
        try
        {
            await activeChild.control("close");
            await Promise.race([
                activeChild.exited,
                new Promise<void>(resolve =>
                {
                    deadline = setTimeout(resolve, 10000);
                })
            ]);
        }
        finally
        {
            clearTimeout(deadline);
            await stopProcessTree(activeChild, "SIGTERM");
        }
        if (activeChild.exitCode !== 0)
        {
            throw new Error(`E2E app exited with ${activeChild.signalCode ?? activeChild.exitCode}`);
        }
    }

    private _describeError(error: unknown): string
    {
        if (error instanceof AggregateError)
        {
            return `${error.stack}\n${error.errors.map(nested => this._describeError(nested)).join("\n")}`;
        }
        return error instanceof Error ? error.stack ?? error.message : String(error);
    }

    private async _waitForReady(description: string, isRestart: boolean): Promise<void>
    {
        await this.wait(async () =>
        {
            const activeChild = this._child;
            if (!activeChild)
            {
                return false;
            }
            if (!isRestart && !(await Bun.file(join(this.stateDir, "native-state.json")).exists()))
            {
                return false;
            }
            const native = isRestart ? await this.state().catch(() => null) : await this.state();
            if (!native)
            {
                return false;
            }
            if (native.identity !== this.identity)
            {
                throw new Error("Native instance identity mismatch");
            }
            if (native.pid !== activeChild.pid)
            {
                // Restart leaves the prior snapshot until the new native event loop is ready.
                return false;
            }
            try
            {
                return (await fetch(`http://127.0.0.1:${this._port}/status`, {
                    signal: AbortSignal.any([this.signal, AbortSignal.timeout(2000)])
                })).ok;
            }
            catch
            {
                return false;
            }
        }, description);
    }

    private async _connectWebDriver(): Promise<E2eDriver>
    {
        const driver = await remote({
            hostname: "127.0.0.1",
            port: this._port,
            path: "/",
            logLevel: "warn",
            connectionRetryCount: 0,
            connectionRetryTimeout: 10000,
            capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true }
        });
        this._browser = driver;
        await driver.switchToWindow("launcher");
        const search = await driver.$("input[aria-label='Search for apps and commands']");
        await search.waitForExist({ timeout: 15000 });
        return driver;
    }

    private _hasLiveChild(child: OwnedProcess | undefined): child is OwnedProcess
    {
        return child?.exitCode === null && child.signalCode === null;
    }
}
