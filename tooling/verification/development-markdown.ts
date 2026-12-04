import "../runtime.ts";

import { mkdir } from "node:fs/promises";
import { createServer } from "vite";
const root = process.cwd();
const out = `${root}/target/history-reload/run-${Date.now()}`;
await mkdir(out, { recursive: true });
// Isolate optimizer state: a warm cache would hide the first-history-load regression.
const session = `nanika-cold-${Date.now()}`;
const config = `${out}/browser.json`;
await Bun.write(config, JSON.stringify({ headed: false, engine: "chrome" }));
const server = await createServer({
    configFile: `${root}/apps/desktop/frontend/vite.config.ts`,
    cacheDir: `${out}/cache`,
    server: { host: "127.0.0.1", port: 0, strictPort: false, open: false },
    plugins: [{
        name: "cold-worker-fixture",
        configureServer(devServer)
        {
            devServer.middlewares.use((req, res, next) =>
            {
                if (req.url !== "/cold-worker")
                {
                    next();
                    return;
                }
                res.setHeader("Content-Type", "text/html");
                res.end(
                    `<html><body>Cold Worker verification<script type="module" src="/@vite/client"></script><script>window.documentToken=crypto.randomUUID();window.runMarkdown=()=>{const w=new Worker('/src/markdown/worker.ts',{type:'module'});w.onmessage=e=>{window.result=e.data;w.terminate()};w.postMessage({id:1,source:'# Restored history\\n\\n**bold** &amp;',streaming:false})};</script></body></html>`
                );
            });
        }
    }]
});
await server.listen();
const address = server.httpServer?.address();
if (!address || typeof address === "string")
{
    throw new Error("Missing development server address");
}
const port = address.port;

try
{
    await _browser("open", `http://127.0.0.1:${port}/cold-worker`);
    await _browser("wait", "2000");
    await _browser("eval", 'sessionStorage.setItem("before",window.documentToken); window.runMarkdown(); true');
    await _browser("wait", "3000");
    await _browser(
        "eval",
        'if(sessionStorage.getItem("before")!==window.documentToken) throw Error("Cold Markdown load reloaded the document"); if(!JSON.stringify(window.result).includes("strong")) throw Error("Worker failed to render"); true'
    );
    await Bun.write(
        `${out}/report.json`,
        JSON.stringify(
            {
                passed: true,
                scenario:
                    "First Markdown Worker load with a fresh Vite cache preserves the document and renders strong emphasis"
            },
            null,
            2
        )
    );
}
finally
{
    try
    {
        await _browser("close");
    }
    finally
    {
        await server.close();
    }
    console.log(out);
}

async function _browser(...args: string[])
{
    const p = Bun.spawn([
        "bun",
        `${root}/node_modules/agent-browser/bin/agent-browser.js`,
        "--config",
        config,
        "--session",
        session,
        "--headed",
        "false",
        ...args
    ], { stdout: "inherit", stderr: "inherit" });
    if (await p.exited)
    {
        throw Error(`${args[0]} failed`);
    }
}
