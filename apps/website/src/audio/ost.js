const MUTE_STORAGE_KEY = "nanika-site-muted";

/**
 * Two production soundtrack suites. Each page load randomly selects one suite,
 * playing its 5 diegetic megastructure stems synchronized to the initial 14.48s
 * warp sequence while seamlessly looping the foundational theme OST for as long
 * as the visitor stays on the page.
 */
const OST_TRACKS = [
  {
    id: "cathedral",
    ostSrc: "./assets/audio/cathedral/ost.mp3",
    ostGain: 0.72,
    loopStart: 2.64,
    loopEnd: 24.3801,
    stems: [
      { key: "megastructure", src: "./assets/audio/cathedral/megastructure.mp3", startAt: 7.95, gain: 0.78 },
      { key: "droplet", src: "./assets/audio/cathedral/droplet.mp3", startAt: 11.96, gain: 0.84 },
      { key: "aperture", src: "./assets/audio/cathedral/aperture.mp3", startAt: 13.16, gain: 0.78 },
      { key: "otherworld", src: "./assets/audio/cathedral/otherworld.mp3", startAt: 13.2, gain: 0.68 },
      { key: "warp", src: "./assets/audio/cathedral/warp.mp3", startAt: 13.98, gain: 0.84 }
    ]
  },
  {
    id: "aria",
    ostSrc: "./assets/audio/aria/ost.mp3",
    ostGain: 0.72,
    loopStart: 2.64,
    loopEnd: 23.7399,
    stems: [
      { key: "megastructure", src: "./assets/audio/aria/megastructure.mp3", startAt: 7.95, gain: 0.74 },
      { key: "droplet", src: "./assets/audio/aria/droplet.mp3", startAt: 11.96, gain: 0.84 },
      { key: "aperture", src: "./assets/audio/aria/aperture.mp3", startAt: 13.16, gain: 0.74 },
      { key: "otherworld", src: "./assets/audio/aria/otherworld.mp3", startAt: 13.2, gain: 0.68 },
      { key: "warp", src: "./assets/audio/aria/warp.mp3", startAt: 13.98, gain: 0.82 }
    ]
  }
];

const STEM_KEYS = ["megastructure", "droplet", "aperture", "otherworld", "warp"];

/**
 * Sample-accurate 6-track spatial Web Audio mixer locked to the 3D rift timeline.
 * Randomly selects one of the two soundtrack suites per page visit, loops the
 * foundational theme OST seamlessly after the megastructure departs, and persists
 * the user's mute preference in `localStorage`.
 * @param hooks Lifecycle callbacks (`onStateChange`).
 */
export function createOst({ onStateChange } = {}) {
  const AudioCtx = window.AudioContext || window.webkitAudioContext;
  const bufferCache = new Map();
  const inflightCache = new Map();

  const index = Math.random() < 0.5 ? 0 : 1;
  const suite = OST_TRACKS[index];
  let muted = _readInitialMuted();
  let ctx = null;
  let masterGain = null;
  let ostGain = null;
  let worldGain = null;
  let worldFilter = null;
  let worldPan = null;
  const stemGains = Object.create(null);

  let playing = false;
  let runId = 0;
  let tZeroCtx = 0;
  const scheduledKeys = new Set();
  const activeNodes = new Set();

  let lastSceneTime = 0;
  let lastActive = false;
  let lastWide = 0;
  let appliedWide = -1;
  let appliedPortal = -1;
  let lastStateSig = "";
  let unlockedOnGesture = false;
  let suiteLoadStarted = false;
  let everRunning = false;
  let intentionallySuspended = false;
  let resuming = false;
  let suspendTimer = 0;

  function _notify() {
    const ostLoaded = bufferCache.has(suite.ostSrc);
    const sig = `${muted}:${ctx?.state || "none"}:${ostLoaded}:${playing}:${intentionallySuspended}:${everRunning}:${lastActive}`;
    if (sig !== lastStateSig) {
      lastStateSig = sig;
      onStateChange?.();
    }
  }

  function _ensureContext() {
    if (ctx || !AudioCtx) return ctx;
    try {
      ctx = new AudioCtx({ latencyHint: "interactive" });
      masterGain = ctx.createGain();
      masterGain.gain.value = 0.0001;
      masterGain.connect(ctx.destination);

      // Bus 0: Non-diegetic foundational theme OST (constant perspective & seamless loop).
      ostGain = ctx.createGain();
      ostGain.gain.value = suite.ostGain;
      ostGain.connect(masterGain);

      // Buses 1..5: Diegetic world submix coupled spatially to camera zoom (`wide`).
      worldGain = ctx.createGain();
      worldFilter = ctx.createBiquadFilter();
      worldFilter.type = "lowpass";
      worldFilter.Q.value = 0.5;
      worldGain.connect(worldFilter);

      if (typeof ctx.createStereoPanner === "function") {
        worldPan = ctx.createStereoPanner();
        worldFilter.connect(worldPan);
        worldPan.connect(masterGain);
      } else {
        worldFilter.connect(masterGain);
      }

      for (const key of STEM_KEYS) {
        const g = ctx.createGain();
        g.gain.value = 0.8;
        g.connect(worldGain);
        stemGains[key] = g;
      }

      _applySpatialWorldParams(lastWide, lastSceneTime, true);
      ctx.addEventListener("statechange", () => {
        if (ctx?.state === "running") {
          everRunning = true;
          intentionallySuspended = false;
        }
        _notify();
      });
    } catch {
      ctx = null;
    }
    return ctx;
  }

  function _otherworldBaseGain() {
    const stems = suite.stems;
    for (let i = 0; i < stems.length; i++) {
      if (stems[i].key === "otherworld") return stems[i].gain;
    }
    return 0.68;
  }

  function _applySpatialWorldParams(wide, sceneTime, immediate = false) {
    if (!ctx || !worldGain || !worldFilter) return;
    const w = _clamp01(wide);
    const now = ctx.currentTime;

    if (immediate || Math.abs(w - appliedWide) > 0.0025) {
      appliedWide = w;
      const targetWorldGain = 1.0 + 0.18 * w;
      const targetCutoff = 15000 + 4500 * w;
      const targetPan = 0.1 * (1 - w);
      worldGain.gain.cancelScheduledValues(now);
      worldFilter.frequency.cancelScheduledValues(now);
      if (worldPan) worldPan.pan.cancelScheduledValues(now);
      if (immediate) {
        worldGain.gain.setValueAtTime(targetWorldGain, now);
        worldFilter.frequency.setValueAtTime(targetCutoff, now);
        if (worldPan) worldPan.pan.setValueAtTime(targetPan, now);
      } else {
        worldGain.gain.setTargetAtTime(targetWorldGain, now, 0.065);
        worldFilter.frequency.setTargetAtTime(targetCutoff, now, 0.065);
        if (worldPan) worldPan.pan.setTargetAtTime(targetPan, now, 0.065);
      }
    }

    const portalOpen =
      sceneTime < 13.1 || sceneTime > 14.55
        ? 0
        : _smoothstep(13.16, 13.42, sceneTime) * (1 - _smoothstep(14.32, 14.49, sceneTime));
    if (stemGains.otherworld && (immediate || Math.abs(portalOpen - appliedPortal) > 0.004)) {
      appliedPortal = portalOpen;
      const targetOtherworldGain = _otherworldBaseGain() * portalOpen;
      stemGains.otherworld.gain.cancelScheduledValues(now);
      if (immediate) {
        stemGains.otherworld.gain.setValueAtTime(targetOtherworldGain, now);
      } else {
        stemGains.otherworld.gain.setTargetAtTime(targetOtherworldGain, now, 0.022);
      }
    }
  }

  function _scheduleSuspend(expectedRun, delaySec) {
    clearTimeout(suspendTimer);
    suspendTimer = setTimeout(() => {
      suspendTimer = 0;
      if (runId !== expectedRun || (lastActive && !muted) || !ctx) return;
      if (ctx.state === "running") {
        intentionallySuspended = true;
        ctx.suspend().catch(() => {});
      }
    }, Math.max(0, delaySec) * 1000);
  }

  function _stopAll(fadeSec = 0.045, suspendContext = false) {
    clearTimeout(suspendTimer);
    suspendTimer = 0;
    runId += 1;
    const stoppedRun = runId;
    scheduledKeys.clear();
    playing = false;

    if (!ctx || !masterGain || activeNodes.size === 0) {
      activeNodes.clear();
      if (suspendContext && ctx && ctx.state === "running") {
        _scheduleSuspend(stoppedRun, 0.01);
      }
      return;
    }

    const nodes = Array.from(activeNodes);
    activeNodes.clear();
    const now = ctx.currentTime;
    try {
      masterGain.gain.cancelScheduledValues(now);
      masterGain.gain.setValueAtTime(Math.max(0.0001, masterGain.gain.value), now);
      masterGain.gain.exponentialRampToValueAtTime(0.0001, now + fadeSec);
    } catch {
      // Ignore parameter automation errors on suspended contexts.
    }

    for (const node of nodes) {
      node.onended = null;
      try {
        node.stop(now + fadeSec + 0.012);
      } catch {
        try {
          node.stop();
        } catch {
          // Already stopped.
        }
      }
    }

    if (suspendContext) {
      _scheduleSuspend(stoppedRun, fadeSec + 0.025);
    }
  }

  function _scheduleOstLoopNode(currentRun, now, currentSceneTime) {
    if (scheduledKeys.has("ost") || !ostGain) return;
    const buf = bufferCache.get(suite.ostSrc);
    if (!buf) return;

    scheduledKeys.add("ost");
    ostGain.gain.cancelScheduledValues(now);
    ostGain.gain.setValueAtTime(suite.ostGain, now);

    const node = ctx.createBufferSource();
    node.buffer = buf;
    node.loop = true;
    node.loopStart = suite.loopStart;
    node.loopEnd = Math.min(buf.duration, suite.loopEnd);
    node.connect(ostGain);
    activeNodes.add(node);

    node.onended = () => {
      activeNodes.delete(node);
      if (currentRun === runId && activeNodes.size === 0) {
        playing = false;
        _notify();
      }
    };

    const loopEnd = node.loopEnd;
    const loopSpan = Math.max(1.0, loopEnd - suite.loopStart);
    const ostOffset =
      currentSceneTime < loopEnd
        ? Math.max(0, currentSceneTime)
        : suite.loopStart + ((currentSceneTime - suite.loopStart) % loopSpan);
    node.start(now, ostOffset);
  }

  function _scheduleFoleyStemNode(stem, currentRun, now, currentSceneTime) {
    const dest = stemGains[stem.key];
    if (scheduledKeys.has(stem.key) || !dest) return;
    const buf = bufferCache.get(stem.src);
    if (!buf) return;

    scheduledKeys.add(stem.key);
    if (stem.key !== "otherworld") {
      dest.gain.cancelScheduledValues(now);
      dest.gain.setValueAtTime(stem.gain, now);
    }

    const endAt = stem.startAt + buf.duration;
    if (currentSceneTime >= endAt - 0.025) return;

    const node = ctx.createBufferSource();
    node.buffer = buf;
    node.connect(dest);
    activeNodes.add(node);

    node.onended = () => {
      activeNodes.delete(node);
    };

    if (currentSceneTime < stem.startAt) {
      node.start(tZeroCtx + stem.startAt, 0);
    } else {
      node.start(now, Math.max(0, currentSceneTime - stem.startAt));
    }
  }

  function _scheduleDecodedTracksForActiveRun() {
    if (!playing || !ctx || ctx.state !== "running") return;
    if (scheduledKeys.size >= 1 + suite.stems.length) return;

    const currentRun = runId;
    const now = ctx.currentTime;
    const currentSceneTime = now - tZeroCtx;

    _scheduleOstLoopNode(currentRun, now, currentSceneTime);
    const stems = suite.stems;
    for (let i = 0; i < stems.length; i++) {
      _scheduleFoleyStemNode(stems[i], currentRun, now, currentSceneTime);
    }
  }

  function _startAt(sceneTime, fadeSec = 0.09) {
    const ostBuf = bufferCache.get(suite.ostSrc);
    if (!ctx || !masterGain || !ostBuf || muted || ctx.state !== "running") return;

    _stopAll(0.02);

    const clampedScene = Math.max(0, sceneTime);
    const now = ctx.currentTime;
    tZeroCtx = now - clampedScene;
    playing = true;

    _applySpatialWorldParams(lastWide, clampedScene, true);
    masterGain.gain.cancelScheduledValues(now);
    masterGain.gain.setValueAtTime(0.0001, now);
    masterGain.gain.exponentialRampToValueAtTime(1.0, now + fadeSec);

    _scheduleDecodedTracksForActiveRun();
    _notify();
  }

  function _loadAudioUrl(url) {
    if (bufferCache.has(url)) return Promise.resolve(bufferCache.get(url));
    if (inflightCache.has(url)) return inflightCache.get(url);
    const audioCtx = _ensureContext();
    if (!audioCtx) return Promise.resolve(null);

    const promise = (async () => {
      try {
        const res = await fetch(url);
        if (!res.ok) return null;
        const raw = await res.arrayBuffer();
        const decoded = await audioCtx.decodeAudioData(raw);
        bufferCache.set(url, decoded);
        if (playing && !muted && lastActive && audioCtx.state === "running") {
          _scheduleDecodedTracksForActiveRun();
        }
        return decoded;
      } catch {
        return null;
      } finally {
        inflightCache.delete(url);
      }
    })();

    inflightCache.set(url, promise);
    return promise;
  }

  function _loadSelectedSuite() {
    if (suiteLoadStarted) return;
    const audioCtx = _ensureContext();
    if (!audioCtx) return;
    suiteLoadStarted = true;

    _loadAudioUrl(suite.ostSrc).then((ostBuf) => {
      if (ostBuf && !muted && lastActive && audioCtx.state === "running" && !playing) {
        _startAt(lastSceneTime, lastSceneTime < 0.15 ? 0.035 : 0.11);
      }
      _notify();
    });

    for (let i = 0; i < suite.stems.length; i++) {
      _loadAudioUrl(suite.stems[i].src);
    }
  }

  function _resumeContext(fromGesture = false) {
    const audioCtx = _ensureContext();
    if (!audioCtx) return;
    clearTimeout(suspendTimer);
    suspendTimer = 0;

    const onRunning = () => {
      if (muted || !lastActive) return;
      if (bufferCache.has(suite.ostSrc) && !playing) {
        _startAt(lastSceneTime, 0.09);
      }
      _notify();
    };

    if (audioCtx.state === "running") {
      onRunning();
      return;
    }
    if (!fromGesture && resuming) return;
    if (!fromGesture) resuming = true;
    audioCtx
      .resume()
      .then(onRunning)
      .catch(() => {})
      .finally(() => {
        resuming = false;
      });
  }

  function _unlock() {
    if (muted) return;
    _loadSelectedSuite();
    _resumeContext(true);
  }

  function toggleMute() {
    if (!muted && unlockedOnGesture) {
      unlockedOnGesture = false;
      return;
    }
    const audioCtx = _ensureContext();
    if (!muted && audioCtx && audioCtx.state !== "running" && !intentionallySuspended) {
      _unlock();
      return;
    }
    muted = !muted;
    try {
      localStorage.setItem(MUTE_STORAGE_KEY, muted ? "1" : "0");
    } catch {
      // Ignore storage error.
    }
    if (muted) {
      _stopAll(0.07, true);
    } else {
      _unlock();
    }
    _notify();
  }

  function sync(sceneTime, active, wide = 0) {
    lastSceneTime = sceneTime;
    lastActive = active;
    lastWide = wide;

    if (!active || muted) {
      if (playing || (ctx && ctx.state === "running")) {
        _stopAll(0.06, true);
      }
      return;
    }

    if (!suiteLoadStarted) {
      _ensureContext();
      _loadSelectedSuite();
      _resumeContext();
      _notify();
    }

    const ostBuf = bufferCache.get(suite.ostSrc);
    if (!ctx || !masterGain) return;

    if (ctx.state !== "running") {
      if (intentionallySuspended || everRunning) {
        _resumeContext();
      }
      return;
    }

    if (!ostBuf) return;

    if (!playing) {
      _startAt(sceneTime, sceneTime < 0.15 ? 0.035 : 0.11);
      return;
    }

    // Keep tight phase lock during the initial 0..17s megastructure warp sequence;
    // afterwards let Web Audio's hardware sample-accurate loop run uninterrupted.
    if (sceneTime < 17.0) {
      const expected = ctx.currentTime - tZeroCtx;
      if (Math.abs(expected - sceneTime) > 0.065) {
        _startAt(sceneTime, 0.08);
        return;
      }
    }

    _scheduleDecodedTracksForActiveRun();
    _applySpatialWorldParams(wide, sceneTime, false);
  }

  const onFirstGesture = (ev) => {
    const needsUnlock =
      !muted && lastActive && (!ctx || (ctx.state !== "running" && !intentionallySuspended));
    if (ev?.type === "pointerdown") {
      unlockedOnGesture = needsUnlock;
    }
    if (needsUnlock) {
      _unlock();
    }
  };
  window.addEventListener("pointerdown", onFirstGesture, { capture: true, passive: true });
  window.addEventListener("touchend", onFirstGesture, { capture: true, passive: true });
  window.addEventListener("keydown", onFirstGesture, { capture: true });

  return {
    get muted() {
      return muted;
    },
    get blocked() {
      return (
        !muted &&
        lastActive &&
        Boolean(ctx) &&
        ctx.state !== "running" &&
        !intentionallySuspended &&
        !everRunning
      );
    },
    toggleMute,
    sync
  };
}

function _clamp01(v) {
  return v < 0 ? 0 : v > 1 ? 1 : v;
}

function _smoothstep(edge0, edge1, x) {
  const t = _clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

function _readInitialMuted() {
  try {
    return localStorage.getItem(MUTE_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}
