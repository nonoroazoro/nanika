// Inject the camera readout and flight controls only in the local preview.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname } from "node:path";

const site = new URL("../../apps/website/", import.meta.url);
const mime = { ".js": "text/javascript", ".css": "text/css", ".png": "image/png", ".svg": "image/svg+xml", ".mp3": "audio/mpeg", ".html": "text/html" };

createServer(async (req, res) =>
{
    const { pathname } = new URL(req.url, "http://localhost");
    const path = pathname === "/" ? "index.html" : pathname.slice(1);
    if (!/^[\w./-]+$/.test(path) || path.includes("..") || path.startsWith("/"))
    {
        res.writeHead(404).end();
        return;
    }
    try
    {
        const file = path === "destinations.js" ? new URL(path, import.meta.url) : new URL(path, site);
        const data = await readFile(file);
        res.writeHead(200, { "Content-Type": mime[extname(path)] ?? "application/octet-stream", "Cache-Control": "no-store" });
        if (path === "src/main.js")
        {
            res.end(data.toString()
                .replace('"./rift/rift.js"', '"../destinations.js"')
                .replace("createRift(skyUniforms.uTime)", "createRift(skyUniforms.uTime, camCtrl)"));
        }
        else
        { res.end(data); }
    }
    catch
    {
        res.writeHead(404).end();
    }
}).listen(4173, "127.0.0.1", () => console.log("Preview listening on http://127.0.0.1:4173/"));
