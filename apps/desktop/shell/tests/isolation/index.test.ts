import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { expect, test } from "vitest";

test("Isolation accepts every registered shell command and rejects unknown commands", () =>
{
    const shell = new URL("../../", import.meta.url);
    const source = readFileSync(new URL("isolation/index.js", shell), "utf8");
    const build = readFileSync(new URL("build.rs", shell), "utf8");
    const registered = build.match(/const COMMANDS:[^=]+=[\s\S]*?\[([\s\S]*?)\];/)?.[1];
    expect(registered).toBeDefined();
    const window: { __TAURI_ISOLATION_HOOK__?: (message: unknown) => unknown; } = {};
    runInNewContext(source, { window });
    const hook = window.__TAURI_ISOLATION_HOOK__;
    if (!hook)
    {
        throw new Error("Isolation hook was not installed");
    }
    const commands = [...(registered ?? "").matchAll(/"([a-z_]+)"/g)].map(match => match[1]);
    expect(commands).toContain("read_context_menu");
    const application = readFileSync(new URL("src/lib.rs", shell), "utf8");
    const handlers = application.match(/generate_handler!\[([\s\S]*?)\]/)?.[1];
    expect(handlers).toBeDefined();
    expect(new Set(handlers?.split(",").map(command => command.trim()).filter(Boolean))).toEqual(new Set(commands));
    for (const cmd of commands)
    {
        const message = { cmd, payload: {} };
        expect(hook(message)).toBe(message);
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

test("only the launcher can request its retained startup diagnostic", () =>
{
    const shell = new URL("../../", import.meta.url);
    for (const surface of ["launcher", "settings"])
    {
        const capability = JSON.parse(readFileSync(new URL(`capabilities/${surface}.json`, shell), "utf8")) as {
            permissions: string[];
        };
        expect(capability.permissions.includes("allow-read-startup-diagnostic")).toBe(surface === "launcher");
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
        const payload of [null, {}, { url: "file:///tmp/test" }, { url: "javascript:alert(1)" }, {
            url: "https://example.com",
            with: "sh"
        }]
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
