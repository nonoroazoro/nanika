import "../runtime.ts";

import { existsSync, statSync } from "node:fs";
import { mkdir } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join, resolve, sep } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import { buildVerificationFrontend } from "./frontend.ts";
import { verifyChatProviders } from "./surfaces/chat-providers.ts";
import { verifyComposer } from "./surfaces/composer.ts";
import { verifyConversationKeyboard } from "./surfaces/conversation-keyboard.ts";
import { verifyConversationMarkdown } from "./surfaces/conversation-markdown.ts";
import { verifyConversationNavigation } from "./surfaces/conversation-navigation.ts";
import { verifyConversationRefinements } from "./surfaces/conversation-refinements.ts";
import { verifyConversationRich } from "./surfaces/conversation-rich.ts";
import { verifyConversationDiagnostics, verifyConversationStatus } from "./surfaces/conversation-status.ts";
import { verifyConversationSubmit } from "./surfaces/conversation-submit.ts";
import { verifyContinuousTranscript } from "./surfaces/conversation-transcript.ts";
import { verifyConversation, verifyConversationEntry } from "./surfaces/conversation.ts";
import { verifyLauncher } from "./surfaces/launcher.ts";
import { measureMarkdown } from "./surfaces/markdown-performance.ts";
import { verifyMarkdown } from "./surfaces/markdown.ts";
import { verifySettings } from "./surfaces/settings.ts";
import { verifySyntax } from "./surfaces/syntax.ts";
import { withBuildTarget } from "../build/with-build-target.ts";

import type { BrowserCommand } from "./BrowserCommand.ts";

const VERIFIERS: Record<string, (browser: BrowserCommand, output: string) => Promise<void>> = {
    settings: verifySettings,
    launcher: verifyLauncher,
    providers: verifyChatProviders,
    syntax: verifySyntax,
    markdown: verifyMarkdown,
    "markdown-performance": measureMarkdown,
    "conversation-markdown": verifyConversationMarkdown,
    conversation: verifyConversation,
    "conversation-entry": verifyConversationEntry,
    "conversation-rich": verifyConversationRich,
    "conversation-submit": verifyConversationSubmit,
    "conversation-refinements": verifyConversationRefinements,
    composer: verifyComposer,
    "conversation-status": verifyConversationStatus,
    "conversation-diagnostics": verifyConversationDiagnostics,
    "conversation-navigation": verifyConversationNavigation,
    "conversation-transcript": verifyContinuousTranscript,
    "conversation-keyboard": verifyConversationKeyboard
};

const { prepared, surfaces } = _parseArguments(process.argv.slice(2));
const root = fileURLToPath(new URL("../..", import.meta.url));
if (prepared)
{
    await _verify(surfaces, resolve(prepared));
}
else
{
    await withBuildTarget(root, "verification", async (target, run) =>
    {
        const dist = join(target, "frontend");
        await buildVerificationFrontend(root, dist, !surfaces.includes("markdown-performance"));
        await run(["bun", "tooling/verification/ui.ts", "--prepared", dist, ...surfaces], root, {}, "cooperative");
    });
}

function _parseArguments(argv: string[]): { prepared: string | null; surfaces: string[]; }
{
    let preparedDirectory: string | null = null;
    const selected: string[] = [];
    for (let index = 0; index < argv.length; index++)
    {
        const argument = argv[index];
        if (argument === undefined)
        {
            continue;
        }
        if (argument === "--prepared")
        {
            const value = argv[++index];
            if (!value)
            {
                throw new Error("Missing directory argument after --prepared");
            }
            preparedDirectory = value;
            continue;
        }
        selected.push(argument);
    }
    const requested = selected.length > 0 ? selected : ["settings"];
    for (const surface of requested)
    {
        if (!VERIFIERS[surface])
        {
            throw new Error("Usage: just verify-ui <surface...> (e.g. launcher conversation)");
        }
    }
    if (requested.length > 1 && requested.includes("markdown-performance"))
    {
        throw new Error("markdown-performance must run alone in production diagnostics-off mode.");
    }
    return { prepared: preparedDirectory, surfaces: requested };
}

function _isExecutableFile(path: string): boolean
{
    try
    {
        return existsSync(path) && statSync(path).size > 0;
    }
    catch
    {
        return false;
    }
}

function _resolveAgentBrowser(launcherPath: string): string[]
{
    const packageRoot = dirname(dirname(launcherPath));
    let archKey: string | null = null;
    if (process.arch === "x64")
    {
        archKey = "x64";
    }
    else if (process.arch === "arm64")
    {
        archKey = "arm64";
    }
    if (!archKey)
    {
        return ["bun", launcherPath];
    }
    let candidates: string[] = [];
    let packageNames: string[] = [];
    let packageFile = "";
    if (process.platform === "darwin")
    {
        candidates = [`agent-browser-darwin-${archKey}`];
        packageNames = [`@agent-browser/cli-darwin-${archKey}`];
        packageFile = "agent-browser";
    }
    else if (process.platform === "win32")
    {
        candidates = archKey === "arm64"
            ? ["agent-browser-win32-arm64.exe", "agent-browser-win32-x64.exe"]
            : ["agent-browser-win32-x64.exe"];
        packageNames = ["@agent-browser/cli-win32-x64-msvc"];
        packageFile = "agent-browser.exe";
    }
    else if (process.platform === "linux")
    {
        candidates = [`agent-browser-linux-${archKey}`, `agent-browser-linux-musl-${archKey}`];
        packageNames = [`@agent-browser/cli-linux-${archKey}-gnu`, `@agent-browser/cli-linux-${archKey}-musl`];
        packageFile = "agent-browser";
    }
    for (const name of candidates)
    {
        const candidate = join(packageRoot, "bin", name);
        if (_isExecutableFile(candidate))
        {
            return [candidate];
        }
    }
    const require = createRequire(join(packageRoot, "package.json"));
    for (const packageName of packageNames)
    {
        try
        {
            const manifest = require.resolve(`${packageName}/package.json`);
            const candidate = join(dirname(manifest), "bin", packageFile);
            if (_isExecutableFile(candidate))
            {
                return [candidate];
            }
        }
        catch
        {
            // Try remaining platform candidates before falling back to the JS wrapper.
        }
    }
    return ["bun", launcherPath];
}

async function _runSurface(selected: string, browser: BrowserCommand, baseUrl: string, output: string): Promise<void>
{
    const started = performance.now();
    await browser("set", "media", "light", "no-preference");
    const renderSurface = selected === "markdown-performance" ? "markdown" : selected;
    await browser(
        "open",
        `${baseUrl}?surface=${
            selected.startsWith("conversation") || selected === "providers" || selected === "composer"
                ? "launcher"
                : renderSurface
        }&syntax=on`
    );
    await browser("set", "viewport", ...(selected === "settings" ? ["920", "680"] : ["760", "520"]));
    await browser("eval", "document.fonts.ready.then(() => true)");
    if (selected === "syntax")
    {
        await browser("wait", "--fn", "window.syntaxReady === true");
        await browser("eval", "window.prepareSyntaxInteraction().then(() => true)");
    }
    for (const theme of ["light", "dark"])
    {
        await browser("set", "media", theme);
        await browser("snapshot", "-i");
        await browser("screenshot", join(output, `${selected}-${theme}.png`));
    }
    const verify = VERIFIERS[selected];
    if (!verify)
    {
        throw new Error(`Unknown verification surface: ${selected}`);
    }
    await verify(browser, output);
    await browser(
        "eval",
        "(() => { if (window.verificationErrors?.length) throw new Error(window.verificationErrors.join('\\n')); return true; })()"
    );
    await browser("errors");
    await browser(
        "eval",
        `({ userAgent: navigator.userAgent, width: innerWidth, height: innerHeight, scale: devicePixelRatio, visibility: document.visibilityState, reducedMotion: matchMedia('(prefers-reduced-motion: reduce)').matches })`
    );
    if (selected === "settings" || selected === "launcher")
    {
        for (const state of ["empty", "loading", "failure"])
        {
            await browser("open", `${baseUrl}?surface=${selected}&state=${state}`);
            if (state === "failure")
            {
                await browser("wait", "[role=alert]");
            }
            else if (state === "loading")
            {
                await browser("wait", "[role=status]");
            }
            else if (selected === "settings")
            {
                await browser(
                    "wait",
                    "--fn",
                    "document.querySelector('[aria-label=\"Settings content\"]')?.getAttribute('aria-busy') === 'false'"
                );
            }
            else
            {
                await browser("wait", "--text", "No results");
            }
            await browser("screenshot", join(output, `${selected}-${state}.png`));
            await browser(
                "eval",
                "(() => { if (window.verificationErrors.length) throw new Error(window.verificationErrors.join('; ')); return true; })()"
            );
        }
    }
    console.log(`[ui] ${selected} passed in ${((performance.now() - started) / 1000).toFixed(1)}s`);
}

async function _verify(requestedSurfaces: string[], dist: string): Promise<void>
{
    let cancelled = false;
    const interrupt = () =>
    {
        cancelled = true;
    };
    const control = createInterface({ input: process.stdin });
    control.on("line", value =>
    {
        if (value === "shutdown")
        {
            interrupt();
        }
    });
    control.on("close", interrupt);
    process.on("SIGINT", interrupt);
    process.on("SIGTERM", interrupt);
    const session = `nanika-ui-${process.pid}-${Date.now()}`;
    const output = join(root, "target/verification/ui", session);
    await mkdir(output, { recursive: true });
    const config = join(output, "browser.json");
    await Bun.write(config, JSON.stringify({ headed: false, engine: "chrome", hideScrollbars: false }));
    const server = Bun.serve({
        hostname: "127.0.0.1",
        port: 0,
        async fetch(request)
        {
            const pathname = decodeURIComponent(new URL(request.url).pathname);
            const file = resolve(dist, `.${pathname === "/" ? "/index.html" : pathname}`);
            if (!file.startsWith(`${dist}${sep}`))
            {
                return new Response(null, { status: 403 });
            }
            const content = Bun.file(file);
            return await content.exists() ? new Response(content) : new Response(null, { status: 404 });
        }
    });
    const launcher = fileURLToPath(import.meta.resolve("agent-browser/bin/agent-browser.js"));
    const executable = _resolveAgentBrowser(launcher);
    const command = [
        ...executable,
        "--config",
        config,
        "--session",
        session,
        "--headed",
        "false"
    ];
    const environment = {
        ...Object.fromEntries(
            Object.keys(process.env).filter(key => key.startsWith("AGENT_BROWSER_")).map(key => [key, undefined])
        ),
        AGENT_BROWSER_HEADED: "false",
        AGENT_BROWSER_AUTO_CONNECT: "false",
        AGENT_BROWSER_CDP: undefined,
        AGENT_BROWSER_PROVIDER: undefined,
        AGENT_BROWSER_DEFAULT_TIMEOUT: "15000"
    };
    // The session owns the daemon across CLI invocations, not each individual command.
    const browser = async (...args: string[]): Promise<void> =>
    {
        if (cancelled)
        {
            throw new Error("UI verification cancelled");
        }
        const child = Bun.spawn([...command, ...args], {
            cwd: root,
            env: { ...process.env, ...environment },
            windowsHide: true,
            stdin: "ignore",
            stdout: "inherit",
            stderr: "inherit"
        });
        if (await child.exited !== 0)
        {
            throw new Error(`agent-browser ${args[0]} failed`);
        }
    };
    const failures: unknown[] = [];
    try
    {
        for (const selected of requestedSurfaces)
        {
            await _runSurface(selected, browser, server.url.href, output);
        }
        console.log(`UI verification artifacts: ${output}`);
    }
    catch (error)
    {
        failures.push(error);
        try
        {
            await browser("screenshot", join(output, "failure.png"));
            await browser("snapshot", "-i");
            await browser("errors");
        }
        catch (captureError)
        {
            failures.push(captureError);
        }
    }
    finally
    {
        // Cleanup must still run when the shared command runner has been cancelled.
        try
        {
            const close = Bun.spawnSync([...command, "close"], {
                env: { ...process.env, ...environment },
                timeout: 15_000,
                windowsHide: true
            });
            if (!close.success)
            {
                failures.push(
                    new Error(`Could not close owned browser session ${session}: ${close.stderr.toString()}`)
                );
            }
        }
        catch (error)
        {
            failures.push(error);
        }
        finally
        {
            await server.stop(true);
            process.removeListener("SIGINT", interrupt);
            process.removeListener("SIGTERM", interrupt);
            control.removeAllListeners();
            control.close();
        }
    }
    if (failures.length)
    {
        throw new AggregateError(failures, "UI verification failed");
    }
}
