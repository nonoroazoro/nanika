(() =>
{
    const scenario = location.search.slice(1);
    const downloads = [];
    const dmg = "https://github.com/nonoroazoro/nanika/releases/download/v1.0.0/Nanika-1.0.0-macos-arm64.dmg";
    const zip = "https://github.com/nonoroazoro/nanika/releases/download/v1.0.0/Nanika-1.0.0-windows-x64.zip";
    const reduced = scenario === "reduced";
    const audioRequests = [];
    if (scenario === "idle")
    { localStorage.setItem("nanika-site-muted", "1"); }
    const fetchResource = window.fetch.bind(window);
    window.open = url => downloads.push(url);
    Object.defineProperty(navigator, "userAgent", { value: reduced ? "Windows NT 10.0" : "Macintosh" });
    const media = window.matchMedia.bind(window);
    window.matchMedia = query => (query.includes("prefers-reduced-motion") ? media(reduced ? "all" : "not all") : media(query));
    window.fetch = (input, options) =>
    {
        const url = String(input.url || input);
        if (url.includes("/assets/audio/"))
        { audioRequests.push(url); }
        if (url.startsWith("https://api.github.com/"))
        {
            return Promise.resolve(Response.json({
                assets: [dmg.replace("arm64", "x64"), zip.replace("x64", "arm64"), dmg, zip].map(path => ({ name: path.split("/").pop(), browser_download_url: path }))
            }));
        }
        if (scenario === "idle" && url.endsWith("idle-loop.vrma"))
        { return Promise.resolve(new Response("", { status: 404 })); }
        return fetchResource(input, options);
    };

    function checkStage()
    {
        const stage = document.querySelector("body > canvas#stage:only-child");
        check(stage && !document.body.textContent.trim(), "unexpected content outside the canvas");
        check(stage.clientWidth === innerWidth && stage.clientHeight === innerHeight, "canvas does not fill the viewport");
        return stage;
    }

    document.addEventListener("readystatechange", () =>
    {
        if (document.readyState === "interactive")
        { checkStage(); }
    });

    function check(ok, message)
    {
        if (!ok)
        { throw new Error(message); }
    }

    function fail(error)
    {
        fetchResource(`/result?error=${encodeURIComponent(`${scenario || "normal"} ${error}`)}`, { method: "POST" });
    }

    window.addEventListener("error", event => fail(event.message));
    window.addEventListener("unhandledrejection", event => fail(event.reason));
    window.addEventListener("load", () => run().catch(fail));

    async function run()
    {
        const stage = checkStage();
        const frame = () => new Promise(requestAnimationFrame);
        const pointer = (type, clientX = innerWidth / 2, clientY = innerHeight * 0.79) => stage.dispatchEvent(new PointerEvent(`pointer${type}`, {
            bubbles: true,
            pointerId: 1,
            pointerType: "mouse",
            clientX,
            clientY
        }));
        const expected = reduced ? zip : dmg;
        await frame();
        if (stage.hasAttribute("aria-busy"))
        {
            pointer("down");
            pointer("up");
            check(downloads.length === 0, "hidden download activated during entrance");
            while (stage.hasAttribute("aria-busy"))
            { await frame(); }
        }
        pointer("down");
        pointer("cancel");
        check(downloads.length === 0, "cancel activated a link");
        stage.dispatchEvent(new PointerEvent("pointerdown", {
            pointerId: 1,
            pointerType: "mouse",
            clientX: 100,
            clientY: 125
        }));
        window.dispatchEvent(new Event("blur"));
        window.dispatchEvent(new Event("focus"));
        if (!reduced)
        {
            await frame();
            await frame();
            const sample = document.createElement("canvas");
            const ctx = sample.getContext("2d");
            ctx.drawImage(stage, 0, 0, 300, 150);
            const pixels = ctx.getImageData(0, 0, 300, 150).data;
            check(pixels.some((v, i) => i % 4 === 0 && v > 150), "blank scene after blur");
        }
        pointer("down");
        pointer("up");
        check(downloads.length === 1 && downloads[0] === expected, "wrong canvas download after blur");
        pointer("down", innerWidth / 2, innerHeight * 0.867);
        pointer("up", innerWidth / 2, innerHeight * 0.867);
        check(downloads[1] === "https://github.com/nonoroazoro/nanika/releases/latest", "wrong latest release link");
        const lang = document.documentElement.lang;
        const unit = innerHeight / (18 * Math.tan(Math.PI / 8));
        pointer("down", innerWidth - (2.12 * unit), 0.52 * unit);
        pointer("up", innerWidth - (2.12 * unit), 0.52 * unit);
        check(document.documentElement.lang !== lang, "canvas language control failed");
        if (reduced)
        {
            check(audioRequests.length === 0, "reduced motion fetched audio assets");
        }
        if (scenario === "idle")
        {
            check(audioRequests.length === 0, "persisted mute fetched audio assets");
            pointer("down", innerWidth - (2.82 * unit), 0.52 * unit);
            pointer("up", innerWidth - (2.82 * unit), 0.52 * unit);
            check(localStorage.getItem("nanika-site-muted") === "0", "canvas sound control failed");
            check(audioRequests.length > 0, "unmuting did not start audio loading");
        }
        checkStage();
        if (scenario === "idle")
        { await fetchResource("/result", { method: "POST" }); }
        else
        { location.search = reduced ? "idle" : "reduced"; }
    }
})();
