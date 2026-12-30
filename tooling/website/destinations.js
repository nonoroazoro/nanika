import { createRift as makeRift } from "./src/rift/rift.js";

const debugEnabled = false;
const key = "nanika-rift-controls";
const replayTime = 9.02;

/**
 * Keep the camera and warmed shader programs between local previews.
 * @param clock Shared scene time, in seconds.
 * @param camera Live orbit controller, after camera damping.
 */
export function createRift(clock, camera)
{
    const rift = makeRift(clock);
    if (!debugEnabled)
    { return rift; }
    const panel = document.createElement("section");
    panel.id = "horizon-preview";
    panel.lang = "en";
    panel.setAttribute("aria-label", "Dying Sun · Warp Preview");
    const css = document.createElement("style");
    css.textContent = `
      #horizon-preview {position:fixed;left:14px;bottom:15px;display:grid;grid-template-columns:repeat(3,1fr);
        max-height:90dvh;overflow:auto;background:#080d22ed;border:1px solid #d5bd805e;border-radius:8px;
        padding:4px;gap:3px;box-shadow:0 3px 20px #0005;font:500 13px/1.2 system-ui,sans-serif;color:#d9def1}
      #horizon-preview button,#horizon-preview summary {font:inherit;cursor:pointer;border:1px solid transparent;
        border-radius:4px;padding:7px 10px;color:inherit;background:none;white-space:nowrap}
      #horizon-preview button:hover,#horizon-preview summary:hover {background:#ffffff18}
      #horizon-preview button[aria-pressed=true] {border-color:#ffda89;color:#ffda89;background:#ffffff12}
      #horizon-preview :focus-visible {outline:2px solid white;outline-offset:-1px}
      #horizon-preview details {grid-column:1/-1}
      #horizon-preview > output {grid-column:1/-1;min-width:14em;padding:5px 8px;text-align:left;
        color:#cfd9ef;background:#ffffff09;border-radius:4px;white-space:nowrap}
      #horizon-preview summary {color:#ffda89}
      #horizon-preview label {display:grid;grid-template-columns:5.8em 1fr 3.5em;align-items:center;margin:6px;gap:6px}
      #horizon-preview output {text-align:right;font-variant-numeric:tabular-nums}
      #horizon-preview input {width:min(112px, 30vw);accent-color:#ffda89}
      @media(max-width:800px) {
        #horizon-preview {bottom:4px;left:5px;padding:2px;gap:1px;font-size:12px}
        #horizon-preview button,#horizon-preview summary {padding:5px}
      }
    `;
    document.head.append(css);
    document.body.append(panel);
    const zoom = document.createElement("output");
    zoom.setAttribute("aria-live", "off");
    zoom.title = "Camera distance · Relative zoom";
    panel.append(zoom);
    let lastDistance = -1;
    let lastBase = -1;
    const motion = rift.motion;
    let pausedAt = null;
    const hold = button(panel, "Freeze", () =>
    {
        if (pausedAt !== null)
        { play(pausedAt); }
        else
        { pause(motion.launch); }
    });
    let start = 0;
    let now = 0;
    function play(from)
    {
        pausedAt = null;
        start = clock.value - from;
        hold.textContent = "Freeze";
        hold.setAttribute("aria-pressed", "false");
    }
    function button(parent, label, action)
    {
        const node = document.createElement("button");
        node.textContent = label;
        node.onclick = action;
        parent.append(node);
        return node;
    }
    const settings = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = "Dying Sun · Tuning";
    settings.append(summary);
    panel.append(settings);
    const controls = [];
    const shapes = document.createElement("div");
    function range(label, target, prop, min, max, step, unit, replayFrom, toggleParent = null)
    {
        const row = document.createElement("label");
        const input = document.createElement("input");
        const value = document.createElement("output");
        input.type = "range";
        input.min = min;
        input.max = max;
        input.step = step;
        input.setAttribute("aria-label", label);
        const initial = target[prop];
        const id = [key, prop, label, initial].join(":");
        const saved = sessionStorage.getItem(id);
        function replayIfNeeded()
        {
            if (pausedAt !== null)
            { return; }
            if (prop === "shift" || now < motion.impact || now > motion.launch)
            { play(10.08); }
        }
        let previous = initial;
        const toggle = toggleParent && button(toggleParent, label, () =>
        {
            set(target[prop] > 0 ? 0 : previous);
            replayIfNeeded();
        });
        function set(amount)
        {
            input.value = amount;
            target[prop] = input.valueAsNumber;
            value.textContent = input.value + unit;
            if (target[prop] > 0)
            { previous = target[prop]; }
            toggle?.setAttribute("aria-pressed", String(target[prop] > 0));
            sessionStorage.setItem(id, input.value);
        }
        input.oninput = () =>
        {
            set(input.valueAsNumber);
            // Compare spacing against the same fully open frame, including after departure.
            if (prop === "gap" && (pausedAt === null || pausedAt <= motion.impact || pausedAt >= motion.clear))
            {
                pause(motion.launch);
            }
        };
        input.onchange = () =>
        {
            if (replayFrom)
            { play(replayFrom()); }
            else
            { replayIfNeeded(); }
        };
        set(saved === null ? initial : Number(saved));
        row.append(label, input, value);
        settings.append(row);
        controls.push(() => set(initial));
        return set;
    }
    range("Gap", motion, "gap", 0.3, 1.65, 0.01, "");
    const duration = range("Open time", rift.motion, "duration", 0.3, 1.02, 0.01, "s", () => 10.08);
    const easing = range("Easing", rift.motion, "easing", 1, 2.4, 0.05, "", () => 10.08);
    const beforeLaunch = () => motion.launch - 0.23;
    range("Boost time", motion, "acceleration", 0.28, 0.85, 0.01, "s", beforeLaunch);
    range("Ring lead", motion, "lead", 0.08, 0.6, 0.01, "", beforeLaunch);
    range("Shear", rift.tear, "value", 0, 1.4, 0.05, "", null, panel);
    range("Drift", rift.instability, "value", 0, 1.6, 0.05, "", null, panel);
    range("Defocus", rift.defocus, "value", 0, 1.6, 0.05, "", null, panel);
    const newDepth = motion.depth;
    const newTaper = rift.taper.value;
    const depth = range("Arc depth", motion, "depth", 0.2, 0.39, 0.01, "");
    const taper = range("Taper", rift.taper, "value", 0, 0.9, 0.01, "");
    range("Rim", rift.rim, "value", 0, 1, 0.02, "");
    range("Star shift", motion, "shift", 0, 1.6, 0.05, "", null, shapes);
    button(shapes, "Original", () =>
    {
        depth(0.31);
        taper(0);
        if (pausedAt === null)
        { play(10.08); }
    });
    button(shapes, "Swept", () =>
    {
        depth(newDepth);
        taper(newTaper);
        if (pausedAt === null)
        { play(10.08); }
    });
    settings.append(shapes);
    button(settings, "Classic", () =>
    {
        duration(1.02);
        easing(1);
        play(10.08);
    });
    button(settings, "Rapid", () =>
    {
        duration(0.46);
        easing(1.75);
        play(10.08);
    });
    button(panel, "Reset", () =>
    {
        controls.forEach(reset => reset());
        play(replayTime);
    });
    function pause(at)
    {
        pausedAt = at;
        hold.textContent = "Resume";
        hold.setAttribute("aria-pressed", "true");
    }
    function scrub(label, startKey, durationKey)
    {
        const row = document.createElement("label");
        const seek = document.createElement("input");
        const readout = document.createElement("output");
        seek.type = "range";
        seek.min = 0;
        seek.max = 100;
        seek.step = 0.5;
        seek.setAttribute("aria-label", label);
        row.append(label, seek, readout);
        settings.append(row);
        seek.oninput = () => pause(motion[startKey] + ((motion[durationKey] * seek.valueAsNumber) / 100));
        return () =>
        {
            const progress = Math.max(0, Math.min(1, (now - motion[startKey]) / motion[durationKey]));
            const percent = Math.round(progress * 200) / 2;
            if (readout.value !== `${percent}%`)
            {
                seek.value = percent;
                readout.value = `${percent}%`;
            }
        };
    }
    const showOpening = scrub("Opening", "impact", "duration");
    const showLaunch = scrub("Flight", "launch", "acceleration");
    button(panel, "Replay", () => play(replayTime));
    const update = rift.update;
    rift.update = (t, opacity, wide) =>
    {
        const distance = Math.round(camera.dist * 100);
        if (distance !== lastDistance || camera.baseDist !== lastBase)
        {
            lastDistance = distance;
            lastBase = camera.baseDist;
            zoom.value = `Distance ${camera.dist.toFixed(2)}  ·  ${(camera.dist / camera.baseDist).toFixed(2)}×`;
        }
        now = pausedAt ?? (t - start);
        if (settings.open)
        {
            showOpening();
            showLaunch();
        }
        if (now >= motion.end)
        {
            rift.root.visible = false;
            rift.warp.set(0, 0, 0, 0);
        }
        else
        { update(now, opacity, wide); }
    };
    return rift;
}
