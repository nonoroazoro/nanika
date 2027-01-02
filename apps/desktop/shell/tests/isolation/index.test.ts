import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { expect, test } from "vitest";

test("Isolation, build manifest, Rust invoke_handler and generated CommandContract share one command set", () =>
{
    const shell = new URL("../../", import.meta.url);
    const manifestSource = readFileSync(new URL("src/ipc/command_manifest.rs", shell), "utf8");
    const manifestBody = manifestSource.match(/\$callback!\(([\s\S]*?)\)/)?.[1];
    expect(manifestBody).toBeDefined();
    const commands = [...(manifestBody ?? "").matchAll(/([a-z_]+)/g)].map(match => match[1]);
    expect(commands).toContain("read_context_menu");

    const buildSource = readFileSync(new URL("build.rs", shell), "utf8");
    expect(buildSource).toContain('include!("src/ipc/command_manifest.rs")');

    const ipcSource = readFileSync(new URL("src/ipc/mod.rs", shell), "utf8");
    expect(ipcSource).toContain("for_each_shell_command!(build_invoke_handler)");

    const isolationSource = readFileSync(new URL("isolation/index.js", shell), "utf8");
    const window: { __TAURI_ISOLATION_HOOK__?: (message: unknown) => unknown; } = {};
    runInNewContext(isolationSource, { window });
    const hook = window.__TAURI_ISOLATION_HOOK__;
    if (!hook)
    {
        throw new Error("Isolation hook was not installed");
    }

    const contractSource = readFileSync(new URL("../frontend/src/generated/CommandContract.ts", shell), "utf8");
    const contractBody = contractSource.match(/export interface CommandContract\s*\{([\s\S]*?)\n\}/)?.[1];
    expect(contractBody).toBeDefined();
    const contractCommands = [...(contractBody ?? "").matchAll(/^ {4}([a-z_]+):/gm)].map(match => match[1]);
    expect(new Set(contractCommands)).toEqual(new Set(commands));

    for (const cmd of commands)
    {
        const payload = cmd === "open_local_file"
            ? { request: { sessionId: 1, target: "/tmp/test.md" } }
            : {};
        const message = { cmd, payload };
        expect(hook(message)).toBe(message);
    }
    for (
        const payload of [
            null,
            {},
            { target: "/tmp/test.md" },
            { request: null },
            { request: [] },
            { request: { sessionId: 0, target: "/tmp/test.md" } },
            { request: { sessionId: -1, target: "/tmp/test.md" } },
            { request: { sessionId: 1.5, target: "/tmp/test.md" } },
            { request: { sessionId: "1", target: "/tmp/test.md" } },
            { request: { sessionId: 1, target: "" } },
            { request: { sessionId: 1, target: "/tmp/a\nb" } },
            { request: { sessionId: 1, target: "a".repeat(4097) } },
            { request: { sessionId: 1, target: "/tmp/a.md", extra: 1 } }
        ]
    )
    {
        expect(() => hook({ cmd: "open_local_file", payload })).toThrow();
    }
    expect(() => hook({ cmd: "verification_report", payload: {} })).toThrow("Blocked IPC command");
    expect(() => hook({ cmd: "unknown", payload: {} })).toThrow("Blocked IPC command");
    expect(() => hook({ cmd: "read_context_menu", payload: null })).toThrow("Blocked malformed IPC payload");
});

test("both product windows can read localization through their session-authorized command", () =>
{
    const shell = new URL("../../", import.meta.url);
    for (const surface of ["launcher", "settings"])
    {
        const capability = JSON.parse(readFileSync(new URL(`capabilities/${surface}.json`, shell), "utf8")) as {
            permissions: string[];
            windows: string[];
        };
        expect(capability.windows).toEqual([surface]);
        expect(capability.permissions).toContain("allow-read-localization-resources");
    }
});

test("only the launcher can request its retained startup diagnostic and open local files", () =>
{
    const shell = new URL("../../", import.meta.url);
    for (const surface of ["launcher", "settings"])
    {
        const capability = JSON.parse(readFileSync(new URL(`capabilities/${surface}.json`, shell), "utf8")) as {
            permissions: string[];
        };
        expect(capability.permissions.includes("allow-read-startup-diagnostic")).toBe(surface === "launcher");
        expect(capability.permissions.includes("allow-open-local-file")).toBe(surface === "launcher");
    }
});

test("Markdown URL opener crosses isolation without admitting file or executable access", () =>
{
    const source = readFileSync(new URL("../../isolation/index.js", import.meta.url), "utf8");
    const window: { __TAURI_ISOLATION_HOOK__?: (message: unknown) => unknown; } = {};
    runInNewContext(source, { window });
    const hook = window.__TAURI_ISOLATION_HOOK__;
    if (!hook)
    {
        throw new Error("Missing isolation hook");
    }
    for (const url of ["https://example.com", "http://127.0.0.1:1234/opened", "mailto:user@example.com"])
    {
        const message = { cmd: "plugin:opener|open_url", payload: { url } };
        expect(hook(message)).toBe(message);
    }
    for (
        const payload of [
            null,
            {},
            { url: "file:///tmp/test" },
            { url: "javascript:alert(1)" },
            { url: "https://example.com", with: "sh" }
        ]
    )
    {
        expect(() => hook({ cmd: "plugin:opener|open_url", payload })).toThrow();
    }
    expect(() => hook({ cmd: "plugin:opener|open_path", payload: { path: "/tmp/test" } })).toThrow(
        "Blocked IPC command"
    );
});

test("raw Tauri event subscriptions and arbitrary file reads are blocked by isolation", () =>
{
    const source = readFileSync(new URL("../../isolation/index.js", import.meta.url), "utf8");
    const window: { __TAURI_ISOLATION_HOOK__?: (message: unknown) => unknown; } = {};
    runInNewContext(source, { window });
    const hook = window.__TAURI_ISOLATION_HOOK__;
    if (!hook)
    {
        throw new Error("Missing isolation hook");
    }
    const payload = { event: "tauri://drag-drop", target: { kind: "Webview", label: "launcher" }, handler: 1 };
    expect(() => hook({ cmd: "plugin:event|listen", payload })).toThrow("Blocked IPC command");
    expect(() => hook({ cmd: "plugin:event|unlisten", payload: { event: payload.event, eventId: 1 } })).toThrow(
        "Blocked IPC command"
    );
    expect(() => hook({ cmd: "plugin:event|emit", payload })).toThrow("Blocked IPC command");
    expect(() => hook({ cmd: "read_composer_files", payload: { paths: ["/etc/hosts"] } })).toThrow(
        "Blocked IPC command"
    );
});

test("onboarding has a dedicated window with only shortcut setup capabilities", () =>
{
    const shell = new URL("../../", import.meta.url);
    const capability = JSON.parse(readFileSync(new URL("capabilities/onboarding.json", shell), "utf8")) as {
        permissions: string[];
        windows: string[];
    };
    expect(capability.windows).toEqual(["onboarding"]);
    expect(capability.permissions.toSorted()).toEqual([
        "allow-cancel-onboarding",
        "allow-complete-onboarding",
        "allow-present-onboarding",
        "allow-read-onboarding"
    ]);
    const config = JSON.parse(readFileSync(new URL("tauri.conf.json", shell), "utf8")) as {
        app: { windows: Array<{ create: boolean; label: string; url: string; visible: boolean; }>; };
    };
    for (const window of config.app.windows)
    {
        expect(window).toMatchObject({ create: false, skipTaskbar: window.label !== "onboarding" });
    }
    expect(config.app.windows.find(window => window.label === "onboarding")).toMatchObject({
        url: "index.html?surface=onboarding",
        create: false,
        alwaysOnTop: false,
        visibleOnAllWorkspaces: true,
        minimizable: false,
        closable: true,
        visible: false
    });
});
