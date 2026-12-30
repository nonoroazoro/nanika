import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

import { createWheelZoom, zoomStops } from "../../apps/website/src/camera/motion.js";

// Replay wheel samples with their original spacing, independent of how fast
// a headless browser can render the camera transition.
const { detail, far } = zoomStops(16 / 9);
const portrait = zoomStops(9 / 16);
assert.ok(portrait.detail > detail && portrait.far > far && portrait.detail < portrait.far);
const zoom = createWheelZoom(detail);
let target = 13;
let at = 0;
for (const delta of [...Array(50).fill(160), 115, 64, 42, 18, 12, 8, 6, 3, 1])
{
    at += 12;
    target = zoom(target, far, delta, at);
    assert.ok(target <= detail, "long wheel gesture skipped the detail view");
}
assert.equal(target, detail);
assert.equal(zoom(detail, far, 450, at + 16), far, "new stroke lost in the momentum tail");
assert.equal(zoom(far, far, -4000, at + 32), detail, "inward zoom skipped the detail view");
assert.equal(zoom(detail, far, 450, at + 40), far, "direction change was blocked");
assert.equal(zoom(far, far, -4000, at + 56), detail);
assert.ok(zoom(detail, far, -10, at + 176) < detail, "fresh wheel gesture was blocked");

const site = fileURLToPath(new URL("../../apps/website/", import.meta.url));
const html = await readFile(join(site, "index.html"), "utf8");
const profile = await mkdtemp(join(tmpdir(), "nanika-site-"));
const chrome = process.env.CHROME_BIN || (process.platform === "darwin"
    ? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    : "google-chrome");
const mime = { ".js": "text/javascript", ".css": "text/css", ".png": "image/png", ".svg": "image/svg+xml", ".mp3": "audio/mpeg" };
const result = Promise.withResolvers();
let scenario;
let startedAt;

// Each probe navigates to the next scenario only after its assertions pass.
function scenarioTiming()
{
    return `${scenario} (${Math.round(performance.now() - startedAt)} ms)`;
}

// Serve the actual Pages tree under a project prefix. Probes never enter the deployment artifact.
const server = createServer(async (req, res) =>
{
    const url = new URL(req.url, "http://localhost");
    if (url.pathname === "/result" && req.method === "POST")
    {
        res.end();
        const error = url.searchParams.get("error");
        if (error)
        { result.reject(new Error(error)); }
        else
        {
            console.log(`Website smoke: passed ${scenarioTiming()}`);
            result.resolve();
        }
        return;
    }
    const path = url.pathname.slice("/nanika/".length);
    if (!url.pathname.startsWith("/nanika/") || !/^[\w./-]*$/.test(path) || path.includes(".."))
    {
        res.writeHead(404).end();
        return;
    }
    if (!path)
    {
        if (scenario)
        { console.log(`Website smoke: passed ${scenarioTiming()}`); }
        scenario = url.search.slice(1) || "normal";
        startedAt = performance.now();
        console.log(`Website smoke: ${scenario} started`);
        res.setHeader("Content-Type", "text/html");
        res.end(html.replace("<head>", '<head><script src="probe.js"></script>'));
        return;
    }
    try
    {
        const file = path === "probe.js" ? new URL("./probe.js", import.meta.url) : join(site, path);
        // Leave the initial HTML on screen before the entry module can run.
        if (path === "src/main.js")
        {
            await new Promise(resolve =>
            {
                setTimeout(resolve, 350);
            });
        }
        const content = await readFile(file);
        res.setHeader("Content-Type", mime[extname(path)] ?? "application/octet-stream");
        res.end(content);
    }
    catch
    {
        res.writeHead(404).end();
    }
});
await new Promise(resolve =>
{
    server.listen(0, "127.0.0.1", resolve);
});
const browser = spawn(chrome, [
    "--headless",
    "--no-first-run",
    "--enable-unsafe-swiftshader",
    "--window-size=1280,800",
    ...(process.platform === "linux" && process.env.CI
        ? ["--no-sandbox", "--disable-dev-shm-usage", "--use-gl=angle", "--use-angle=swiftshader"]
        : []),
    `--user-data-dir=${profile}`,
    `http://127.0.0.1:${server.address().port}/nanika/`
], { stdio: ["ignore", "ignore", "pipe"] });
let diagnostics = "";
browser.stderr.setEncoding("utf8");
browser.stderr.on("data", chunk =>
{
    diagnostics = (diagnostics + chunk).slice(-4096);
});
browser.once("error", result.reject);
const exited = new Promise(resolve =>
{
    browser.once("close", (code, signal) => resolve(signal || `code ${code}`));
});
exited.then(reason => result.reject(new Error(`${chrome} exited early (${reason})\n${diagnostics}`)));
// Allow for variable SwiftShader rendering times across all three scenarios on CI.
const timeoutSeconds = 120;
const timer = setTimeout(() =>
{
    const phase = scenario ? scenarioTiming() : "Chrome startup";
    result.reject(new Error(`Website smoke test timed out after ${timeoutSeconds} s during ${phase}\n${diagnostics}`));
}, timeoutSeconds * 1000);
try
{
    await result.promise;
    console.log("Website smoke passed");
}
finally
{
    clearTimeout(timer);
    browser.kill();
    await exited;
    server.close();
    await rm(profile, { recursive: true, force: true, maxRetries: 3 });
}
