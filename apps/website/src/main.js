import * as THREE from "three";
import { createOst } from "./audio/ost.js";
import { ARRIVE_TIME, createFold, DEPART_TIME } from "./avatar/fold.js";
import { createNanikaVrm } from "./avatar/vrm.js";
import { createWheelZoom, stepCriticallyDamped, zoomStops } from "./camera/motion.js";
import { createProjectileEffects } from "./combat/projectiles.js";
import {
  bindPages,
  createField,
  createMoonblade,
  createVaultGlass,
  mountGlacier,
  mountSunburst,
  mountVault
} from "./combat/relics.js";
import {
  appState,
  downloadLabel,
  FINISHER_COST,
  GITHUB_URL,
  hydrateLatestRelease,
  ITEM_TINT,
  LATEST_RELEASE_URL,
  MANA_COST,
  SYSTEM_FONT,
  t,
  toggleLanguage
} from "./config/i18n.js";
import { cutProfile } from "./rift/horizons.js";
import { createRift } from "./rift/rift.js";
import {
  assetImages,
  CARD_HEIGHT,
  CARD_WIDTH,
  chamferRectPath,
  createBeveledSlabGeo,
  drawAnimeHudPlate,
  drawBrand,
  drawDiamond,
  drawFourPointStar,
  drawGitHubMark,
  drawItemEmblem,
  drawItemFrame,
  drawOsMark,
  FLAVOR_TOP,
  loadAssetImage,
  makeCanvasTex,
  makeParticleSpriteTexture,
  makeRuneCircleTexture,
  pointedRibbonPath
} from "./ui/canvas.js";

async function initUniverse() {
  const canvas = document.getElementById("stage");
  const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: true,
    alpha: false,
    powerPreference: "high-performance"
  });

  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  let contextLost = false;
  let focused = document.hasFocus();
  let deadlineTimer = 0;
  let postReady = false;
  let rafId = 0;
  let singleRenderRaf = 0;
  let stepFn = null;
  let hudReady = false;
  let refreshHudFn = null;
  const ost = createOst({
    onStateChange: () => {
      if (hudReady && refreshHudFn) {
        refreshHudFn();
        requestRender();
      }
    }
  });
  function requestRender() {
    if (contextLost || !reducedMotion.matches || document.hidden || !focused || singleRenderRaf || !stepFn) return;
    singleRenderRaf = requestAnimationFrame(() => {
      singleRenderRaf = 0;
      if (!contextLost && stepFn) stepFn(0.016);
    });
  }

  canvas.addEventListener("webglcontextlost", (ev) => {
    ev.preventDefault();
    contextLost = true;
    if (stepFn) syncLoop();
  });
  canvas.addEventListener("webglcontextrestored", () => {
    contextLost = false;
    if (!stepFn) return;
    bakeStudioEnv();
    updateResponsiveLayout();
    postReady = false;
    refreshAllHud();
    step(0);
    syncLoop();
    requestRender();
  });

  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.1;

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(45, window.innerWidth / window.innerHeight, 0.1, 4000);
  scene.add(camera);

  /* Unified Pre-Warmed Post-Process Pipeline (FramebufferTexture = zero double-gamma):
     1) Pure Optical Gravitational Lensing (Astral Cube & Nanika Teleport Arrival)
     2) Infinite Mouse-Directed DMC 5 Dimensional Space-Cut + Frame-0 Collapse (Moonblade) */
  function makeScreenFbTex(w, h) {
    const tex = new THREE.FramebufferTexture(w, h);
    tex.minFilter = THREE.LinearFilter;
    tex.magFilter = THREE.LinearFilter;
    tex.generateMipmaps = false;
    return tex;
  }
  let screenTex = makeScreenFbTex(2, 2);
  let jceFreezeTex = makeScreenFbTex(2, 2);
  const _vDrawBufSize = new THREE.Vector2();
  const postCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const jcePerspCamera = new THREE.PerspectiveCamera(45, window.innerWidth / Math.max(window.innerHeight, 1), 0.1, 30);
  jcePerspCamera.position.set(0, 0, 1 / Math.tan(THREE.MathUtils.degToRad(22.5)));

  const gravLensScene = new THREE.Scene();
  const gravLensUniforms = {
    uFault: { value: new THREE.Vector4() },
    uWarp: { value: new THREE.Vector4() },
    uContact: { value: 0 },
    uExitPoint: { value: new THREE.Vector2() },
    uTime: { value: 0 },
    tDiffuse: { value: screenTex },
    uAspect: { value: window.innerWidth / Math.max(window.innerHeight, 1) },
    uHead: { value: new THREE.Vector3() },
    uSun: { value: new THREE.Vector3() },
    uWells: { value: [new THREE.Vector4(), new THREE.Vector4(), new THREE.Vector4()] },
    uWellMeta: { value: [new THREE.Vector4(), new THREE.Vector4(), new THREE.Vector4()] }
  };
  const gravLensMat = new THREE.ShaderMaterial({
    uniforms: gravLensUniforms,
    depthTest: false,
    depthWrite: false,
    toneMapped: false,
    vertexShader: `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }
    `,
    fragmentShader: `
      uniform sampler2D tDiffuse;
      uniform float uAspect;
      uniform vec4 uFault;
      uniform float uContact;
      uniform vec2 uExitPoint;
      uniform vec4 uWarp;
      uniform float uTime;
      uniform vec3 uHead, uSun;
      uniform vec4 uWells[3];
      uniform vec4 uWellMeta[3];
      varying vec2 vUv;

      void main() {
        vec2 totalOffset = vec2(0.0);

        for (int i = 0; i < 3; i++) {
          vec4 w = uWells[i];
          if (w.w <= 0.001 || w.z <= 0.001) continue;
          vec4 meta = uWellMeta[i];

          vec2 d = (vUv - w.xy) * vec2(uAspect, 1.0);
          float r = length(d);
          float rE = w.z;
          float outerR = rE * 3.5;
          if (r > outerR) continue;

          float outerEnv = (1.0 - smoothstep(rE * 0.42, outerR, r));
          float coreMask = smoothstep(rE * meta.x * 0.45, rE * meta.x * 1.15, r);

          float rSoft = max(rE * 0.42, 0.022);
          float grav = (rE * rE) / (r * r + rSoft * rSoft);
          vec2 dir = r > 0.0002 ? d / r : vec2(0.0);
          vec2 tang = vec2(-dir.y, dir.x);

          float waveMod = i > 0 ? (1.0 + 0.38 * sin(r * 44.0 - meta.w * 15.0)) : 1.0;
          vec2 deflect = -dir * grav * w.w * 0.16 * waveMod + tang * grav * meta.y * 0.095;
          if (i == 0) {
            // Keep the cube itself sharp.
            float wave = r / rE * 9.0 - uTime * 3.8;
            float clear = smoothstep(0.94, 1.42, r / rE);
            deflect = (deflect * 0.4 + (dir * sin(wave) + tang * 0.43 * cos(wave)) * rE * 0.12) * clear;
          }
          totalOffset += deflect * coreMask * outerEnv;
        }

        // Refract the hot air just above the flame, leaving the orb and prongs sharp.
        vec2 sun = (vUv - uSun.xy) * vec2(uAspect, 1.);
        if (uSun.z > 0. && abs(sun.x) < 0.36 * uSun.z && sun.y > 0. && sun.y < 1.18 * uSun.z) {
          vec2 p = sun / uSun.z;
          float air = smoothstep(0.32, 0.6, p.y) * (1. - smoothstep(0.68, 1.18, p.y));
          air *= 1. - smoothstep(0.08, 0.36, abs(p.x));
          float wave = 22. * p.y - uTime * 8. + sin(p.x * 17. + uTime * 4.);
          totalOffset.x += air * sin(wave) * uSun.z * 0.014;
        }

        // A blink can put the face directly behind the vault. Mask only the
        // nearby refraction, leaving the rest of the lens in motion.
        if (uHead.z > 0.0 && dot(totalOffset, totalOffset) > 0.0) {
          vec2 offset = (vUv - uHead.xy) * vec2(uAspect, 1.0);
          totalOffset *= smoothstep(0.52 * uHead.z, 1.16 * uHead.z, length(offset));
        }

        // A traveling refractive wave follows the projected column, even
        // when the camera orbits to the far side. Keep the HUD edges still.
        vec2 scale = vec2(uAspect, 1.0);
        vec2 line = (uFault.zw - uFault.xy) * scale * 0.5;
        float span = length(line);
        if (span > 0.02) {
          vec2 dir = line / span;
          vec2 normal = vec2(-dir.y, dir.x);
          vec2 fromEnd = (vUv - 0.5 - uFault.xy * 0.5) * scale;
          float along = dot(fromEnd, dir) / span;
          float d = dot(fromEnd, normal);
          float width = min(span * 0.145, 0.16) * (1. - 0.2 * uWarp.x);
          float mask = smoothstep(0.30, 0.38, vUv.y) * (1.0 - smoothstep(0.83, 0.89, vUv.y));
          if (uHead.z > 0.) mask *= smoothstep(0.7 * uHead.z, 1.5 * uHead.z, length((vUv - uHead.xy) * scale));
          if (uWarp.x > 0.) {
            vec2 cube = (vUv - uWells[0].xy) * scale;
            mask *= smoothstep(0.65, 1.05, length(cube) / max(uWells[0].z, 0.001));
          }
          if (abs(d) < width && along > 0.0 && along < 1.0) {
            // Keep the spine straight. Broader, slower fronts reach the
            // plates, where the refraction has a sharp silhouette to bend.
            float x = abs(d) / width;
            float flow = 17.0 * along - uTime * 1.55 - 18. * uWarp.x;
            float phase = 13.0 * x - 3.2 * uTime + 1.25 * sin(flow) + 0.6 * sin(2.1 * flow + sign(d));
            float weight = smoothstep(0.035, 0.23, x) * (1.0 - smoothstep(0.42, 1.0, x));
            weight *= smoothstep(0.0, 0.18, min(along, 1.0 - along));
            weight *= mask * (1. - uWarp.z);
            totalOffset += normal * sign(d) * sin(phase) * weight * min(width * 0.062, 0.008) * (1. + 0.4 * uWarp.x);
          }
          if (uWarp.z > 0.) {
            vec2 radial = (vUv - 0.5 - 0.5 * uExitPoint) * scale;
            float radius = length(radial);
            float wave = radius / span - 0.79 * sqrt(uWarp.w);
            // Hold the boundary straight until the last hull clears it.
            float swell = exp(-280. * wave * wave) * (1. - uContact);
            totalOffset += radial / max(radius, 0.001) * swell * 0.006 * uWarp.z * (1. - uWarp.w) * mask;
          }
        }

        if (dot(totalOffset, totalOffset) < 1e-8) {
          gl_FragColor = vec4(texture2D(tDiffuse, vUv).rgb, 1.0);
          return;
        }

        vec2 uvOff = totalOffset / vec2(uAspect, 1.0);
        vec2 suv = clamp(vUv + uvOff, 0.001, 0.999);
        vec2 chr = uvOff * 0.025;
        vec3 col = vec3(
          texture2D(tDiffuse, clamp(suv + chr, 0.001, 0.999)).r,
          texture2D(tDiffuse, suv).g,
          texture2D(tDiffuse, clamp(suv - chr, 0.001, 0.999)).b
        );
        gl_FragColor = vec4(col, 1.0);
      }
    `
  });
  gravLensScene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), gravLensMat));

  const gravLensState = {
    depart: { active: false, age: 0, duration: 0.44, x: 0, y: 0, z: 0 },
    arrive: { active: false, age: 0, duration: 0.8 }
  };

  /* Infinite-Cut O(1) Ping-Pong Spatial-Cut Field + DMC 5 Dimensional Space-Tear (Moonblade) */
  const JCE_STAMP_BATCH = 8;
  const JCE_FRESH_SLOTS = 4;
  const jceFieldRT = [0, 1].map(
    () =>
      new THREE.WebGLRenderTarget(2, 2, {
        minFilter: THREE.LinearFilter,
        magFilter: THREE.LinearFilter,
        type: THREE.HalfFloatType,
        depthBuffer: false,
        stencilBuffer: false,
        samples: 0
      })
  );

  const jceStampScene = new THREE.Scene();
  const jceStampCuts = Array.from({ length: JCE_STAMP_BATCH }, () => new THREE.Vector4(0.5, 0.5, 0, 1.68));
  const jceStampMeta = Array.from({ length: JCE_STAMP_BATCH }, () => new THREE.Vector4(0.5, 1, 0, 0));
  const jceStampUniforms = {
    tPrev: { value: jceFieldRT[0].texture },
    uAspect: { value: window.innerWidth / Math.max(window.innerHeight, 1) },
    uCount: { value: 0 },
    uCuts: { value: jceStampCuts },
    uMeta: { value: jceStampMeta }
  };
  const jceStampMat = new THREE.ShaderMaterial({
    uniforms: jceStampUniforms,
    transparent: false,
    blending: THREE.NoBlending,
    depthTest: false,
    depthWrite: false,
    toneMapped: false,
    vertexShader: `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }
    `,
    fragmentShader: `
      uniform sampler2D tPrev;
      uniform float uAspect;
      uniform int uCount;
      uniform vec4 uCuts[8];
      uniform vec4 uMeta[8];
      varying vec2 vUv;

      void main() {
        vec4 prev = texture2D(tPrev, vUv);
        vec2 totalShear = vec2(0.0);
        float addCyan = 0.0;
        float addViolet = 0.0;

        for (int i = 0; i < 8; i++) {
          if (i >= uCount) break;
          vec4 cut = uCuts[i];
          vec4 meta = uMeta[i];
          vec2 d = (vUv - cut.xy) * vec2(uAspect, 1.0);
          vec2 dir = vec2(cos(cut.z), sin(cut.z));
          vec2 nrm = vec2(-dir.y, dir.x);
          float sd = dot(d, nrm);
          float along = dot(d, dir);

          float alongEnv = (1.0 - smoothstep(cut.w - 0.18, cut.w + 0.08, abs(along)));
          float side = step(0.0, sd) * 2.0 - 1.0;
          float localFalloff = exp(-abs(sd) * 2.2);

          totalShear += dir * side * (0.0155 * meta.y) * alongEnv * localFalloff;

          float core = exp(-(sd * sd) / (0.00075 * 0.00075)) * alongEnv;
          float halo = exp(-(sd * sd) / (0.0030 * 0.0030)) * alongEnv;
          float beam = core * 1.35 + halo * 0.62;
          float mixVal = clamp(meta.x + 0.25 * sin(along * 4.0 + cut.z), 0.0, 1.0);
          addCyan += beam * (1.0 - mixVal);
          addViolet += beam * mixVal;
        }

        float prevLen = length(prev.rg);
        if (prevLen > 0.045) prev.rg *= 0.84;
        prev.rg = clamp(prev.rg + totalShear, -0.064, 0.064);
        prev.b = min(2.4, prev.b + addCyan * (1.0 - min(prev.b, 1.8) / 2.2));
        prev.a = min(2.4, prev.a + addViolet * (1.0 - min(prev.a, 1.8) / 2.2));
        gl_FragColor = prev;
      }
    `
  });
  jceStampScene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), jceStampMat));

  const jceSliceScene = new THREE.Scene();
  const jceFreshUniformCuts = Array.from({ length: JCE_FRESH_SLOTS }, () => new THREE.Vector4(0.5, 0.5, 0, 1));
  const jceFreshUniformMeta = Array.from({ length: JCE_FRESH_SLOTS }, () => new THREE.Vector4(1.68, 0.5, 0, 0));
  const jceSliceUniforms = {
    tDiffuse: { value: screenTex },
    tField: { value: jceFieldRT[0].texture },
    uAspect: { value: window.innerWidth / Math.max(window.innerHeight, 1) },
    uFlash: { value: 0 },
    uFreshCuts: { value: jceFreshUniformCuts },
    uFreshMeta: { value: jceFreshUniformMeta }
  };
  const jceSliceMat = new THREE.ShaderMaterial({
    uniforms: jceSliceUniforms,
    depthTest: false,
    depthWrite: false,
    toneMapped: false,
    vertexShader: `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }
    `,
    fragmentShader: `
      uniform sampler2D tDiffuse;
      uniform sampler2D tField;
      uniform float uAspect;
      uniform float uFlash;
      uniform vec4 uFreshCuts[4];
      uniform vec4 uFreshMeta[4];
      varying vec2 vUv;

      void main() {
        vec4 f = texture2D(tField, vUv);
        vec2 clampedShear = clamp(f.rg, vec2(-0.062), vec2(0.062));
        vec2 finalOff = clampedShear / vec2(uAspect, 1.0);
        vec2 suv = clamp(vUv + finalOff, 0.001, 0.999);
        vec2 chr = finalOff * 0.042;
        vec3 col = vec3(
          texture2D(tDiffuse, clamp(suv + chr, 0.001, 0.999)).r,
          texture2D(tDiffuse, suv).g,
          texture2D(tDiffuse, clamp(suv - chr, 0.001, 0.999)).b
        );

        vec2 sNorm = clampedShear * 24.0;
        float planeMag = clamp(length(sNorm), 0.0, 1.4);
        float lumShift = clamp((sNorm.x * 0.65 - sNorm.y * 0.55) * 0.16, -0.18, 0.18);
        vec3 planeTint = vec3(0.016 * max(0.0, -sNorm.x), 0.024 * max(0.0, sNorm.y), 0.052 * planeMag) * 0.85;
        col = col * (1.0 + lumShift) + planeTint;

        vec3 cCyan = vec3(0.28, 0.88, 1.0);
        vec3 cViolet = vec3(0.56, 0.36, 1.0);
        vec3 beamCol = (cCyan * f.b + cViolet * f.a) * max(0.35, 0.72 + uFlash * 1.15);
        float seamEnergy = f.b + f.a;
        beamCol += vec3(0.95, 0.99, 1.0) * smoothstep(0.65, 1.9, seamEnergy) * max(0.25, 0.55 + uFlash * 1.1);

        for (int i = 0; i < 4; i++) {
          vec4 fm = uFreshMeta[i];
          if (fm.z < 0.5) continue;
          vec4 fc = uFreshCuts[i];
          vec2 d = (vUv - fc.xy) * vec2(uAspect, 1.0);
          vec2 dir = vec2(cos(fc.z), sin(fc.z));
          vec2 nrm = vec2(-dir.y, dir.x);
          float sd = dot(d, nrm);
          float along = dot(d, dir);
          float env = (1.0 - smoothstep(fm.x - 0.18, fm.x + 0.08, abs(along)));
          float fresh = exp(-fc.w * 10.0);
          float lineFlash = (exp(-(sd * sd) / (0.0014 * 0.0014)) * 1.45 + exp(-(sd * sd) / (0.0068 * 0.0068)) * 0.65) * env * fresh;
          beamCol += mix(mix(cCyan, cViolet, fm.y), vec3(1.0), 0.72) * lineFlash;
        }

        float darkCrack = smoothstep(0.26, 0.92, seamEnergy) * 0.86;
        col = col * (1.0 - darkCrack) + beamCol;
        gl_FragColor = vec4(col, 1.0);
      }
    `
  });
  jceSliceScene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), jceSliceMat));

  /* Beat 0 ("freeze"): Dead-still snapshot + blazing sheath-click glint right on Moonblade */
  const jceFreezeScene = new THREE.Scene();
  const jceFreezeQuadMat = new THREE.ShaderMaterial({
    uniforms: {
      tDiffuse: { value: jceFreezeTex }
    },
    depthTest: false,
    depthWrite: false,
    toneMapped: false,
    vertexShader: `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }
    `,
    fragmentShader: `
      uniform sampler2D tDiffuse;
      varying vec2 vUv;
      void main() {
        gl_FragColor = vec4(texture2D(tDiffuse, vUv).rgb, 1.0);
      }
    `
  });
  jceFreezeScene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), jceFreezeQuadMat));

  const jceBladeGlintMat = new THREE.ShaderMaterial({
    uniforms: {
      uStrength: { value: 0 },
      uProgress: { value: 0 }
    },
    transparent: true,
    depthTest: false,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    toneMapped: false,
    vertexShader: `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
      }
    `,
    fragmentShader: `
      uniform float uStrength;
      uniform float uProgress;
      varying vec2 vUv;
      void main() {
        vec2 p = (vUv - 0.5) * 2.0;
        float snap = smoothstep(0.22, 1.0, uProgress);
        float xReach = mix(1.0, 0.52, snap * snap);
        float px = p.x / max(xReach, 0.2);
        float yTight = mix(1.0, 5.2, snap);
        float tipTaper = 1.0 + px * px * 1.15;
        float horizCore = exp(-abs(p.y) * 26.0 * yTight * tipTaper) * exp(-px * px * 0.72);
        float horizAura = exp(-abs(p.y) * 8.5 * yTight * tipTaper) * exp(-px * px * 1.35) * 0.75;
        float centerPin = exp(-(px * px * 26.0 + p.y * p.y * 28.0) * mix(1.0, 2.4, snap)) * 1.5;
        float vertTick = exp(-abs(px) * 165.0) * exp(-p.y * p.y * 16.0 * yTight) * 0.45;
        float edgeFade = (1.0 - smoothstep(0.78, 1.0, abs(p.x))) * (1.0 - smoothstep(0.65, 1.0, abs(p.y)));
        float lum = (horizCore * 2.4 + horizAura + centerPin + vertTick) * edgeFade * uStrength;
        vec3 col = mix(vec3(0.45, 0.94, 1.0), vec3(1.0), clamp(horizCore * 1.25 + centerPin * 0.9, 0.0, 1.0));
        gl_FragColor = vec4(col * lum, 1.0);
      }
    `
  });
  const jceBladeGlintMesh = new THREE.Mesh(new THREE.PlaneGeometry(4.0, 0.84), jceBladeGlintMat);
  jceBladeGlintMesh.position.set(0, 0, -0.1);
  jceBladeGlintMesh.frustumCulled = false;
  jceBladeGlintMesh.renderOrder = 5;
  jceBladeGlintMesh.visible = false;
  jceFreezeScene.add(jceBladeGlintMesh);

  /* Beat 1 ("drop"): Staggered free fall along the stamped cuts */
  const JCE_DROP_MAX_SHARDS = 110;
  const JCE_DROP_MAX_VERTS = 12;
  const JCE_DROP_MAX_TRIS = JCE_DROP_MAX_SHARDS * (JCE_DROP_MAX_VERTS - 2);
  const JCE_DROP_MAX_VERTS_TOTAL = JCE_DROP_MAX_TRIS * 3;
  const jceDropScene = new THREE.Scene();
  const jceDropPosArr = new Float32Array(JCE_DROP_MAX_VERTS_TOTAL * 3);
  const jceDropUvArr = new Float32Array(JCE_DROP_MAX_VERTS_TOTAL * 2);
  const jceDropNormArr = new Float32Array(JCE_DROP_MAX_VERTS_TOTAL * 3);
  const jceDropAlphaArr = new Float32Array(JCE_DROP_MAX_VERTS_TOTAL);
  const jceDropTintArr = new Float32Array(JCE_DROP_MAX_VERTS_TOTAL);
  const jceDropGeo = new THREE.BufferGeometry();
  const jceDropPosAttr = new THREE.BufferAttribute(jceDropPosArr, 3).setUsage(THREE.DynamicDrawUsage);
  const jceDropUvAttr = new THREE.BufferAttribute(jceDropUvArr, 2).setUsage(THREE.DynamicDrawUsage);
  const jceDropNormAttr = new THREE.BufferAttribute(jceDropNormArr, 3).setUsage(THREE.DynamicDrawUsage);
  const jceDropAlphaAttr = new THREE.BufferAttribute(jceDropAlphaArr, 1).setUsage(THREE.DynamicDrawUsage);
  const jceDropTintAttr = new THREE.BufferAttribute(jceDropTintArr, 1).setUsage(THREE.DynamicDrawUsage);
  jceDropGeo.setAttribute("position", jceDropPosAttr);
  jceDropGeo.setAttribute("uv", jceDropUvAttr);
  jceDropGeo.setAttribute("normal", jceDropNormAttr);
  jceDropGeo.setAttribute("aAlpha", jceDropAlphaAttr);
  jceDropGeo.setAttribute("aTint", jceDropTintAttr);
  jceDropGeo.setDrawRange(0, 0);

  const jceDropMat = new THREE.ShaderMaterial({
    uniforms: {
      tDiffuse: { value: jceFreezeTex }
    },
    side: THREE.DoubleSide,
    transparent: true,
    depthTest: true,
    depthWrite: true,
    toneMapped: false,
    vertexShader: `
      attribute float aAlpha;
      attribute float aTint;
      varying vec2 vUv;
      varying vec3 vNorm;
      varying float vAlpha;
      varying float vTint;
      void main() {
        vUv = uv;
        vNorm = normalize(normal);
        vAlpha = aAlpha;
        vTint = aTint;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
      }
    `,
    fragmentShader: `
      uniform sampler2D tDiffuse;
      varying vec2 vUv;
      varying vec3 vNorm;
      varying float vAlpha;
      varying float vTint;
      void main() {
        vec3 col = texture2D(tDiffuse, clamp(vUv, 0.001, 0.999)).rgb;
        float tiltRim = min(0.28, 1.8 * (1.0 - abs(vNorm.z)));
        col += mix(vec3(0.28, 0.88, 1.0), vec3(0.62, 0.38, 1.0), vTint) * tiltRim * 1.15;
        gl_FragColor = vec4(col, vAlpha);
      }
    `
  });
  const jceDropMesh = new THREE.Mesh(jceDropGeo, jceDropMat);
  jceDropMesh.frustumCulled = false;
  jceDropScene.add(jceDropMesh);

  const _jceEuler = new THREE.Euler();
  const _jceRotMat = new THREE.Matrix4();
  const _jceWorldPos = new THREE.Vector3();
  const _jceRadWorld = new THREE.Vector3();
  const _jceProjCenter = new THREE.Vector3();
  const _jceProjEdge = new THREE.Vector3();

  const jceState = {
    mode: "idle",
    fieldIdx: 0,
    pendingCuts: [],
    allCuts: [],
    freshCuts: Array.from({ length: JCE_FRESH_SLOTS }, () => ({
      active: false,
      u: 0.5,
      v: 0.5,
      angle: 0,
      halfLen: 1.68,
      colorMix: 0.5,
      age: 0
    })),
    freshSlot: 0,
    shards: [],
    cutCount: 0,
    stampedCount: 0,
    strokeU: 0.5,
    strokeV: 0.5,
    dragCooldown: 0,
    releaseAge: 0,
    needsFreezeCopy: false,
    glintNdcX: 0,
    glintNdcY: 0
  };

  function clearJceField() {
    renderer.setRenderTarget(jceFieldRT[0]);
    renderer.setClearColor(0x000000, 0);
    renderer.clearColor();
    renderer.setRenderTarget(jceFieldRT[1]);
    renderer.clearColor();
    renderer.setClearColor(0x02030a, 1);
    renderer.setRenderTarget(null);
    jceState.fieldIdx = 0;
    jceState.stampedCount = 0;
    jceState.pendingCuts.length = 0;
    jceState.allCuts.length = 0;
    for (let i = 0; i < JCE_FRESH_SLOTS; i++) jceState.freshCuts[i].active = false;
    jceState.freshSlot = 0;
    jceSliceUniforms.tField.value = jceFieldRT[0].texture;
  }

  function flushJcePendingCuts(aspect) {
    if (jceState.pendingCuts.length === 0) return;
    jceStampUniforms.uAspect.value = aspect;
    let offset = 0;
    while (offset < jceState.pendingCuts.length) {
      const batch = Math.min(JCE_STAMP_BATCH, jceState.pendingCuts.length - offset);
      jceStampUniforms.uCount.value = batch;
      for (let i = 0; i < batch; i++) {
        const c = jceState.pendingCuts[offset + i];
        jceStampCuts[i].set(c.u, c.v, c.angle, c.halfLen);
        jceStampMeta[i].set(c.colorMix, c.shearDir, 0, 0);
      }
      const nextIdx = 1 - jceState.fieldIdx;
      jceStampUniforms.tPrev.value = jceFieldRT[jceState.fieldIdx].texture;
      renderer.setRenderTarget(jceFieldRT[nextIdx]);
      renderer.render(jceStampScene, postCamera);
      jceState.fieldIdx = nextIdx;
      jceState.stampedCount += batch;
      offset += batch;
    }
    renderer.setRenderTarget(null);
    jceState.pendingCuts.length = 0;
    jceSliceUniforms.tField.value = jceFieldRT[jceState.fieldIdx].texture;
  }

  function spawnSpaceCut(u, v, angle, halfLen = 1.68) {
    const cut = {
      u: THREE.MathUtils.clamp(u, 0.02, 0.98),
      v: THREE.MathUtils.clamp(v, 0.02, 0.98),
      angle,
      halfLen,
      colorMix: Math.random(),
      shearDir: jceState.cutCount % 2 === 0 ? 1 : -1
    };
    jceState.pendingCuts.push(cut);
    if (jceState.allCuts.length < 96) {
      jceState.allCuts.push(cut);
    } else {
      jceState.allCuts[(jceState.cutCount * 7) % 96] = cut;
    }
    const f = jceState.freshCuts[jceState.freshSlot];
    jceState.freshSlot = (jceState.freshSlot + 1) % JCE_FRESH_SLOTS;
    f.active = true;
    f.u = cut.u;
    f.v = cut.v;
    f.angle = cut.angle;
    f.halfLen = cut.halfLen;
    f.colorMix = cut.colorMix;
    f.age = 0;
    jceState.cutCount++;
  }

  function polyAreaCentroid(verts) {
    let twiceArea = 0;
    let cx = 0;
    let cy = 0;
    const n = verts.length;
    for (let i = 0; i < n; i++) {
      const x0 = verts[i][0];
      const y0 = verts[i][1];
      const x1 = verts[(i + 1) % n][0];
      const y1 = verts[(i + 1) % n][1];
      const cross = x0 * y1 - x1 * y0;
      twiceArea += cross;
      cx += (x0 + x1) * cross;
      cy += (y0 + y1) * cross;
    }
    const area = Math.abs(twiceArea) * 0.5;
    if (Math.abs(twiceArea) < 1e-6) return { area: 0, cx: verts[0][0], cy: verts[0][1] };
    return { area, cx: cx / (3 * twiceArea), cy: cy / (3 * twiceArea) };
  }

  function clipDropPoly(verts, px, py, nx, ny, sideSign) {
    const out = [];
    const n = verts.length;
    for (let i = 0; i < n; i++) {
      const a = verts[i];
      const b = verts[(i + 1) % n];
      const da = ((a[0] - px) * nx + (a[1] - py) * ny) * sideSign;
      const db = ((b[0] - px) * nx + (b[1] - py) * ny) * sideSign;
      const inA = da >= -1e-6;
      const inB = db >= -1e-6;
      if (inA && inB) {
        out.push([a[0], a[1]]);
      } else if (inA && !inB) {
        out.push([a[0], a[1]]);
        const t = Math.abs(da - db) > 1e-8 ? da / (da - db) : 0.5;
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
      } else if (!inA && inB) {
        const t = Math.abs(da - db) > 1e-8 ? da / (da - db) : 0.5;
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
      }
    }
    const clean = [];
    for (let i = 0; i < out.length; i++) {
      const cur = out[i];
      const nxt = out[(i + 1) % out.length];
      if (Math.hypot(nxt[0] - cur[0], nxt[1] - cur[1]) > 1e-4) clean.push(cur);
    }
    if (clean.length < 3 || clean.length > JCE_DROP_MAX_VERTS) return null;
    const stats = polyAreaCentroid(clean);
    if (stats.area < 0.002) return null;
    return { verts: clean, cx: stats.cx, cy: stats.cy, area: stats.area };
  }

  function splitDropShardsByLine(shards, px, py, angle) {
    const nx = -Math.sin(angle);
    const ny = Math.cos(angle);
    const out = [];
    let total = shards.length;
    for (let i = 0; i < shards.length; i++) {
      const s = shards[i];
      if (total >= JCE_DROP_MAX_SHARDS) {
        out.push(s);
        continue;
      }
      const pos = clipDropPoly(s.verts, px, py, nx, ny, 1);
      const neg = clipDropPoly(s.verts, px, py, nx, ny, -1);
      if (pos && neg) {
        out.push({ ...s, verts: pos.verts, cx: pos.cx, cy: pos.cy, area: pos.area });
        out.push({ ...s, verts: neg.verts, cx: neg.cx, cy: neg.cy, area: neg.area });
        total++;
      } else {
        out.push(s);
      }
    }
    return out;
  }

  function buildReleaseDropShards(aspect) {
    let shards = [
      {
        verts: [
          [-aspect, -1],
          [aspect, -1],
          [aspect, 1],
          [-aspect, 1]
        ],
        cx: 0,
        cy: 0,
        area: aspect * 4
      }
    ];
    const sampleCount = Math.min(16, jceState.allCuts.length);
    for (let i = 0; i < sampleCount; i++) {
      const idx =
        sampleCount <= 1
          ? 0
          : Math.min(jceState.allCuts.length - 1, Math.floor((i * (jceState.allCuts.length - 1)) / (sampleCount - 1)));
      const c = jceState.allCuts[idx];
      shards = splitDropShardsByLine(shards, (c.u * 2 - 1) * aspect, c.v * 2 - 1, c.angle);
    }
    // Lower pieces loosen first. Each piece starts at rest on its original cut.
    for (const s of shards) {
      s.delay = (s.cy + 1) * 0.045 + Math.random() * 0.16;
      s.gravity = 8.5 + Math.random() * 4;
      const tilt = 1 / (1 + 3 * s.area);
      s.rvx = (Math.random() - 0.5) * 1.1 * tilt;
      s.rvy = (Math.random() - 0.5) * 0.8 * tilt;
      s.rvz = (Math.random() - 0.5) * 0.26 * tilt;
      s.tint = Math.random();
    }
    jceState.shards = shards;
  }

  function rebuildDropGeometry(aspect, elapsed) {
    let dv = 0;
    const invTwoAspect = 1 / Math.max(aspect * 2, 0.001);
    for (let si = 0; si < jceState.shards.length; si++) {
      const s = jceState.shards[si];
      const n = s.verts.length;
      const t = Math.max(0, elapsed - s.delay);
      const fall = 0.5 * s.gravity * t * t;
      if (fall >= 2.5) continue;
      const turn = t * THREE.MathUtils.smoothstep(t, 0, 0.25);
      _jceEuler.set(s.rvx * turn, s.rvy * turn, s.rvz * turn);
      _jceRotMat.makeRotationFromEuler(_jceEuler);
      const m = _jceRotMat.elements;
      const ox = s.cx;
      const oy = s.cy - fall;
      const alpha = 1 - THREE.MathUtils.smoothstep(fall, 2, 2.5);
      const normX = m[8];
      const normY = m[9];
      const normZ = m[10];

      const v0 = s.verts[0];
      const lx0 = v0[0] - s.cx;
      const ly0 = v0[1] - s.cy;
      const px0 = m[0] * lx0 + m[4] * ly0 + ox;
      const py0 = m[1] * lx0 + m[5] * ly0 + oy;
      const pz0 = m[2] * lx0 + m[6] * ly0;
      const u0 = v0[0] * invTwoAspect + 0.5;
      const uv0 = v0[1] * 0.5 + 0.5;

      for (let k = 1; k < n - 1; k++) {
        if (dv + 3 > JCE_DROP_MAX_VERTS_TOTAL) break;
        const va = s.verts[k];
        const vb = s.verts[k + 1];
        const lxa = va[0] - s.cx;
        const lya = va[1] - s.cy;
        const lxb = vb[0] - s.cx;
        const lyb = vb[1] - s.cy;

        const i3 = dv * 3;
        const i2 = dv * 2;
        jceDropPosArr[i3] = px0;
        jceDropPosArr[i3 + 1] = py0;
        jceDropPosArr[i3 + 2] = pz0;
        jceDropPosArr[i3 + 3] = m[0] * lxa + m[4] * lya + ox;
        jceDropPosArr[i3 + 4] = m[1] * lxa + m[5] * lya + oy;
        jceDropPosArr[i3 + 5] = m[2] * lxa + m[6] * lya;
        jceDropPosArr[i3 + 6] = m[0] * lxb + m[4] * lyb + ox;
        jceDropPosArr[i3 + 7] = m[1] * lxb + m[5] * lyb + oy;
        jceDropPosArr[i3 + 8] = m[2] * lxb + m[6] * lyb;

        jceDropUvArr[i2] = u0;
        jceDropUvArr[i2 + 1] = uv0;
        jceDropUvArr[i2 + 2] = va[0] * invTwoAspect + 0.5;
        jceDropUvArr[i2 + 3] = va[1] * 0.5 + 0.5;
        jceDropUvArr[i2 + 4] = vb[0] * invTwoAspect + 0.5;
        jceDropUvArr[i2 + 5] = vb[1] * 0.5 + 0.5;

        for (let vi = 0; vi < 3; vi++) {
          const ni = (dv + vi) * 3;
          jceDropNormArr[ni] = normX;
          jceDropNormArr[ni + 1] = normY;
          jceDropNormArr[ni + 2] = normZ;
          jceDropAlphaArr[dv + vi] = alpha;
          jceDropTintArr[dv + vi] = s.tint;
        }
        dv += 3;
      }
    }
    jceDropPosAttr.needsUpdate = true;
    jceDropUvAttr.needsUpdate = true;
    jceDropNormAttr.needsUpdate = true;
    jceDropAlphaAttr.needsUpdate = true;
    jceDropTintAttr.needsUpdate = true;
    jceDropGeo.setDrawRange(0, dv);
  }

  function warmUpPostShaders() {
    if (reducedMotion.matches || postReady || !focused || document.hidden) return;
    postReady = true;
    jceDropPosArr.fill(0, 0, 9);
    jceDropNormArr[2] = 1;
    jceDropNormArr[5] = 1;
    jceDropNormArr[8] = 1;
    jceDropAlphaArr[0] = 0;
    jceDropAlphaArr[1] = 0;
    jceDropAlphaArr[2] = 0;
    jceDropPosAttr.needsUpdate = true;
    jceDropNormAttr.needsUpdate = true;
    jceDropAlphaAttr.needsUpdate = true;
    jceDropGeo.setDrawRange(0, 3);
    jceBladeGlintMesh.visible = true;
    jceBladeGlintMat.uniforms.uStrength.value = 0;
    jceBladeGlintMat.uniforms.uProgress.value = 0;
    jceStampUniforms.uCount.value = 0;

    renderer.setRenderTarget(null);
    renderer.render(scene, camera);
    renderer.copyFramebufferToTexture(screenTex);
    renderer.copyFramebufferToTexture(jceFreezeTex);
    // Compile the hidden launch materials before the first pulse.
    renderer.compile(rift.root, camera, scene);
    renderer.compile(gravLensScene, postCamera);
    renderer.compile(jceStampScene, postCamera);
    renderer.compile(jceSliceScene, postCamera);
    renderer.compile(jceFreezeScene, postCamera);
    renderer.compile(jceDropScene, jcePerspCamera);
    clearJceField();
    renderer.setRenderTarget(jceFieldRT[1]);
    renderer.render(jceStampScene, postCamera);
    renderer.setRenderTarget(null);
    clearJceField();
    renderer.render(gravLensScene, postCamera);
    renderer.render(jceSliceScene, postCamera);
    renderer.render(jceFreezeScene, postCamera);
    renderer.render(jceDropScene, jcePerspCamera);

    jceDropGeo.setDrawRange(0, 0);
    jceBladeGlintMesh.visible = false;
  }

  /* Procedural Studio Environment Map for Crisp PBR Glass & Metal Reflections */
  const pmrem = new THREE.PMREMGenerator(renderer);
  let envRT = null;
  function bakeStudioEnv() {
    const envScene = new THREE.Scene();
    envScene.background = new THREE.Color(0x0a0d24);

    const panels = [
      { pos: [0, 12, 6], rot: [Math.PI / 3, 0, 0], size: [22, 8], col: 0xd8f3ff, int: 4.2 },
      { pos: [-12, 4, 4], rot: [0, Math.PI / 2.4, 0], size: [14, 10], col: 0x67e8f9, int: 4.8 },
      { pos: [12, 2, 4], rot: [0, -Math.PI / 2.4, 0], size: [14, 10], col: 0xf9a8d4, int: 4.4 },
      { pos: [0, -10, 4], rot: [-Math.PI / 2, 0, 0], size: [18, 12], col: 0x4f46e5, int: 2.5 }
    ];
    const tempMeshes = [];
    for (const p of panels) {
      const m = new THREE.Mesh(
        new THREE.PlaneGeometry(p.size[0], p.size[1]),
        new THREE.MeshBasicMaterial({ color: p.col, side: THREE.DoubleSide })
      );
      m.material.color.multiplyScalar(p.int);
      m.position.set(...p.pos);
      m.rotation.set(...p.rot);
      envScene.add(m);
      tempMeshes.push(m);
    }

    if (envRT) envRT.dispose();
    envRT = pmrem.fromScene(envScene, 0.035);
    scene.environment = envRT.texture;
    for (const m of tempMeshes) {
      m.geometry.dispose();
      m.material.dispose();
    }
  }

  const hudRefreshes = [];
  const registerHud = (fn) => hudRefreshes.push(fn);
  const refreshAllHud = () => {
    document.title = t().docTitle;
    for (const fn of hudRefreshes) fn();
    requestRender();
  };

  /* 1. Custom 3D Cosmic Sky Dome */
  // A small, tileable noise field for the wide clouds and thin dark dust lanes.
  const noise = new Uint8Array(256 * 256);
  for (let i = 0; i < noise.length; i++) noise[i] = Math.random() * 256;
  const cloudMap = new THREE.DataTexture(noise, 256, 256, THREE.RedFormat);
  cloudMap.wrapS = cloudMap.wrapT = THREE.RepeatWrapping;
  cloudMap.magFilter = cloudMap.minFilter = THREE.LinearFilter;
  cloudMap.needsUpdate = true;

  const skyUniforms = {
    uCloud: { value: cloudMap },
    uTime: { value: 0 }
  };
  const skyShader = `
    uniform float uTime;

    uniform sampler2D uCloud;

    float wisps(vec2 p) {
      float density = 0.0;
      float weight = 0.52;
      for (int i = 0; i < 5; i++) {
        density += weight * texture2D(uCloud, p).r;
        p = mat2(1.79, 1.12, -1.12, 1.79) * p;
        weight *= 0.5;
      }
      return density;
    }

    vec3 skyColor(vec3 dir) {
      vec3 normal = normalize(vec3(-0.43, 1.0, -0.02));
      float latitude = dot(dir, normal);
      vec2 uv = vec2(dot(dir, vec3(1.0, 0.43, 0.55)), latitude);
      float billow = wisps(uv * vec2(0.038, 0.065) + 0.31 + uTime * 0.00006);
      float filaments = wisps(uv * vec2(0.14, 0.38) + billow * 0.046);
      float band = latitude + 0.15 * (billow - 0.5) + 0.048 * (filaments - 0.5);
      float haze = exp(-12.0 * band * band);
      float density = smoothstep(0.13, 0.92, billow * 0.78 + filaments * 0.22);
      float sides = smoothstep(0.05, 0.58, abs(dir.x));
      vec3 night = mix(vec3(0.038, 0.057, 0.15), vec3(0.14, 0.15, 0.33), smoothstep(0.28, 1.0, 0.5 - dir.y));
      vec3 tint = mix(vec3(0.44, 0.26, 0.46), vec3(0.16, 0.38, 0.53), smoothstep(-0.38, 0.36, dir.x));
      vec3 clouds = tint * haze * (0.24 + 0.72 * density) * (0.29 + 0.71 * sides);
      float dawn = exp(-12.0 * pow(abs(dir.y - 0.24 * dir.x + 0.23), 2.0));
      clouds += vec3(0.24, 0.13, 0.14) * dawn * density * sides;
      return night + clouds;
    }
  `;
  const skyFault = {
    uSkyCut: { value: new THREE.Vector4() },
    uSkyPull: { value: new THREE.Vector3() },
    uAperture: { value: new THREE.Vector4() },
    uProfile: { value: new THREE.Vector3() }
  };
  // The nebula samples a bent ray. The point stars stretch tangentially
  // along the same field, without distorting any foreground geometry.
  const skyShear = `
    ${cutProfile}
    uniform vec4 uSkyCut;
    uniform vec3 uSkyPull;
    vec2 cutPoint(vec3 view, vec2 tangent, vec2 axis) {
      vec2 ray = view.xy / -view.z - uSkyCut.xy;
      return vec2(dot(ray, tangent), dot(ray, axis)) / dot(axis, axis);
    }

    float tipPull(vec2 p) {
      float front = abs(p.x) - uAperture.x;
      float reach = 1. - smoothstep(0., 1., abs(front) * (front > 0. ? 2.3 : 0.68));
      return uSkyPull.x * reach * exp(-3.2 * abs(p.y));
    }
    vec4 splitSky(vec3 view) {
      if (view.z >= 0.) return vec4(0.);
      vec2 axis = uSkyCut.zw;
      vec2 tangent = vec2(axis.y, -axis.x);
      vec2 p = cutPoint(view, tangent, axis);
      if (abs(p.x) > uAperture.x + 0.48 || abs(p.y) > 2.) return vec4(0.);
      float pull = tipPull(p);
      float side = smoothstep(-0.015, 0.015, p.y) * 2. - 1.;
      vec2 shift = tangent * clamp(p.x * 5., -1., 1.) * (0.10 + 0.24 * side) + axis * side * 0.16;
      float height = lipHeight(p.x);
      float facing = smoothstep(-0.08, 0.08, p.y + height * 0.5);
      vec2 n = mix(normalize(vec2(-lipSlope(p.x), -1.)), vec2(0., 1.), facing);
      float d = max(0., max(p.y, -p.y - height)) * abs(n.y);
      float falloff = exp(-d * 5.7);
      float lens = falloff * smoothstep(0., 0.25, height) * (1. - smoothstep(0.52, 0.78, d));
      vec2 deflect = tangent * (n.x + 0.26 * p.x) + axis * n.y;
      shift = shift * pull + deflect * lens * 0.53;
      return vec4(shift, pull, lens) * uSkyPull.z;
    }
  `;
  const skyMesh = new THREE.Mesh(
    new THREE.SphereGeometry(92, 48, 32),
    new THREE.ShaderMaterial({
      uniforms: { ...skyUniforms, ...skyFault },
      side: THREE.BackSide,
      depthWrite: false,
      vertexShader: `
        varying vec3 vDir;
        void main() {
          vDir = normalize(position);
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }
      `,
      fragmentShader: `
        varying vec3 vDir;
        ${skyShader}
        ${skyShear}
        void main() {
          vec3 dir = vDir;
          float flux = 1.;
          if (uSkyPull.z > 0.) {
            vec3 view = mat3(viewMatrix) * dir;
            vec4 slip = splitSky(view);
            dir += vec3(slip.xy * view.z, 0.) * mat3(viewMatrix);
            flux += slip.w * (1.5 - 1.8 * slip.w);
          }
          gl_FragColor = vec4(skyColor(normalize(dir)) * max(0.35, flux), 1.0);
        }
      `
    })
  );
  skyMesh.renderOrder = -100;
  scene.add(skyMesh);

  /* 2. 2,600 Galactic-Band & Deep-Space Starfield + Shooting Stars */
  const STAR_COUNT = 6400;
  const starPos = new Float32Array(STAR_COUNT * 3);
  const starSize = new Float32Array(STAR_COUNT);
  const starPhase = new Float32Array(STAR_COUNT);
  const starTone = new Float32Array(STAR_COUNT);
  const starSparkle = new Float32Array(STAR_COUNT);
  const mwNormal = new THREE.Vector3(-0.43, 1, -0.02).normalize();
  const mwBasisU = new THREE.Vector3(1, 0, 0).cross(mwNormal).normalize();
  const mwBasisV = new THREE.Vector3().crossVectors(mwNormal, mwBasisU).normalize();
  const _starVec = new THREE.Vector3();

  for (let i = 0; i < STAR_COUNT; i++) {
    if (i < STAR_COUNT * 0.4) {
      const a = Math.random() * Math.PI * 2;
      const spread = (Math.random() + Math.random() - 1) * 0.24;
      _starVec
        .copy(mwBasisU)
        .multiplyScalar(Math.cos(a))
        .addScaledVector(mwBasisV, Math.sin(a))
        .addScaledVector(mwNormal, spread)
        .normalize();
    } else {
      const theta = Math.random() * 2 * Math.PI;
      const phi = Math.acos(2 * Math.random() - 1);
      _starVec.set(Math.sin(phi) * Math.cos(theta), Math.cos(phi), Math.sin(phi) * Math.sin(theta));
    }
    const r = 20 + Math.random() * 52;
    starPos[i * 3] = _starVec.x * r;
    starPos[i * 3 + 1] = _starVec.y * r;
    starPos[i * 3 + 2] = _starVec.z * r;
    const isHeroStar = Math.random() < 0.045;
    starSparkle[i] = isHeroStar ? 1.0 : 0.0;
    starSize[i] = isHeroStar ? 16 + Math.random() * 16 : 3.5 + Math.random() * 7.5;
    starPhase[i] = Math.random() * Math.PI * 2;
    starTone[i] = Math.random();
  }
  const starGeo = new THREE.BufferGeometry();
  starGeo.setAttribute("position", new THREE.BufferAttribute(starPos, 3));
  starGeo.setAttribute("aSize", new THREE.BufferAttribute(starSize, 1));
  starGeo.setAttribute("aPhase", new THREE.BufferAttribute(starPhase, 1));
  starGeo.setAttribute("aTone", new THREE.BufferAttribute(starTone, 1));
  starGeo.setAttribute("aSparkle", new THREE.BufferAttribute(starSparkle, 1));
  const starUniforms = {
    uTime: { value: 0 },
    uPixelRatio: { value: Math.min(window.devicePixelRatio || 1, 2) }
  };
  const starMat = new THREE.ShaderMaterial({
    uniforms: { ...starUniforms, ...skyFault },
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      attribute float aSize;
      attribute float aPhase;
      attribute float aTone;
      attribute float aSparkle;
      uniform float uTime;
      uniform float uPixelRatio;
      varying float vTwinkle;
      varying float vTone;
      varying float vSparkle;
      varying vec4 vSplit;
      ${skyShear}
      // Forward-map each original star, separate from the inverse lookup
      // for the nebula. Use the fixed chord to choose a bank so a star does
      // not switch sides as the curved edge sweeps over its old position.
      vec4 pushStar(inout vec3 view) {
        if (uSkyPull.y <= 0. || view.z >= 0.) return vec4(0.);
        vec2 axis = uSkyCut.zw;
        vec2 tangent = vec2(axis.y, -axis.x);
        vec2 p = cutPoint(view, tangent, axis);
        if (abs(p.x) > uAperture.x + 0.48 || abs(p.y) > 1.8) return vec4(0.);

        float pull = tipPull(p);
        float strength = uSkyPull.y;
        float slide = clamp(2. * p.x, -1., 1.) * 0.13 * pull * strength;
        float x = p.x + slide;
        float height = max(0., lipHeight(x));
        float nearBank = 1. - smoothstep(0., 0.018, p.y);
        float edge = height * nearBank;
        float reach = smoothstep(0., 0.24, height);
        float depth = smoothstep(20., 72., length(position));
        float pad = (0.052 + 0.055 * (1. - nearBank) + 0.033 * depth) * reach + 0.10 * pull;

        // Compress the swept interval into a band outside the opening.
        // The soft maximum joins the untouched sky with a continuous slope.
        float overlap = edge + pad * max(1., strength) - 0.82 * abs(p.y);
        float feather = 0.24 * (reach + pull);
        float join = max(0., feather - abs(overlap));
        float push = max(0., overlap) + 0.25 * join * join / max(feather, 0.0001);
        float side = 1. - 2. * nearBank;
        view.xy -= view.z * (slide * tangent + side * push * min(1., strength) * axis);

        // Orient the streak by the *new* edge normal, independent of travel.
        float slope = lipSlope(x) * nearBank;
        vec2 normal = axis + tangent * slope;
        // Fade the full-displacement streak as the point returns. Sampling
        // the shrinking gap instead would brighten it again during release.
        float distance = max(0., abs(p.y) + push - edge);
        float lens = exp(-5.7 * distance) * reach;
        return vec4(normal, pull * strength, lens * strength);
      }
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.0);
        vec4 slip = pushStar(mv.xyz);
        vTwinkle = 0.52 + 0.29 * sin(uTime * 0.82 + aPhase);
        vTone = aTone;
        vSparkle = aSparkle;
        float size = aSize * (20.0 / max(1.0, -mv.z)) * (0.76 + 0.24 * vTwinkle);
        // Keep the few large diffraction stars from spanning the aperture.
        slip.zw *= min(1., 10. / size);
        vSplit = vec4(slip.xy * vec2(1., -1.), slip.zw);
        gl_PointSize = uPixelRatio * (size + min(7., size * 2.) * slip.z) * (1. + 5. * slip.z + 7. * slip.w);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying float vTwinkle;
      varying float vTone;
      varying float vSparkle;
      varying vec4 vSplit;
      void main() {
        vec2 uv = (gl_PointCoord - 0.5) * (1. + 5. * vSplit.z + 7. * vSplit.w);
        float ghost = 0.;
        if (vSplit.z + vSplit.w > 0.) {
          float magnitude = length(vSplit.xy);
          vec2 dir = magnitude > 0.000001 ? vSplit.xy / magnitude : vec2(1., 0.);
          vec2 tangent = vec2(-dir.y, dir.x);
          float along = dot(uv, dir);
          float across = dot(uv, tangent);
          float lens = vSplit.w;
          along += 0.035 * lens * across * across;
          across /= 1. + 13. * lens;
          float halfGap = 1.45 * vSplit.z;
          float echo = along + halfGap;
          ghost = vSplit.z * exp(-64. * across * across) *
                  (1.1 * exp(-46. * echo * echo) + 0.47 * exp(-16. * max(0., abs(along) - halfGap)));
          uv = dir * (along - halfGap) + tangent * across;
        }
        float core = exp(-dot(uv, uv) * mix(46.0, 30.0, vSparkle));
        float sh = exp(-abs(uv.y) * 24.0) * exp(-abs(uv.x) * 4.5);
        float sv = exp(-abs(uv.x) * 24.0) * exp(-abs(uv.y) * 4.5);
        float s = clamp(core + ghost + vSparkle * 0.8 * (sh + sv), 0.0, 1.0);
        if (s < 0.025) discard;
        vec3 iceCyan = vec3(0.55, 0.92, 1.0);
        vec3 champGold = vec3(1.0, 0.9, 0.72);
        vec3 lavender = vec3(0.84, 0.72, 1.0);
        vec3 pureWhite = vec3(0.96, 0.98, 1.0);
        vec3 col = vTone < 0.34 ? iceCyan : (vTone < 0.58 ? champGold : (vTone < 0.78 ? lavender : pureWhite));
        gl_FragColor = vec4(col, s * min(1., vTwinkle + vSplit.z + vSplit.w) * 0.92);
      }
    `
  });
  const starField = new THREE.Points(starGeo, starMat);
  scene.add(starField);

  const hudCameraGroup = new THREE.Group();
  hudCameraGroup.position.set(0, 0, -9);
  camera.add(hudCameraGroup);
  const brandHud = makeCanvasTex(680, 168, drawBrand);
  const brandMesh = new THREE.Mesh(
    new THREE.PlaneGeometry(3.05, 0.75),
    new THREE.MeshBasicMaterial({ map: brandHud.tex, transparent: true, depthTest: false, depthWrite: false })
  );
  brandMesh.renderOrder = 16;
  hudCameraGroup.add(brandMesh);

  const TAN_HALF_FOV = Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5));
  const camCtrl = {
    pendingYaw: 0,
    pendingPitch: 0,
    dist: 13.0,
    baseDist: 13.0,
    targetDist: 13.0,
    detailDist: 13.0,
    farDist: 13.0,
    framingDist: 13.0,
    depth: 13.0,
    nearX: 0,
    farY: 0
  };

  function sizeViewport() {
    const w = window.innerWidth;
    const h = Math.max(window.innerHeight, 1);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (renderer.getPixelRatio() !== dpr) renderer.setPixelRatio(dpr);
    if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
      renderer.setSize(w, h, false);
    }
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    starUniforms.uPixelRatio.value = dpr;
    camCtrl.baseDist = camera.aspect < 0.85 ? 18.6 : camera.aspect < 1.35 ? 14.4 : 13.0;
    camCtrl.dist = camCtrl.targetDist = camCtrl.baseDist;
  }

  // Compose camera-local rotations so crossing either pole never flips the up vector.
  camera.rotation.x = -0.089;
  const initialView = camera.quaternion.clone();
  // Scale the distance and dimensions together to preserve the opening shot.
  const riftDistance = 94;
  const riftScale = riftDistance * TAN_HALF_FOV * 6.8;
  const riftCenter = new THREE.Vector3();
  const focus = new THREE.Vector3();
  const inverseView = new THREE.Quaternion();
  function positionCamera(shakeOffX = 0, shakeOffY = 0, wide = 0, detail = 0, panorama = 0) {
    // Shift the orbit pivot from the avatar to the rift in all three axes.
    // The avatar's depth still governs dragging and its viewport bounds.
    // Perspective depth steps grow with distance squared. Keep the thin hull
    // layers distinct on zoom-out without clipping the HUD at depth 9.
    const near = THREE.MathUtils.clamp(0.1 * (camCtrl.dist / riftDistance) ** 2, 0.1, 5);
    if (camera.near !== near) {
      camera.near = near;
      camera.updateProjectionMatrix();
    }
    focus.copy(riftCenter).applyQuaternion(inverseView.copy(camera.quaternion).invert());
    camCtrl.depth = camCtrl.dist + focus.z * wide;
    // Compose from zoom alone. The opening comes in from outside the frame
    // at the middle stop, then the whole flight path fits at the far stop.
    // Keep the shaft on the download button's centreline at both zoom stops.
    const offsetX = camCtrl.nearX * (1 - detail);
    const offsetY = THREE.MathUtils.lerp(0.065, 0.04, detail);
    camera.position.set(
      shakeOffX + (focus.x - riftScale * offsetX) * wide,
      shakeOffY + (focus.y - riftScale * THREE.MathUtils.lerp(offsetY, camCtrl.farY, panorama)) * wide,
      camCtrl.depth
    ).applyQuaternion(camera.quaternion);
    camera.position.y -= 0.1;
    camera.updateMatrixWorld();
    // Keep the sky around the viewer even beyond the original sky dome.
    skyMesh.position.copy(camera.position);
    starField.position.set(0, 0, -camCtrl.baseDist).applyQuaternion(camera.quaternion).add(camera.position);
  }

  function layoutBrand() {
    const isNarrow = camera.aspect < 0.85;
    const halfH = 9 * Math.tan(THREE.MathUtils.degToRad(camera.fov * 0.5));
    const halfW = halfH * camera.aspect;
    const padX = isNarrow ? 0.22 : 0.52;
    const padY = isNarrow ? 0.42 : 0.52;

    const topY = halfH - padY;
    const hudScale = isNarrow ? Math.min(0.6, (halfW * 2 - padX * 2 - 0.16) / 5.05) : 1;
    brandMesh.scale.setScalar(hudScale);
    brandMesh.position.set(-halfW + padX + (3.05 * hudScale) / 2, topY, 0);
    return { halfH, halfW, padX, topY, hudScale };
  }

  // Present the actual sky and wordmark before building the PBR scene.
  sizeViewport();
  positionCamera();
  layoutBrand();
  renderer.render(scene, camera);
  if (!reducedMotion.matches && !document.hidden) {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    focused = document.hasFocus();
  }

  const meteorGeo = new THREE.BufferGeometry().setFromPoints([
    new THREE.Vector3(-3.2, 1.76, 0),
    new THREE.Vector3(-1.28, 0.704, 0),
    new THREE.Vector3(-0.16, 0.088, 0),
    new THREE.Vector3(0, 0, 0)
  ]);
  meteorGeo.setAttribute("color", new THREE.Float32BufferAttribute([
    0, 0, 0,
    0.09, 0.15, 0.28,
    0.44, 0.70, 0.95,
    1, 1, 1
  ], 3));
  const meteorMat = new THREE.LineBasicMaterial({
    vertexColors: true,
    depthWrite: false,
    transparent: true,
    opacity: 0,
    blending: THREE.AdditiveBlending
  });
  const meteor = new THREE.Line(meteorGeo, meteorMat);
  const meteorHead = new THREE.Points(
    new THREE.BufferGeometry().setFromPoints([new THREE.Vector3()]),
    new THREE.PointsMaterial({
      color: 0xe2f6ff, size: 2, sizeAttenuation: false, transparent: true,
      depthWrite: false, blending: THREE.AdditiveBlending
    })
  );
  meteor.add(meteorHead);
  scene.add(meteor);
  const meteorState = { active: false, p: 0, nextAt: 1.8, sx: -12, sy: 8 };

  /* 3. Dynamic Cosmic Lighting Rig */
  const hemiLight = new THREE.HemisphereLight(0xdff2ff, 0x3b2a5e, 1.05);
  scene.add(hemiLight);
  const keyLight = new THREE.DirectionalLight(0xfff6f0, 1.45);
  keyLight.position.set(4.5, 7.5, 8.5);
  scene.add(keyLight);

  const cyanLight = new THREE.PointLight(0x67e8f9, 20, 24, 1.4);
  const sakuraLight = new THREE.PointLight(0xf9a8d4, 18, 24, 1.4);
  scene.add(cyanLight, sakuraLight);

  starField.renderOrder = -3;
  const rift = createRift(skyUniforms.uTime);
  skyFault.uSkyCut.value = rift.skyCut;
  skyFault.uSkyPull.value = rift.skyPull;
  skyFault.uAperture.value = rift.aperture;
  skyFault.uProfile.value = rift.profile;
  gravLensUniforms.uContact.value = rift.contact.value;
  gravLensUniforms.uExitPoint.value.copy(rift.exitPoint);
  rift.root.quaternion.copy(initialView);
  scene.add(rift.root);
  rift.root.scale.setScalar(riftScale);

  /* Near-field dust */
  const DUST_COUNT = 78;
  const dustPos = new Float32Array(DUST_COUNT * 3);
  const dustSize = new Float32Array(DUST_COUNT);
  const dustPhase = new Float32Array(DUST_COUNT);
  const dustTone = new Float32Array(DUST_COUNT);
  const dustVel = [];
  for (let i = 0; i < DUST_COUNT; i++) {
    dustPos[i * 3] = (Math.random() - 0.5) * 26;
    dustPos[i * 3 + 1] = (Math.random() - 0.5) * 14;
    dustPos[i * 3 + 2] = -9 + Math.random() * 13;
    dustSize[i] = 4 + Math.random() * 10;
    dustPhase[i] = Math.random() * Math.PI * 2;
    dustTone[i] = Math.random();
    dustVel.push({
      vx: (Math.random() - 0.5) * 0.22,
      vy: 0.04 + (Math.random() - 0.5) * 0.14,
      vz: (Math.random() - 0.5) * 0.14
    });
  }
  const dustGeo = new THREE.BufferGeometry();
  dustGeo.setAttribute("position", new THREE.BufferAttribute(dustPos, 3));
  dustGeo.setAttribute("aSize", new THREE.BufferAttribute(dustSize, 1));
  dustGeo.setAttribute("aPhase", new THREE.BufferAttribute(dustPhase, 1));
  dustGeo.setAttribute("aTone", new THREE.BufferAttribute(dustTone, 1));
  const dustUniforms = {
    uTime: { value: 0 },
    uPixelRatio: { value: Math.min(window.devicePixelRatio || 1, 2) }
  };
  const dustPoints = new THREE.Points(
    dustGeo,
    new THREE.ShaderMaterial({
      uniforms: dustUniforms,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      vertexShader: `
        attribute float aSize; attribute float aPhase; attribute float aTone;
        uniform float uTime; uniform float uPixelRatio;
        varying float vAlpha; varying float vTone;
        void main() {
          vec4 mv = modelViewMatrix * vec4(position, 1.0);
          vAlpha = 0.24 + 0.19 * sin(uTime * 0.58 + aPhase);
          vTone = aTone;
          gl_PointSize = aSize * uPixelRatio * (15.0 / max(1.0, -mv.z));
          gl_Position = projectionMatrix * mv;
        }
      `,
      fragmentShader: `
        varying float vAlpha; varying float vTone;
        void main() {
          vec2 uv = gl_PointCoord - 0.5;
          float glow = exp(-dot(uv, uv) * 14.0);
          if (glow < 0.02) discard;
          vec3 c1 = vec3(0.48, 0.92, 1.0);
          vec3 c2 = vec3(0.84, 0.72, 1.0);
          vec3 c3 = vec3(0.98, 0.95, 1.0);
          vec3 col = vTone < 0.4 ? c1 : (vTone < 0.75 ? c2 : c3);
          gl_FragColor = vec4(col, glow * vAlpha * 0.65);
        }
      `
    })
  );
  scene.add(dustPoints);

  /* 6. True 360-Degree VRM Anime Character (ZERO speech bubbles!) */
  const nanikaRoot = new THREE.Group();
  nanikaRoot.rotation.order = "YXZ";
  nanikaRoot.position.set(0, 0.12, 0);
  scene.add(nanikaRoot);

  let avatarReady = false;
  const nanikaModel = createNanikaVrm(THREE, {
    modelUrl: "./assets/models/nanika.vrm",
    reducedMotion: reducedMotion.matches,
    onLoaded: () => {
      avatarReady = true;
      if (!reducedMotion.matches) {
        spawnArrivalVeil(new THREE.Vector3(0, 0.15, 0.25));
      }
      requestRender();
    },
    onError: () => {
      nanikaModel.hitMesh.layers.disableAll();
      requestRender();
    }
  });
  nanikaRoot.add(nanikaModel.root);

  /* Reactive 3D Particles & Click Shockwaves */
  const texHeart = makeParticleSpriteTexture("heart");
  const texStar = makeParticleSpriteTexture("star");
  const texFlame = makeParticleSpriteTexture("flame");
  const texVapor = makeParticleSpriteTexture("vapor");
  const texMist = makeParticleSpriteTexture("mist");
  const texFrost = makeParticleSpriteTexture("frost");
  const texMagicRune = makeRuneCircleTexture();
  const burstParticles = [];

  /* Capped Pooled 3D Game-Prop VFX (Shader-Driven Fireball, Frost Lance, Astral Rift & Glide Wake) */
  const MAX_PROP_FX = 420;
  const UP_AXIS = new THREE.Vector3(0, 1, 0);
  const geoFrostSplinter = new THREE.ConeGeometry(0.085, 0.66, 5);

  const geoImpactRing = new THREE.RingGeometry(0.22, 0.36, 40);
  const geoShockwave = new THREE.PlaneGeometry(3.6, 3.6);
  const geoGlideRibbon = new THREE.PlaneGeometry(0.065, 1.65);

  const _vLookTarget = new THREE.Vector3();
  const _vPropWorld = new THREE.Vector3();
  const _vVfxOrigin = new THREE.Vector3();
  const _vFireDir = new THREE.Vector3();
  const _vTipWorld = new THREE.Vector3();
  const _vTipNdc = new THREE.Vector3();
  const _vDragCamDir = new THREE.Vector3();
  const _vDlWorld = new THREE.Vector3();
  const _vSparkleVel = new THREE.Vector3();
  const _vChillOrigin = new THREE.Vector3();
  const _vChillVel = new THREE.Vector3();
  const _vCamRight = new THREE.Vector3();
  const _vCamUp = new THREE.Vector3();
  const _vCamForward = new THREE.Vector3(0, 0, -1);
  const _vDragVel = new THREE.Vector3();
  const _vTeleportDepth = new THREE.Vector3();
  const _vMascotDragAnchor = new THREE.Vector3();
  const _vBlinkBase = new THREE.Vector3();
  const _vBlinkTarget = new THREE.Vector3();
  const _qTargetRot = new THREE.Quaternion();
  const _mAimBasis = new THREE.Matrix4();
  const _vAimUp = new THREE.Vector3();
  const _vAimRight = new THREE.Vector3();
  const _ePropIdle = new THREE.Euler();

  function updateCameraBasis() {
    camera.getWorldDirection(_vCamForward);
    _vCamRight.setFromMatrixColumn(camera.matrixWorld, 0).normalize();
    _vCamUp.setFromMatrixColumn(camera.matrixWorld, 1).normalize();
  }

  const combatLight = new THREE.PointLight(0xffffff, 0, 14, 1.5);
  scene.add(combatLight);
  const combatFxState = { lightIntensity: 0, shakeAmp: 0 };

  function pulseCombatImpact(worldPos, colorHex, intensity = 5.5, shake = 0.05) {
    combatLight.position.copy(worldPos);
    combatLight.color.setHex(colorHex);
    combatFxState.lightIntensity = Math.max(combatFxState.lightIntensity, intensity);
    combatFxState.shakeAmp = Math.min(0.11, combatFxState.shakeAmp + shake);
  }

  const propFx = [];

  function releaseFxEntry(entry) {
    scene.remove(entry.obj);
    if (typeof entry.recycle === "function") {
      entry.recycle();
      return;
    }
    if (Array.isArray(entry.mats)) {
      for (const m of entry.mats) m?.dispose();
    }
  }

  function pushPropFx(entry) {
    if (propFx.length >= MAX_PROP_FX) {
      // Dense shatter bursts must not evict a live shot or the avatar's fold.
      const expendable = propFx.findIndex(fx => fx.kind !== "iceBolt" && fx.kind !== "fireball" && fx.kind !== "fold");
      if (expendable < 0) {
        releaseFxEntry(entry);
        return;
      }
      releaseFxEntry(propFx.splice(expendable, 1)[0]);
    }
    scene.add(entry.obj);
    propFx.push(entry);
  }

  function makeFxPool(maxSize, createFn, disposeFn) {
    const free = [];
    return {
      acquire() {
        return free.length > 0 ? free.pop() : createFn();
      },
      release(item) {
        if (free.length < maxSize) {
          free.push(item);
        } else {
          disposeFn(item);
        }
      }
    };
  }

  const { createProjectile, createSeal } = createProjectileEffects(makeFxPool, {
    mist: texMist, flame: texFlame, frost: texFrost, noise: cloudMap
  });
  const impactNormal = new THREE.Vector3();

  const flamePool = makeFxPool(
    96,
    () => {
      const mat = new THREE.SpriteMaterial({
        map: texFlame,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        opacity: 0.96
      });
      return { sp: new THREE.Sprite(mat), mat };
    },
    (item) => item.mat.dispose()
  );

  const sparkPool = makeFxPool(
    64,
    () => {
      const mat = new THREE.SpriteMaterial({
        map: texFrost,
        color: 0xa5f3fc,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        opacity: 0.9
      });
      return { sp: new THREE.Sprite(mat), mat };
    },
    (item) => item.mat.dispose()
  );

  const mistPool = makeFxPool(
    80,
    () => {
      const mat = new THREE.SpriteMaterial({
        map: texVapor,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        opacity: 0.34
      });
      return { sp: new THREE.Sprite(mat), mat };
    },
    (item) => item.mat.dispose()
  );

  const glideStreakPool = makeFxPool(
    40,
    () => {
      const mat = new THREE.MeshBasicMaterial({
        map: texMist,
        transparent: true,
        opacity: 0.48,
        side: THREE.DoubleSide,
        blending: THREE.AdditiveBlending,
        depthWrite: false
      });
      return { mesh: new THREE.Mesh(geoGlideRibbon, mat), mat };
    },
    (item) => item.mat.dispose()
  );

  const glideWispPool = makeFxPool(
    32,
    () => {
      const mat = new THREE.SpriteMaterial({
        map: texMist,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        opacity: 0.24
      });
      return { sp: new THREE.Sprite(mat), mat };
    },
    (item) => item.mat.dispose()
  );

  function spawnFireParticle(origin, dir, boost = 1, burning = false) {
    const slot = flamePool.acquire();
    const { sp, mat } = slot;
    mat.color.setHSL(0.015 + Math.random() * 0.066, 1.0, 0.54);
    mat.map = burning ? texVapor : texFlame;
    mat.rotation = burning ? Math.atan2(dir.dot(_vCamRight), -dir.dot(_vCamUp)) + Math.random() * 0.45 - 0.225 : 0;
    mat.opacity = burning ? 0.52 : 0.9;
    sp.position.copy(origin);
    sp.position.x += (Math.random() - 0.5) * 0.14;
    sp.position.y += (Math.random() - 0.5) * 0.14;
    const baseSc = (burning ? 0.38 + Math.random() * 0.36 : 0.13 + Math.random() * 0.23) * boost;
    sp.scale.set(baseSc, baseSc, 1);

    const spread = burning ? 1.65 : 0.65;
    const spd = (2.8 + Math.random() * 2.4) * boost;
    pushPropFx({
      kind: "flame",
      burning,
      obj: sp,
      mats: [mat],
      recycle: () => flamePool.release(slot),
      vx: dir.x * spd + (Math.random() - 0.5) * spread,
      vy: dir.y * spd + (burning ? 0.38 : 1.35) + (Math.random() - 0.32) * spread,
      vz: dir.z * spd + (Math.random() - 0.5) * spread,
      baseSc,
      life: 0,
      maxLife: 0.42 + Math.random() * 0.28
    });
  }

  function spawnImpactRing(origin, colorHex, maxScale = 4.6, maxLife = 0.32) {
    const mat = new THREE.MeshBasicMaterial({
      color: colorHex,
      transparent: true,
      opacity: 0.92,
      side: THREE.DoubleSide,
      depthWrite: false,
      blending: THREE.AdditiveBlending
    });
    const ring = new THREE.Mesh(geoImpactRing, mat);
    ring.position.copy(origin);
    ring.lookAt(camera.position);
    pushPropFx({
      kind: "impactRing",
      obj: ring,
      mats: [mat],
      mat,
      maxScale,
      vx: 0,
      vy: 0,
      vz: 0,
      life: 0,
      maxLife
    });
  }

  function spawnFrostSparkle(origin, driftVec = null, opts = {}) {
    const slot = sparkPool.acquire();
    const { sp, mat } = slot;
    mat.color.setHex(opts.color ?? 0xe0f2fe);
    mat.opacity = opts.opacity ?? 0.92;
    sp.position.copy(origin);
    const baseSc = (opts.scale ?? 1.0) * (0.24 + Math.random() * 0.24);
    sp.scale.set(baseSc, baseSc, 1);
    pushPropFx({
      kind: "spark",
      obj: sp,
      mats: [mat],
      mat,
      recycle: () => sparkPool.release(slot),
      vx: (driftVec?.x || 0) + (Math.random() - 0.5) * 0.9,
      vy: (driftVec?.y || 0.4) + (Math.random() - 0.5) * 0.9,
      vz: (driftVec?.z || 0) + (Math.random() - 0.5) * 0.9,
      baseSc,
      life: 0,
      maxLife: opts.maxLife ?? 0.45 + Math.random() * 0.28
    });
  }

  function spawnFrostMist(origin, driftVec = null, scale = 1.0, opts = {}) {
    const slot = mistPool.acquire();
    const { sp, mat } = slot;
    mat.map = texVapor;
    mat.rotation = Math.random() * Math.PI * 2;
    mat.blending = opts.softVapor ? THREE.NormalBlending : THREE.AdditiveBlending;
    mat.color.setHex(opts.color || (Math.random() < 0.5 ? 0x7dd3fc : 0x38bdf8));
    mat.opacity = opts.opacity ?? 0.34 + Math.random() * 0.14;
    sp.position.copy(origin);
    sp.position.x += (Math.random() - 0.5) * 0.25;
    sp.position.y += (Math.random() - 0.5) * 0.25;
    const baseSc = (0.72 + Math.random() * 0.48) * scale;
    sp.scale.set(baseSc, baseSc, 1);
    pushPropFx({
      kind: "frostMist",
      obj: sp,
      mats: [mat],
      mat,
      recycle: () => mistPool.release(slot),
      baseOpacity: mat.opacity,
      gravity: opts.gravity || 0,
      vx: (driftVec?.x || 0) + (Math.random() - 0.5) * 0.65,
      vy: (driftVec?.y ?? 0.25) + (Math.random() - 0.5) * 0.45,
      vz: (driftVec?.z || 0) + (Math.random() - 0.5) * 0.45,
      baseSc,
      life: 0,
      maxLife: opts.maxLife || 0.36 + Math.random() * 0.18
    });
  }

  function spawnIceShardBurst(origin) {
    for (let k = 0; k < 14; k++) {
      const a = (k / 14) * Math.PI * 2 + Math.random() * 0.35;
      const spd = 3.4 + Math.random() * 3.4;
      const mat = new THREE.MeshBasicMaterial({
        color: k % 2 === 0 ? 0xf0f9ff : 0x38bdf8,
        transparent: true,
        opacity: 0.95,
        blending: THREE.AdditiveBlending,
        depthWrite: false
      });
      const shard = new THREE.Mesh(geoFrostSplinter, mat);
      shard.position.copy(origin);
      shard.scale.setScalar(1.0 + Math.random() * 0.65);
      shard.rotation.set(Math.random() * 6, Math.random() * 6, Math.random() * 6);
      pushPropFx({
        kind: "iceShard",
        obj: shard,
        mats: [mat],
        mat,
        vx: Math.cos(a) * spd,
        vy: Math.sin(a) * spd + 0.85,
        vz: (Math.random() - 0.5) * 2.2,
        life: 0,
        maxLife: 0.44 + Math.random() * 0.16
      });
    }
  }

  function spawnPortalEcho(origin, colorHex = 0x67e8f9) {
    const ang = Math.random() * Math.PI * 2;
    const rad = 0.28 + Math.random() * 0.27;
    _vChillOrigin.set(origin.x + Math.cos(ang) * rad, origin.y + Math.sin(ang) * rad, origin.z + 0.08);
    _vSparkleVel.set(Math.cos(ang) * 0.35, Math.sin(ang) * 0.35 + 0.18, 0.12);
    spawnFrostSparkle(_vChillOrigin, _vSparkleVel, {
      color: colorHex,
      scale: 0.44,
      opacity: 0.72,
      maxLife: 0.55
    });
  }

  /* Synchronized cosmic starlight veil masking loadingCore -> character materialization */
  function spawnArrivalVeil(origin) {
    for (let k = 0; k < 16; k++) {
      const spPos = new THREE.Vector3(
        origin.x + (Math.random() - 0.5) * 1.9,
        origin.y - 2.1 + Math.random() * 2.8,
        origin.z + 0.25 + (Math.random() - 0.5) * 0.4
      );
      spawnFrostSparkle(spPos, new THREE.Vector3((Math.random() - 0.5) * 0.75, 1.65 + Math.random() * 1.15, 0.15));
    }
  }

  /* Rising sapphire-cyan arcane motes when resting to recover Mana */
  function spawnManaMote(origin) {
    const useStar = Math.random() < 0.35;
    const palette = [0x38bdf8, 0x6ee7b7, 0xbae6fd];
    const slot = mistPool.acquire();
    const { sp, mat } = slot;
    mat.map = useStar ? texFrost : texMist;
    mat.rotation = 0;
    mat.blending = THREE.AdditiveBlending;
    mat.color.setHex(palette[Math.floor(Math.random() * palette.length)]);
    mat.opacity = useStar ? 0.72 : 0.48;
    const angle = Math.random() * Math.PI * 2;
    const r = 0.45 + Math.random() * 0.75;
    sp.position.set(origin.x + Math.cos(angle) * r, origin.y - 1.15 + Math.random() * 1.2, origin.z + Math.sin(angle) * 0.45);
    const baseSc = useStar ? 0.28 + Math.random() * 0.22 : 0.38 + Math.random() * 0.32;
    sp.scale.set(baseSc, baseSc, 1);
    pushPropFx({
      kind: "manaMote",
      obj: sp,
      mats: [mat],
      mat,
      recycle: () => mistPool.release(slot),
      baseSc,
      baseOpacity: mat.opacity,
      vx: -Math.sin(angle) * 0.45,
      vy: 1.1 + Math.random() * 0.9,
      vz: Math.cos(angle) * 0.25,
      life: 0,
      maxLife: 0.75 + Math.random() * 0.4
    });
  }

  /* Sword Saint low-hover skimming ground wind streaks & trailing moonlit afterimage wisps */
  const _vTrailDir = new THREE.Vector3();
  const _vGlideOrigin = new THREE.Vector3();

  function spawnGlideWake(mascotPos, trailDir, speedNorm = 0) {
    _vTrailDir.copy(trailDir);
    if (_vTrailDir.lengthSq() < 0.001) _vTrailDir.set(-1, 0, 0);
    _vTrailDir.normalize();

    _vGlideOrigin.set(
      mascotPos.x + (Math.random() - 0.5) * 1.15,
      mascotPos.y - 1.5 + (Math.random() - 0.5) * 0.36,
      mascotPos.z + (Math.random() - 0.5) * 0.55
    );
    const streakSlot = glideStreakPool.acquire();
    const { mesh: streak, mat: streakMat } = streakSlot;
    streakMat.color.setHex(Math.random() < 0.55 ? 0xe0f2fe : 0xa7f3d0);
    streakMat.opacity = 0.48 + speedNorm * 0.18;
    streak.position.copy(_vGlideOrigin);
    streak.quaternion.setFromUnitVectors(UP_AXIS, _vTrailDir);
    streak.scale.set(0.7 + Math.random() * 0.55, 0.85 + speedNorm * 0.8 + Math.random() * 0.45, 1);
    const spd = 9.5 + Math.random() * 6.0 + speedNorm * 4.5;
    pushPropFx({
      kind: "glideStreak",
      obj: streak,
      mats: [streakMat],
      mat: streakMat,
      recycle: () => glideStreakPool.release(streakSlot),
      baseOpacity: streakMat.opacity,
      vx: _vTrailDir.x * spd,
      vy: _vTrailDir.y * spd * 0.25 + (Math.random() - 0.5) * 0.25,
      vz: _vTrailDir.z * spd * 0.25,
      life: 0,
      maxLife: 0.2 + Math.random() * 0.1
    });

    if (Math.random() < 0.52) {
      const wispSlot = glideWispPool.acquire();
      const { sp: wisp, mat: wispMat } = wispSlot;
      wispMat.color.setHex(Math.random() < 0.5 ? 0xbae6fd : 0xa7f3d0);
      wispMat.opacity = 0.22 + Math.random() * 0.1;
      wisp.position.set(
        mascotPos.x + _vTrailDir.x * (0.25 + Math.random() * 0.4),
        mascotPos.y - 0.55 + Math.random() * 1.15,
        mascotPos.z - 0.14 + (Math.random() - 0.5) * 0.25
      );
      const baseSc = 0.65 + Math.random() * 0.45 + speedNorm * 0.25;
      wisp.scale.set(baseSc * 1.85, baseSc * 0.48, 1);
      const wispSpd = 3.4 + Math.random() * 2.2 + speedNorm * 2.0;
      pushPropFx({
        kind: "glideWisp",
        obj: wisp,
        mats: [wispMat],
        mat: wispMat,
        recycle: () => glideWispPool.release(wispSlot),
        vx: _vTrailDir.x * wispSpd,
        vy: 0.28 + (Math.random() - 0.5) * 0.4,
        vz: _vTrailDir.z * 0.4,
        baseSc,
        baseOpacity: wispMat.opacity,
        life: 0,
        maxLife: 0.26 + Math.random() * 0.12
      });
    }
  }

  const STARDUST_COLORS = [0xfef3c7, 0x7dd3fc, 0xd8b4fe, 0xf0f9ff];
  function spawnBurst(origin, count, kind = "mix") {
    const isStarBurst = kind === "star";
    if (isStarBurst) {
      camera.updateMatrixWorld();
      _vCamRight.setFromMatrixColumn(camera.matrixWorld, 0).normalize();
      _vCamUp.setFromMatrixColumn(camera.matrixWorld, 1).normalize();
    }
    for (let i = 0; i < count; i++) {
      const useHeart = kind === "heart" || (kind === "mix" && Math.random() < 0.55);
      const sp = new THREE.Sprite(
        new THREE.SpriteMaterial({
          map: useHeart ? texHeart : texStar,
          color: isStarBurst ? STARDUST_COLORS[(i + Math.floor(Math.random() * 4)) % STARDUST_COLORS.length] : 0xffffff,
          transparent: true,
          depthWrite: false,
          blending: THREE.AdditiveBlending,
          opacity: isStarBurst ? 0.92 : 0.95
        })
      );
      sp.position.copy(origin);
      const baseSc = isStarBurst ? 0.075 + Math.random() * 0.14 : 0.28 + Math.random() * 0.34;
      sp.scale.set(baseSc, baseSc, 1);
      scene.add(sp);
      const a = Math.random() * Math.PI * 2;
      if (isStarBurst) {
        const spd = 1.8 + Math.random() * 2.6;
        const ca = Math.cos(a) * spd;
        const sa = Math.sin(a) * spd;
        burstParticles.push({
          sp,
          baseSc,
          vx: _vCamRight.x * ca + _vCamUp.x * sa,
          vy: _vCamRight.y * ca + _vCamUp.y * sa,
          vz: _vCamRight.z * ca + _vCamUp.z * sa,
          gravity: 0,
          drag: 4.4,
          twinklePhase: Math.random() * Math.PI * 2,
          life: 0,
          maxLife: 0.48 + Math.random() * 0.28
        });
      } else {
        const spd = 1.5 + Math.random() * 2.6;
        burstParticles.push({
          sp,
          baseSc,
          vx: Math.cos(a) * spd,
          vy: 1.1 + Math.random() * 2.2,
          vz: (Math.random() - 0.5) * 2.0,
          gravity: 2.0,
          drag: 1.4,
          twinklePhase: 0,
          life: 0,
          maxLife: 0.75 + Math.random() * 0.5
        });
      }
    }
  }

  const shockwaves = [];
  function spawnShockwave(pos) {
    while (shockwaves.length >= 8) {
      const oldest = shockwaves.shift();
      scene.remove(oldest.ring);
      oldest.mat.dispose();
    }
    const mat = new THREE.ShaderMaterial({
      uniforms: {
        uProgress: { value: 0 },
        uRot: { value: Math.random() * Math.PI * 2 },
        uTint: { value: Math.random() }
      },
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      side: THREE.DoubleSide,
      vertexShader: `
        varying vec2 vUv;
        void main() {
          vUv = uv;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }
      `,
      fragmentShader: `
        uniform float uProgress;
        uniform float uRot;
        uniform float uTint;
        varying vec2 vUv;

        void main() {
          vec2 p = (vUv - 0.5) * 2.0;
          float r = length(p);
          float ang = atan(p.y, p.x);

          float flash = pow(max(0.0, 1.0 - uProgress * 2.7), 2.0);
          float cr = cos(uRot);
          float sr = sin(uRot);
          vec2 rp = mat2(cr, -sr, sr, cr) * p;
          float spH = exp(-abs(rp.y) * 58.0) * exp(-abs(rp.x) * (6.2 + uProgress * 9.0));
          float spV = exp(-abs(rp.x) * 58.0) * exp(-abs(rp.y) * (6.2 + uProgress * 9.0));
          float core = exp(-r * r * 115.0);
          float centerGlow = (spH + spV) * 0.92 + core * 1.15;

          float e1 = 1.0 - pow(1.0 - uProgress, 3.2);
          float r1 = 0.05 + e1 * 0.78;
          float w1 = mix(0.015, 0.0075, uProgress);
          float d1 = abs(r - r1);
          float ring1Core = exp(-(d1 * d1) / (w1 * w1 * 1.4));
          float ring1Halo = exp(-(d1 * d1) / (w1 * w1 * 24.0)) * 0.34;

          float p2 = clamp((uProgress - 0.04) / 0.94, 0.0, 1.0);
          float e2 = 1.0 - pow(1.0 - p2, 2.8);
          float r2 = 0.03 + e2 * 0.56;
          float w2 = mix(0.012, 0.006, p2);
          float d2 = abs(r - r2);
          float rotAng = ang + uRot + uProgress * 0.75;
          float arcMask = smoothstep(0.18, 0.42, abs(sin(rotAng * 2.0)));
          float tickMask = pow(max(0.0, cos(rotAng * 6.0)), 14.0) * exp(-pow(abs((r - r2) / 0.034), 2.0));
          float ring2 = (exp(-(d2 * d2) / (w2 * w2 * 1.6)) * arcMask + tickMask * 0.72) * (1.0 - p2 * 0.3);

          float glintMask = 0.0;
          for (int k = 0; k < 4; k++) {
            float ga = -uRot - uProgress * 0.75 + float(k) * 1.5707963;
            vec2 gp = vec2(cos(ga), sin(ga)) * r2;
            vec2 gd = abs(p - gp);
            float gDist = gd.x + gd.y;
            glintMask += exp(-gDist * 44.0);
          }

          vec3 cCyan = vec3(0.49, 0.83, 0.99);
          vec3 cViolet = vec3(0.77, 0.71, 0.99);
          vec3 cGold = vec3(0.99, 0.90, 0.54);
          vec3 cWhite = vec3(0.98, 0.99, 1.0);

          vec3 astralTint = mix(cCyan, cViolet, clamp(uTint + uProgress * 0.35, 0.0, 1.0));
          vec3 col = vec3(0.0);
          col += mix(cGold, cWhite, 0.65) * centerGlow * flash;
          col += (cWhite * ring1Core + astralTint * (ring1Core * 0.75 + ring1Halo));
          col += mix(cGold, cWhite, 0.35) * (ring2 * 0.85 + glintMask * 0.95);

          float edgeMask = (1.0 - smoothstep(0.76, 0.98, r));
          float alphaFade = pow(1.0 - uProgress, 1.25);
          float alpha = clamp(
            (centerGlow * flash + ring1Core + ring1Halo + ring2 + glintMask) * edgeMask * alphaFade,
            0.0,
            1.0
          );
          gl_FragColor = vec4(col * edgeMask * alphaFade, alpha);
        }
      `
    });
    const ring = new THREE.Mesh(geoShockwave, mat);
    ring.position.copy(pos);
    ring.lookAt(camera.position);
    scene.add(ring);
    shockwaves.push({ ring, mat, age: 0, maxAge: 0.68 });
  }

  const matChampagneGold = new THREE.MeshStandardMaterial({
    color: 0xfde68a,
    emissive: 0x78350f,
    emissiveIntensity: 0.35,
    metalness: 0.88,
    roughness: 0.16,
    envMapIntensity: 2.3
  });

  /* 7. 4 Interactive 3D Anime Game Props (Hover VFX + Grab & Cast + Smooth Spring Return) */
  const wingsGroup = new THREE.Group();
  scene.add(wingsGroup);

  function makeFlameStaffProp(pivot) {
    const body = new THREE.Group();
    body.rotation.z = -0.32;
    pivot.add(body);

    /* Blackened Obsidian-Damascus Shaft + Brushed Champagne-Gold Filigree */
    const shaftMat = new THREE.MeshPhysicalMaterial({
      color: 0x16111f,
      metalness: 0.94,
      roughness: 0.16,
      clearcoat: 0.7,
      clearcoatRoughness: 0.1,
      envMapIntensity: 2.4
    });
    const shaft = new THREE.Mesh(new THREE.CylinderGeometry(0.038, 0.029, 1.4, 18), shaftMat);
    shaft.position.y = -0.18;
    body.add(shaft);

    mountSunburst(body);

    /* Living Convective Molten Solar-Star Plasma Core */
    const orbMat = new THREE.ShaderMaterial({
      uniforms: { ...skyUniforms, uBoost: { value: 0 } },
      vertexShader: `
        varying vec3 vNorm, vView, vPos;
        void main() {
          vPos = position;
          vNorm = normalMatrix * normal;
          vec4 mv = modelViewMatrix * vec4(position, 1.);
          vView = -mv.xyz;
          gl_Position = projectionMatrix * mv;
        }
      `,
      fragmentShader: `
        uniform float uTime, uBoost;
        uniform sampler2D uCloud;
        varying vec3 vNorm, vView, vPos;
        void main() {
          float facing = clamp(dot(normalize(vNorm), normalize(vView)), 0., 1.);
          vec2 uv = vPos.xy * 0.043;
          uv.y -= uTime * 0.005;
          float roll = texture2D(uCloud, uv).r;
          uv += 0.009 * vec2(roll, texture2D(uCloud, uv + 0.32).r);
          // A second projection keeps the turbulent surface from stretching into stripes as it turns.
          vec2 side = vPos.zy * 0.048 + vec2(0.58, -uTime * 0.007);
          float detail = texture2D(uCloud, (side + 0.006 * roll) * 2.45).r;
          float granules = texture2D(uCloud, (uv + side * 0.64) * 5.7).r;
          float heat = 0.43 * roll + 0.27 * detail + 0.11 * granules + 0.29 * facing + 0.14 * uBoost;
          vec3 col = mix(vec3(0.96,0.14,0.012), vec3(1.,0.68,0.065), smoothstep(0.33,0.78,heat));
          col += vec3(0.21,0.34,0.63) * smoothstep(0.64,0.91,heat);
          col += vec3(0.18,0.73,0.46) * pow(1. - facing, 3.);
          gl_FragColor = vec4(col, 1.);
        }
      `
    });
    const orb = new THREE.Mesh(new THREE.SphereGeometry(0.225, 32, 24), orbMat);
    orb.position.set(0, 0.46, 0);
    body.add(orb);

    const solarCorona = createField("solar", skyUniforms, 2.03);
    solarCorona.position.copy(orb.position);
    body.add(solarCorona);

    const flameAuraMat = new THREE.SpriteMaterial({
      map: texFlame,
      color: 0xfb923c,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      opacity: 0.36
    });
    const flameAura = new THREE.Sprite(flameAuraMat);
    flameAura.position.set(0, 0.46, 0);
    flameAura.scale.set(0.92, 0.92, 1);
    body.add(flameAura);

    const tipMarker = new THREE.Object3D();
    tipMarker.position.copy(orb.position);
    body.add(tipMarker);

    /* Luxury Smoked-Obsidian & Brushed-Gold Provider Enamel Medallions */
    const coins = [];
    const obsidianCoinMat = new THREE.MeshPhysicalMaterial({
      color: 0x0b1022,
      metalness: 0.88,
      roughness: 0.14,
      clearcoat: 0.9,
      envMapIntensity: 2.2
    });
    const coinGeo = new THREE.CylinderGeometry(0.135, 0.135, 0.032, 26);
    const coinRimGeo = new THREE.TorusGeometry(0.136, 0.01, 10, 32);
    const providerKeys = ["codex", "claude", "antigravity"];
    for (let i = 0; i < 3; i++) {
      const holder = new THREE.Group();
      const coin = new THREE.Mesh(coinGeo, obsidianCoinMat);
      coin.rotation.x = Math.PI / 2;
      holder.add(coin);

      const coinRim = new THREE.Mesh(coinRimGeo, matChampagneGold);
      coinRim.position.z = 0.008;
      holder.add(coinRim);

      const faceHud = makeCanvasTex(128, 128, (ctx) => {
        const bg = ctx.createRadialGradient(64, 58, 6, 64, 64, 60);
        bg.addColorStop(0, "#1b233d");
        bg.addColorStop(1, "#0a0f20");
        ctx.beginPath();
        ctx.arc(64, 64, 58, 0, Math.PI * 2);
        ctx.fillStyle = bg;
        ctx.fill();

        ctx.beginPath();
        ctx.arc(64, 64, 54, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(245, 211, 140, 0.62)";
        ctx.lineWidth = 2.5;
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(64, 64, 41, 0, Math.PI * 2);
        ctx.fillStyle = "rgba(241, 245, 249, 0.94)";
        ctx.fill();

        const im = assetImages[providerKeys[i]];
        if (!im) return;
        ctx.save();
        ctx.beginPath();
        ctx.arc(64, 64, 39, 0, Math.PI * 2);
        ctx.clip();
        ctx.drawImage(im, 25, 25, 78, 78);
        ctx.restore();
      });
      loadAssetImage(providerKeys[i], "./assets/icons/providers/" + providerKeys[i] + ".png", () => {
        faceHud.redraw();
        requestRender();
      });
      const facePlane = new THREE.Mesh(
        new THREE.CircleGeometry(0.124, 24),
        new THREE.MeshBasicMaterial({ map: faceHud.tex, transparent: true })
      );
      facePlane.position.z = 0.019;
      holder.add(facePlane);

      const a = (i / 3) * Math.PI * 2;
      pivot.add(holder);
      coins.push({ holder, baseA: a });
    }

    return {
      kind: "staff",
      body,
      orb,
      orbMat,
      solarCorona,
      flameAura,
      flameAuraMat,
      tipMarker,
      coins,
      coinPhase: 0
    };
  }

  function makeGrimoirePageTexture(side) {
    const c = document.createElement("canvas");
    c.width = 256;
    c.height = 384;
    const ctx = c.getContext("2d");
    const grad = ctx.createLinearGradient(0, 0, 256, 0);
    grad.addColorStop(0, "#3d618d");
    grad.addColorStop(0.22, "#bcd2ef");
    grad.addColorStop(0.75, "#99bedd");
    grad.addColorStop(1, "#547699");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 256, 384);
    ctx.strokeStyle = "#123669";
    ctx.lineWidth = 6;
    ctx.strokeRect(12, 12, 232, 360);
    ctx.strokeStyle = "#83542a";
    ctx.lineWidth = 2;
    ctx.strokeRect(23, 23, 210, 338);

    ctx.save();
    ctx.translate(128, side < 0 ? 129 : 255);
    ctx.fillStyle = "#102d60";
    ctx.beginPath();
    ctx.arc(0, 0, 78, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#ecc688";
    ctx.lineWidth = 4;
    ctx.stroke();
    ctx.strokeStyle = "#77eaff";
    ctx.lineWidth = 6;
    for (let k = 0; k < 6; k++) {
      ctx.rotate(Math.PI / 3);
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(0, side < 0 ? 70 : 53);
      ctx.moveTo(-20, side < 0 ? 54 : 67);
      ctx.lineTo(0, 36);
      ctx.lineTo(20, side < 0 ? 54 : 67);
      ctx.moveTo(-11, 20);
      ctx.lineTo(11, 20);
      ctx.stroke();
    }
    ctx.restore();

    ctx.strokeStyle = "#163266";
    ctx.lineWidth = 4;
    for (let row = 0; row < 5; row++) {
      for (let j = 0; j < (row === 4 ? 6 : 10); j++) {
        const x = 43 + j * 18;
        const y = (side < 0 ? 233 : 42) + row * 25;
        ctx.beginPath();
        ctx.moveTo(x, y + 14);
        ctx.lineTo(x + 4, y);
        ctx.lineTo(x + 13, y + ((j * 7 + row * 3) % 17));
        if ((row + j) % 3) ctx.lineTo(x, y + 9);
        ctx.stroke();
      }
    }

    const tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    return tex;
  }

  function makeFrostGrimoireProp(pivot) {
    const body = new THREE.Group();
    body.rotation.set(0.14, -0.18, 0.06);
    pivot.add(body);

    /* Brushed Frost-Silver Filigree Metal + Midnight Velvet Leather Covers */
    const frostSilverMat = new THREE.MeshPhysicalMaterial({
      color: 0xe2f0ff,
      metalness: 0.94,
      roughness: 0.14,
      clearcoat: 0.8,
      envMapIntensity: 2.6
    });
    const velvetCoverMat = new THREE.MeshPhysicalMaterial({
      color: 0x0b1430,
      metalness: 0.18,
      roughness: 0.58,
      sheen: 0.85,
      sheenRoughness: 0.35,
      sheenColor: new THREE.Color(0x60a5fa),
      envMapIntensity: 1.6
    });

    const spine = new THREE.Mesh(createBeveledSlabGeo(0.095, 0.74, 0.025, 0.14, 0.01), velvetCoverMat);
    body.add(spine);
    for (const ry of [-0.26, -0.09, 0.09, 0.26]) {
      const rib = new THREE.Mesh(createBeveledSlabGeo(0.11, 0.028, 0.008, 0.155, 0.004), frostSilverMat);
      rib.position.y = ry;
      body.add(rib);
    }

    const leftCoverPivot = new THREE.Group();
    leftCoverPivot.position.set(-0.03, 0, 0);
    body.add(leftCoverPivot);

    const rightCoverPivot = new THREE.Group();
    rightCoverPivot.position.set(0.03, 0, 0);
    body.add(rightCoverPivot);

    const racks = [];
    const pages = [];
    const coverGeo = createBeveledSlabGeo(0.46, 0.72, 0.045, 0.035, 0.012);
    for (const [pivot, side] of [[leftCoverPivot, -1], [rightCoverPivot, 1]]) {
      const cover = new THREE.Mesh(coverGeo, velvetCoverMat);
      cover.position.x = side * 0.23;
      pivot.add(cover);
      const pageTex = makeGrimoirePageTexture(side);
      const pageMat = new THREE.MeshStandardMaterial({
        side: THREE.DoubleSide, map: pageTex, emissiveMap: pageTex,
        emissive: 0x31d8ff, emissiveIntensity: 0.5, roughness: 0.48
      });
      bindPages(pivot, side, pageMat);
      pages.push(pageMat);
      racks.push(mountGlacier(pivot, side));
    }

    /* Hovering Faceted Glacial Sapphire Crystal Gem above Spine */
    const spineGemMat = new THREE.MeshPhysicalMaterial({
      color: 0x7dd3fc,
      emissive: 0x0284c7,
      emissiveIntensity: 0.65,
      metalness: 0.1,
      roughness: 0.05,
      clearcoat: 1.0,
      iridescence: 0.85,
      envMapIntensity: 2.8,
      transparent: true,
      opacity: 0.94
    });
    const spineGem = new THREE.Mesh(new THREE.OctahedronGeometry(0.088, 0), spineGemMat);
    spineGem.scale.set(0.85, 1.35, 0.85);
    spineGem.position.set(0, 0.44, 0.04);
    body.add(spineGem);

    const coverSealMat = new THREE.MeshBasicMaterial({
      map: texMagicRune,
      color: 0x7dd3fc,
      transparent: true,
      opacity: 0.72,
      depthWrite: false
    });
    const crest = new THREE.PlaneGeometry(0.36, 0.36);
    for (const [pivot, side] of [[leftCoverPivot, -1], [rightCoverPivot, 1]]) {
      const seal = new THREE.Mesh(crest, coverSealMat);
      seal.position.set(0.23 * side, 0, -0.031);
      seal.rotation.y = Math.PI;
      pivot.add(seal);
    }

    /* Floating Arcane Frost Seal in front of Open Pages */
    const runeSealMat = new THREE.MeshBasicMaterial({
      map: texMagicRune,
      color: 0x7dd3fc,
      transparent: true,
      opacity: 0.28,
      side: THREE.DoubleSide,
      depthWrite: false,
      blending: THREE.AdditiveBlending
    });
    const runeSeal = new THREE.Mesh(new THREE.PlaneGeometry(1.14, 1.14), runeSealMat);
    runeSeal.position.set(0, 0, 0.2);
    body.add(runeSeal);

    const frostHalo = createField("polar", skyUniforms, 2.48);
    frostHalo.position.set(0, -0.186, -0.04);
    body.add(frostHalo);

    const auraGlowMat = new THREE.SpriteMaterial({
      map: texMist,
      color: 0x38bdf8,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      opacity: 0.06
    });
    const auraGlow = new THREE.Sprite(auraGlowMat);
    auraGlow.position.set(0, 0, 0.16);
    auraGlow.scale.set(1.18, 1.18, 1);
    body.add(auraGlow);

    const muzzleMarker = new THREE.Object3D();
    muzzleMarker.position.set(0, 0.04, 0.34);
    body.add(muzzleMarker);

    return {
      kind: "book",
      body,
      leftCoverPivot,
      rightCoverPivot,
      spineGem,
      pages,
      racks,
      runeSeal,
      runeSealMat,
      frostHalo,
      auraGlow,
      auraGlowMat,
      muzzleMarker
    };
  }

  function makeWarpCubeProp(pivot) {
    const body = new THREE.Group();
    pivot.add(body);

    const dichroicMat = createVaultGlass(skyUniforms, skyShader);
    const base = new THREE.Mesh(createBeveledSlabGeo(0.534, 0.534, 0.065, 0.484, 0.025), dichroicMat);
    body.add(base);

    mountVault(body);
    const gate = createField("gate", skyUniforms, 2.04);
    pivot.add(gate);

    /* 4 Jewel-Cut Glossy Micro-Prisms on Front Crystal Plane */
    const tileColors = [0x1680ac, 0x5644cc, 0xa52985, 0x169c99];
    const tileGeo = createBeveledSlabGeo(0.155, 0.155, 0.039, 0.032, 0.01);
    const positions = [[-0.105, 0.105], [0.105, 0.105], [-0.105, -0.105], [0.105, -0.105]];
    const tiles = [];
    for (let i = 0; i < 4; i++) {
      const mat = new THREE.MeshPhysicalMaterial({
        color: tileColors[i],
        emissive: tileColors[i],
        emissiveIntensity: 0.55,
        roughness: 0.06,
        clearcoat: 1.0,
        iridescence: 0.7,
        envMapIntensity: 2.4
      });
      const tile = new THREE.Mesh(tileGeo, mat);
      tile.position.set(positions[i][0], positions[i][1], 0.305);
      body.add(tile);
      tiles.push({ tile, basePos: positions[i], mat });
    }

    return {
      kind: "cube",
      body,
      gate,
      tiles
    };
  }

  function makeVacuumBladeProp(pivot) {
    const body = new THREE.Group();
    body.rotation.z = 0.34;
    pivot.add(body);

    function createPhantomBladeMat({ coreHex, rimHex, opacity = 0.74, fadeBase = false }) {
      return new THREE.ShaderMaterial({
        uniforms: {
          uTime: { value: 0 },
          uBoost: { value: 0 },
          uOpacity: { value: opacity },
          uFadeBase: { value: fadeBase ? 1.0 : 0.0 },
          uCoreColor: { value: new THREE.Color(coreHex) },
          uRimColor: { value: new THREE.Color(rimHex) }
        },
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending,
        side: THREE.DoubleSide,
        vertexShader: `
          varying vec2 vUv; varying vec3 vNorm; varying vec3 vView; varying float vLocalY;
          void main() {
            vUv = uv;
            vLocalY = position.y;
            vNorm = normalize(normalMatrix * normal);
            vec4 mv = modelViewMatrix * vec4(position, 1.0);
            vView = normalize(-mv.xyz);
            gl_Position = projectionMatrix * mv;
          }
        `,
        fragmentShader: `
          uniform float uTime; uniform float uBoost; uniform float uOpacity; uniform float uFadeBase;
          uniform vec3 uCoreColor; uniform vec3 uRimColor;
          varying vec2 vUv; varying vec3 vNorm; varying vec3 vView; varying float vLocalY;
          void main() {
            float ndv = abs(dot(normalize(vNorm), normalize(vView)));
            float fres = pow(1.0 - clamp(ndv, 0.0, 1.0), 1.65);
            float wave = 0.5 + 0.5 * sin(vLocalY * 14.0 - uTime * 4.8);
            float vapor = 0.5 + 0.5 * sin(vLocalY * 42.0 - uTime * 9.5);
            float hiltFade = mix(1.0, smoothstep(0.05, 0.85, vUv.y), uFadeBase);
            float rimStrength = clamp(fres * 0.92 + vapor * 0.14, 0.0, 1.0);
            vec3 col = mix(uCoreColor, uRimColor, clamp(fres * 0.82 + wave * 0.25, 0.0, 1.0));
            col += vec3(0.88, 0.98, 1.0) * fres * (0.35 + uBoost * 0.35);
            float alpha = (0.14 + 0.14 * wave + rimStrength * 0.82) * hiltFade * uOpacity * (1.0 + uBoost * 0.28);
            gl_FragColor = vec4(col, clamp(alpha, 0.0, 0.98));
          }
        `
      });
    }

    /* Dissolving spectral moonlight hilt (fades gently into mist at base) */
    const gripMat = createPhantomBladeMat({ coreHex: "#38bdf8", rimHex: "#a7f3d0", opacity: 0.68, fadeBase: true });
    const gripLength = 0.42;
    const grip = new THREE.Mesh(new THREE.CylinderGeometry(0.024, 0.016, gripLength, 12), gripMat);
    grip.position.y = -0.24 - gripLength / 2;
    body.add(grip);

    /* Sleek translucent crescent tsuba guard + glowing pearl-jade soul core */
    const guardShape = new THREE.Shape();
    guardShape.moveTo(0, -0.036);
    guardShape.lineTo(0.21, 0.058);
    guardShape.lineTo(0.155, -0.022);
    guardShape.lineTo(0, -0.072);
    guardShape.lineTo(-0.155, -0.022);
    guardShape.lineTo(-0.21, 0.058);
    guardShape.closePath();
    const guardGeo = new THREE.ExtrudeGeometry(guardShape, {
      depth: 0.032,
      bevelEnabled: true,
      bevelThickness: 0.008,
      bevelSize: 0.008,
      bevelSegments: 2
    });
    guardGeo.center();
    const guardMat = createPhantomBladeMat({ coreHex: "#38bdf8", rimHex: "#6ee7b7", opacity: 0.46 });
    const guard = new THREE.Mesh(guardGeo, guardMat);
    guard.position.y = -0.24;
    guard.scale.set(0.81, 0.85, 1);
    body.add(guard);

    const coreGemMat = new THREE.MeshBasicMaterial({
      color: 0xd1fae5,
      transparent: true,
      opacity: 0.72,
      blending: THREE.AdditiveBlending,
      depthWrite: false
    });
    const guardGem = new THREE.Mesh(new THREE.OctahedronGeometry(0.034, 0), coreGemMat);
    guardGem.position.set(0, -0.24, 0.024);
    body.add(guardGem);

    const { blade, tipMarker } = createMoonblade(skyUniforms, skyShader);
    blade.position.y = -0.24;
    // The bottom third of the grip fades into the sky. Center the visible silhouette.
    const center = (blade.position.y + tipMarker.position.y + grip.position.y - gripLength / 6) * 0.5;
    body.add(blade);

    /* 2 Drifting Spectral Afterimage Silhouettes */
    const ghostSpecs = [
      { coreHex: "#6ee7b7", rimHex: "#e0f2fe", opacity: 0.065, lag: 0.75, scale: 0.98 },
      { coreHex: "#93c5fd", rimHex: "#c4b5fd", opacity: 0.042, lag: 1.35, scale: 0.94 }
    ];
    const ghosts = [];
    for (const gs of ghostSpecs) {
      const gGroup = new THREE.Group();
      const gMat = createPhantomBladeMat({ coreHex: gs.coreHex, rimHex: gs.rimHex, opacity: gs.opacity });
      const gBlade = new THREE.Mesh(blade.geometry, gMat);
      gBlade.position.copy(blade.position);
      const gGuard = new THREE.Mesh(guardGeo, gMat);
      gGuard.position.copy(guard.position);
      gGuard.scale.copy(guard.scale);
      gGroup.scale.setScalar(gs.scale);
      gGroup.add(gBlade, gGuard);
      body.add(gGroup);
      ghosts.push({ group: gGroup, mat: gMat, lag: gs.lag });
    }

    const qiAuraMat = new THREE.ShaderMaterial({
      uniforms: {
        uTime: { value: 0 },
        uBoost: { value: 0 }
      },
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      side: THREE.DoubleSide,
      vertexShader: `varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
      fragmentShader: `
        uniform float uTime; uniform float uBoost;
        varying vec2 vUv;
        void main() {
          vec2 p = (vUv - 0.5) * 2.0;
          vec2 q = vec2(p.x * 2.84, p.y * 0.88);
          float r = length(q);
          if (r > 0.98) discard;
          float ang = atan(q.y, q.x);
          float wispA = 0.5 + 0.5 * sin(q.y * 9.0 - uTime * 3.8 + sin(q.x * 6.0) * 1.2);
          float wispB = 0.5 + 0.5 * cos(ang * 4.0 + r * 6.0 - uTime * 4.4);
          float hole = smoothstep(0.11, 0.43, abs(q.x));
          float shimmer = exp(-abs(q.x) * 2.8) * exp(-q.y * q.y * 1.6) * (0.45 + wispA * 0.38 + wispB * 0.25);
          float outerMist = exp(-r * r * 2.4) * 0.38;
          float mask = (1.0 - smoothstep(0.48, 0.96, r));
          float alpha = (shimmer * 0.69 + outerMist * 0.34) * hole * mask * (0.55 + uBoost * 0.22);
          vec3 jade = vec3(0.28, 0.84, 0.68);
          vec3 cyan = vec3(0.25, 0.72, 0.96);
          vec3 col = mix(cyan, jade, 0.45 + wispA * 0.45);
          gl_FragColor = vec4(col, clamp(alpha, 0.0, 0.46));
        }
      `
    });
    const qiAura = new THREE.Mesh(new THREE.PlaneGeometry(1.14, 2.72), qiAuraMat);
    qiAura.position.set(0, blade.position.y + tipMarker.position.y * 0.5, -0.05);
    body.add(qiAura);

    const auraGlowMat = new THREE.SpriteMaterial({
      map: texMist,
      color: 0x7dd3fc,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      opacity: 0.06
    });
    const auraGlow = new THREE.Sprite(auraGlowMat);
    auraGlow.position.set(0, 0.28, 0.04);
    auraGlow.scale.set(0.88, 0.88, 1);
    body.add(auraGlow);

    return {
      kind: "blade",
      center,
      body,
      bladeMat: blade.material,
      gripMat,
      guardMat,
      coreGemMat,
      ghosts,
      qiAura,
      qiAuraMat,
      auraGlow,
      auraGlowMat,
      tipMarker,
      sheathFlash: 0
    };
  }

  const upper = { desktopPos: [2.78, 1.8, -0.86], mobilePos: [1.91, 1.9, -0.67], phase: 0.2 };
  const lower = { desktopPos: [3.48, -0.8, -0.68], mobilePos: [2.21, -0.8, -0.56], phase: 1.7 };
  const mirror = ([x, y, z]) => [-x, y, z];
  const satSpecs = [
    { key: "ai", row: upper, left: true, builder: makeFlameStaffProp },
    { key: "perf", row: lower, left: true, builder: makeVacuumBladeProp },
    { key: "apps", row: upper, left: false, builder: makeWarpCubeProp },
    { key: "clip", row: lower, left: false, builder: makeFrostGrimoireProp }
  ].map(({ key, row, left, builder }) => ({
    key, builder, phase: row.phase,
    desktopPos: left ? mirror(row.desktopPos) : row.desktopPos,
    mobilePos: left ? mirror(row.mobilePos) : row.mobilePos
  }));

  /* Whisper-Faint Celestial Companion Halo Arcs Framing Nanika's Fan-Arc Formation */
  const companionHaloGroup = new THREE.Group();
  wingsGroup.add(companionHaloGroup);

  const companionArcPrimaryMat = new THREE.LineBasicMaterial({
    vertexColors: true,
    transparent: true,
    opacity: 0.34,
    blending: THREE.AdditiveBlending,
    depthWrite: false
  });
  const companionArcEchoMat = new THREE.LineBasicMaterial({
    vertexColors: true,
    transparent: true,
    opacity: 0.16,
    blending: THREE.AdditiveBlending,
    depthWrite: false
  });

  function buildCompanionWingArc(p0, p1, p2, mat) {
    const curve = new THREE.QuadraticBezierCurve3(p0, p1, p2);
    const segs = 48;
    const pts = curve.getPoints(segs);
    const positions = new Float32Array((segs + 1) * 3);
    const colors = new Float32Array((segs + 1) * 3);
    const cTop = new THREE.Color(0x7dd3fc);
    const cBot = new THREE.Color(0xc4b5fd);
    const cMix = new THREE.Color();
    for (let i = 0; i <= segs; i++) {
      const t = i / segs;
      const p = pts[i];
      positions[i * 3] = p.x;
      positions[i * 3 + 1] = p.y;
      positions[i * 3 + 2] = p.z;
      const fade = Math.pow(Math.sin(t * Math.PI), 1.45);
      cMix.copy(cTop).lerp(cBot, t).multiplyScalar(fade);
      colors[i * 3] = cMix.r;
      colors[i * 3 + 1] = cMix.g;
      colors[i * 3 + 2] = cMix.b;
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    const line = new THREE.Line(geo, mat);
    companionHaloGroup.add(line);
    return line;
  }

  for (const s of [-1, 1]) {
    buildCompanionWingArc(
      new THREE.Vector3(s * 2.12, 2.42, -0.98),
      new THREE.Vector3(s * 3.68, 0.56, -0.82),
      new THREE.Vector3(s * 3.08, -1.55, -0.76),
      companionArcPrimaryMat
    );
    buildCompanionWingArc(
      new THREE.Vector3(s * 1.92, 2.24, -1.06),
      new THREE.Vector3(s * 3.32, 0.52, -0.9),
      new THREE.Vector3(s * 2.82, -1.36, -0.84),
      companionArcEchoMat
    );
  }

  const companionSockets = [];
  for (const spec of satSpecs) {
    const sMat = new THREE.SpriteMaterial({
      map: texMist,
      color: spec.key === "ai" ? 0xfdba74 : spec.key === "perf" ? 0xbae6fd : spec.key === "apps" ? 0xd8b4fe : 0x7dd3fc,
      transparent: true,
      opacity: 0.18,
      blending: THREE.AdditiveBlending,
      depthWrite: false
    });
    const sprite = new THREE.Sprite(sMat);
    sprite.position.set(spec.desktopPos[0], spec.desktopPos[1], spec.desktopPos[2] - 0.12);
    sprite.scale.set(0.48, 0.48, 1);
    companionHaloGroup.add(sprite);
    companionSockets.push({ sprite, mat: sMat, spec });
  }

  const satellites = [];
  for (const spec of satSpecs) {
    const pivot = new THREE.Group();
    pivot.position.set(...spec.desktopPos);
    wingsGroup.add(pivot);

    const art = spec.builder(pivot);

    const hitSphere = new THREE.Mesh(
      new THREE.SphereGeometry(art.kind === "cube" || art.kind === "book" ? 1.02 : 1.24, 12, 12),
      new THREE.MeshBasicMaterial({ visible: false })
    );
    pivot.add(hitSphere);

    satellites.push({
      spec,
      pivot,
      art,
      hitSphere,
      basePos: spec.desktopPos,
      pos: new THREE.Vector3(...spec.desktopPos),
      vel: new THREE.Vector3(),
      dragTarget: new THREE.Vector3(...spec.desktopPos),
      aimDir: new THREE.Vector3(spec.desktopPos[0] < 0 ? 0.55 : -0.55, 0.22, 0.65).normalize(),
      hoverScale: 1.0,
      hoverMix: 0,
      castMix: 0,
      emitAccum: 0,
      chillAccum: 0,
      warpAccum: 0,
      glideWakeAccum: 0,
      holdTime: 0,
      dragging: false,
      returning: false
    });
  }

  // Render after the spatial effects so refraction never distorts small text.
  const tooltipState = { key: null, alpha: 0, width: 0, height: 0 };
  const cardScene = new THREE.Scene();
  const cardWidth = CARD_WIDTH;
  const cardHeight = CARD_HEIGHT;
  const flavorTop = FLAVOR_TOP;

  const satCardHud = makeCanvasTex(cardWidth * 2, cardHeight * 2, (ctx) => {
    const key = tooltipState.key;
    if (!key) return;
    const info = t().sats[key];
    const tint = ITEM_TINT[key];
    const cost = `${MANA_COST[key]} MP`;
    const finisher = appState.lang === "en" ? "Empowered" : "强化";
    const mana = FINISHER_COST[key] ? `${cost}  ·  ${finisher} ${FINISHER_COST[key]} MP` : cost;
    ctx.save();
    ctx.scale(2, 2);
    drawItemFrame(ctx, tint);
    drawItemEmblem(ctx, key, tint);
    ctx.textBaseline = "middle";
    ctx.font = `700 21px ${SYSTEM_FONT}`;
    ctx.fillStyle = "#fff4d9";
    ctx.fillText(info.label, 82, 32, cardWidth - 107);
    ctx.font = `500 12px ${SYSTEM_FONT}`;
    ctx.fillStyle = tint;
    ctx.fillText(info.slot, 83, 57);
    const starsX = 83 + ctx.measureText(info.slot).width + 13;
    ctx.fillStyle = "#ffda8d";
    for (let i = 0; i < 5; i++) {
      drawFourPointStar(ctx, starsX + i * 11, 57, 4.7, 1.6);
      ctx.fill();
    }
    ctx.fillStyle = tint;
    ctx.font = `700 16px ${SYSTEM_FONT}`;
    ctx.fillText(info.skill, 21, 103);
    ctx.textAlign = "right";
    ctx.font = `600 13px ${SYSTEM_FONT}`;
    ctx.fillText(mana, cardWidth - 21, 103);
    ctx.textAlign = "left";
    ctx.fillStyle = "#edf3ff";
    ctx.font = `500 14px ${SYSTEM_FONT}`;
    for (const [i, line] of info.lore.entries()) ctx.fillText(line, 21, 130 + 22 * i, cardWidth - 42);

    ctx.fillStyle = "#ecd7ae";
    ctx.textAlign = "center";
    ctx.font = `500 13px ${SYSTEM_FONT}`;
    ctx.fillText(info.flavor, cardWidth / 2, (flavorTop + cardHeight) / 2 - 1, cardWidth - 38);
    ctx.restore();
  });
  registerHud(() => {
    if (tooltipState.key) satCardHud.redraw();
  });

  const satCardFace = new THREE.Mesh(
    new THREE.PlaneGeometry(2, 2),
    new THREE.MeshBasicMaterial({
      map: satCardHud.tex, transparent: true, opacity: 0, depthTest: false, depthWrite: false, toneMapped: false
    })
  );
  satCardFace.visible = false;
  cardScene.add(satCardFace);

  // Sample the projected anchor only when opening or resizing. The HUD
  // stays still while the item continues its idle motion underneath.
  function positionItemCard(sat) {
    sat.pivot.getWorldPosition(_vTipWorld);
    _vTipNdc.copy(_vTipWorld).project(camera);
    const w = window.innerWidth;
    const h = window.innerHeight;
    const x = (_vTipNdc.x + 1) * w / 2;
    const y = (1 - _vTipNdc.y) * h / 2;
    const margin = 12;
    const clearance = Math.min(95, h * 0.082);
    const room = Math.min(x, w - x) - clearance - margin;
    const outside = room >= 310;
    const narrow = camera.aspect < 0.85;
    const upperRow = y < h / 2;
    const available = narrow ? h * (upperRow ? 0.30 : 0.275) : h - 2 * margin;
    const width = Math.min(cardWidth, w - 2 * margin, available * cardWidth / cardHeight,
      outside ? room : cardWidth);
    const height = width * cardHeight / cardWidth;
    const side = x < w / 2 ? -1 : 1;
    const halfW = width / 2;
    const halfH = height / 2;
    let cx = x + side * (halfW + clearance);
    let cy = y;
    if (narrow) {
      // Leave space for the top controls, face, and the download crest.
      cx = w / 2;
      cy = upperRow ? h * 0.77 - halfH : h * 0.085 + halfH;
    } else if (!outside) {
      cx = w < 640 ? w / 2 : x + side * halfW;
      cy = y + (upperRow ? 1 : -1) * (halfH + clearance * 1.35);
    }
    cx = THREE.MathUtils.clamp(cx, margin + halfW, w - margin - halfW);
    cy = THREE.MathUtils.clamp(cy, margin + halfH, h - margin - halfH);
    satCardFace.position.set(2 * Math.round(cx) / w - 1, 1 - 2 * Math.round(cy) / h, 0);
    tooltipState.width = width / w;
    tooltipState.height = height / h;
  }

  const hudLayoutState = { scale: 1, downloadY: 0 };

  /* 8. Camera-Locked Anime Cosmic RPG Download Crest + Sub-Banner + MP Gauge */
  const dlGroup = new THREE.Group();
  dlGroup.position.set(0, -2.18, 0);
  hudCameraGroup.add(dlGroup);

  const dlCapsule = new THREE.Group();
  dlGroup.add(dlCapsule);

  const dlAuraMat = new THREE.SpriteMaterial({
    map: texMist,
    color: 0x38bdf8,
    transparent: true,
    opacity: 0.18,
    blending: THREE.AdditiveBlending,
    depthTest: false,
    depthWrite: false
  });
  const dlAuraSprite = new THREE.Sprite(dlAuraMat);
  dlAuraSprite.scale.set(4.6, 1.35, 1);
  dlAuraSprite.position.z = -0.02;
  dlAuraSprite.renderOrder = 15;
  dlCapsule.add(dlAuraSprite);

  const dlMainHud = makeCanvasTex(1040, 240, (ctx, w, h) => {
    const label = downloadLabel();

    /* Outer tapered champagne-gold wing hairlines & celestial starlight accents */
    const wingY = h / 2;
    const wingGradL = ctx.createLinearGradient(8, wingY, 92, wingY);
    wingGradL.addColorStop(0, "rgba(244, 213, 141, 0)");
    wingGradL.addColorStop(1, "rgba(244, 213, 141, 0.92)");
    ctx.strokeStyle = wingGradL;
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.moveTo(8, wingY);
    ctx.lineTo(92, wingY);
    ctx.stroke();

    const wingGradR = ctx.createLinearGradient(w - 8, wingY, w - 92, wingY);
    wingGradR.addColorStop(0, "rgba(244, 213, 141, 0)");
    wingGradR.addColorStop(1, "rgba(244, 213, 141, 0.92)");
    ctx.strokeStyle = wingGradR;
    ctx.beginPath();
    ctx.moveTo(w - 8, wingY);
    ctx.lineTo(w - 92, wingY);
    ctx.stroke();

    ctx.fillStyle = "#bae6fd";
    drawFourPointStar(ctx, 48, wingY, 10, 3.4);
    ctx.fill();
    drawFourPointStar(ctx, w - 48, wingY, 10, 3.4);
    ctx.fill();

    /* Pointed Hexagonal Jewel-Cut Main Plaque */
    const bx = 92;
    const by = 24;
    const bw = w - 184;
    const bh = h - 48;
    const tipW = 54;
    pointedRibbonPath(ctx, bx, by, bw, bh, tipW);

    const fill = ctx.createLinearGradient(bx, by, bx + bw, by + bh);
    fill.addColorStop(0, "rgba(13, 21, 56, 0.88)");
    fill.addColorStop(0.5, "rgba(25, 31, 78, 0.92)");
    fill.addColorStop(1, "rgba(34, 20, 68, 0.88)");
    ctx.fillStyle = fill;
    ctx.fill();

    ctx.save();
    ctx.clip();
    const coreGlow = ctx.createRadialGradient(w / 2, h / 2, 18, w / 2, h / 2, bw * 0.45);
    coreGlow.addColorStop(0, "rgba(125, 211, 252, 0.22)");
    coreGlow.addColorStop(0.55, "rgba(244, 213, 141, 0.08)");
    coreGlow.addColorStop(1, "rgba(0, 0, 0, 0)");
    ctx.fillStyle = coreGlow;
    ctx.fillRect(bx, by, bw, bh);

    const topSheen = ctx.createLinearGradient(0, by, 0, by + bh * 0.52);
    topSheen.addColorStop(0, "rgba(255, 255, 255, 0.16)");
    topSheen.addColorStop(1, "rgba(255, 255, 255, 0)");
    ctx.fillStyle = topSheen;
    ctx.fillRect(bx, by, bw, bh * 0.52);
    ctx.restore();

    /* Double Ornate Gold-Cyan Filigree Borders */
    const borderGrad = ctx.createLinearGradient(bx, 0, bx + bw, 0);
    borderGrad.addColorStop(0, "#f4d58d");
    borderGrad.addColorStop(0.28, "#fff7db");
    borderGrad.addColorStop(0.5, "#7dd3fc");
    borderGrad.addColorStop(0.72, "#fff7db");
    borderGrad.addColorStop(1, "#f4d58d");
    pointedRibbonPath(ctx, bx, by, bw, bh, tipW);
    ctx.lineWidth = 3.2;
    ctx.strokeStyle = borderGrad;
    ctx.stroke();

    pointedRibbonPath(ctx, bx + 9, by + 9, bw - 18, bh - 18, Math.max(24, tipW - 10));
    ctx.lineWidth = 1.3;
    ctx.strokeStyle = "rgba(255, 247, 219, 0.34)";
    ctx.stroke();

    /* Tip Gem Studs & Top/Bottom Filigree Diamonds */
    ctx.fillStyle = "#f4d58d";
    drawDiamond(ctx, bx, wingY, 8);
    ctx.fill();
    drawDiamond(ctx, bx + bw, wingY, 8);
    ctx.fill();
    ctx.fillStyle = "#fffbeb";
    drawDiamond(ctx, bx, wingY, 3.8);
    ctx.fill();
    drawDiamond(ctx, bx + bw, wingY, 3.8);
    ctx.fill();

    ctx.fillStyle = "#f4d58d";
    drawDiamond(ctx, w / 2, by, 5.5);
    ctx.fill();
    drawDiamond(ctx, w / 2, by + bh, 5.5);
    ctx.fill();

    /* Crisp OS Emblem + Luminous Ivory-Gold Gradient Typography */
    ctx.font = `800 44px ${SYSTEM_FONT}`;
    const labelW = ctx.measureText(label).width;
    const iconSize = appState.os ? 44 : 0;
    const gap = 22;
    const startX = (w - (iconSize + gap + labelW)) / 2;
    const titleY = appState.version ? h / 2 - 14 : h / 2 + 1;

    ctx.save();
    ctx.shadowColor = "rgba(125, 211, 252, 0.52)";
    ctx.shadowBlur = 12;
    if (appState.os) drawOsMark(ctx, appState.os, startX, titleY - iconSize / 2, iconSize, "#fff8e7");

    const textGrad = ctx.createLinearGradient(0, titleY - 22, 0, titleY + 22);
    textGrad.addColorStop(0, "#ffffff");
    textGrad.addColorStop(0.65, "#f8fafc");
    textGrad.addColorStop(1, "#fde68a");
    ctx.fillStyle = textGrad;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(label, startX + iconSize + gap, titleY);
    ctx.restore();

    if (appState.version) {
      ctx.font = `700 22px ${SYSTEM_FONT}`;
      ctx.fillStyle = "rgba(244, 213, 141, 0.9)";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(`✦ ${appState.version} ✦`, w / 2, h / 2 + 34);
    }
  });
  registerHud(dlMainHud.redraw);

  const dlMainFace = new THREE.Mesh(
    new THREE.PlaneGeometry(4.15, 0.96),
    new THREE.MeshBasicMaterial({ map: dlMainHud.tex, transparent: true, depthTest: false, depthWrite: false })
  );
  dlMainFace.position.z = 0.02;
  dlMainFace.renderOrder = 16;
  dlCapsule.add(dlMainFace);

  const dlHit = new THREE.Mesh(
    new THREE.BoxGeometry(4.05, 0.92, 0.2),
    new THREE.MeshBasicMaterial({ visible: false })
  );
  dlCapsule.add(dlHit);

  /* Ornate Winged JRPG Secondary Sub-Banner ("Download other versions" / Windows) */
  const moreDlHud = makeCanvasTex(660, 100, (ctx, w, h) => {
    const label = `✦  ${t().moreDownloads}  ✦`;
    const cy = h / 2;

    const bgGrad = ctx.createLinearGradient(24, 0, w - 24, 0);
    bgGrad.addColorStop(0, "rgba(10, 15, 38, 0)");
    bgGrad.addColorStop(0.22, "rgba(12, 18, 46, 0.62)");
    bgGrad.addColorStop(0.78, "rgba(12, 18, 46, 0.62)");
    bgGrad.addColorStop(1, "rgba(10, 15, 38, 0)");
    ctx.fillStyle = bgGrad;
    ctx.fillRect(24, 16, w - 48, h - 32);

    ctx.font = `600 28px ${SYSTEM_FONT}`;
    const textW = ctx.measureText(label).width;
    const textHalf = textW / 2 + 24;
    const lineColor = "rgba(244, 213, 141, 0.78)";

    const lw = ctx.createLinearGradient(16, cy, w / 2 - textHalf, cy);
    lw.addColorStop(0, "rgba(244, 213, 141, 0)");
    lw.addColorStop(1, lineColor);
    ctx.strokeStyle = lw;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(16, cy);
    ctx.lineTo(w / 2 - textHalf, cy);
    ctx.stroke();

    const rw = ctx.createLinearGradient(w - 16, cy, w / 2 + textHalf, cy);
    rw.addColorStop(0, "rgba(244, 213, 141, 0)");
    rw.addColorStop(1, lineColor);
    ctx.strokeStyle = rw;
    ctx.beginPath();
    ctx.moveTo(w - 16, cy);
    ctx.lineTo(w / 2 + textHalf, cy);
    ctx.stroke();

    ctx.strokeStyle = lineColor;
    ctx.lineWidth = 1.8;
    drawDiamond(ctx, w / 2 - textHalf, cy, 4.5);
    ctx.stroke();
    drawDiamond(ctx, w / 2 + textHalf, cy, 4.5);
    ctx.stroke();

    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.shadowColor = "rgba(125, 211, 252, 0.35)";
    ctx.shadowBlur = 8;
    ctx.fillStyle = "#f5e9c9";
    ctx.fillText(label, w / 2, cy + 1);
  });
  registerHud(moreDlHud.redraw);
  const moreDlFace = new THREE.Mesh(
    new THREE.PlaneGeometry(2.65, 0.4),
    new THREE.MeshBasicMaterial({ map: moreDlHud.tex, transparent: true, opacity: 0.9, depthTest: false, depthWrite: false })
  );
  moreDlFace.position.set(0, -0.66, 0.04);
  moreDlFace.renderOrder = 16;
  dlGroup.add(moreDlFace);

  const manaState = {
    value: 100,
    max: 100,
    display: 100,
    drainGhost: 100,
    resting: false,
    exhaustedPropKey: null,
    restAnchorY: 0.12,
    lastSpendAt: -10,
    moteAccum: 0,
    lastDrawnKey: ""
  };

  /* Faceted Crystal RPG MP Gauge Perched Cleanly Above Download Crest */
  const manaHud = makeCanvasTex(540, 76, (ctx, w, h) => {
    const pct = THREE.MathUtils.clamp(manaState.display / manaState.max, 0, 1);
    const ghostPct = THREE.MathUtils.clamp(manaState.drainGhost / manaState.max, 0, 1);
    const valInt = Math.round(manaState.display);

    ctx.font = `800 18px ${SYSTEM_FONT}`;
    ctx.textBaseline = "middle";
    ctx.textAlign = "left";
    ctx.fillStyle = manaState.resting ? "#7dd3fc" : pct <= 0.28 ? "#c084fc" : "#f4d58d";
    ctx.fillText("MP", 16, 19);

    ctx.textAlign = "right";
    ctx.font = `700 17px ${SYSTEM_FONT}`;
    ctx.fillStyle = "#e2f0ff";
    ctx.fillText(`${valInt} / ${manaState.max}`, w - 16, 19);

    const barX = 14;
    const barY = 38;
    const barW = w - 28;
    const barH = 16;
    const cut = 6;
    chamferRectPath(ctx, barX, barY, barW, barH, cut);
    ctx.fillStyle = "rgba(8, 12, 32, 0.78)";
    ctx.fill();
    ctx.lineWidth = 1.6;
    ctx.strokeStyle = "rgba(244, 213, 141, 0.56)";
    ctx.stroke();

    const innerW = barW - 4;
    const fillW = Math.max(0, innerW * pct);
    const ghostW = Math.max(0, innerW * ghostPct);
    if (ghostW > fillW + 1 || fillW > 2) {
      ctx.save();
      chamferRectPath(ctx, barX + 2, barY + 2, innerW, barH - 4, 4);
      ctx.clip();
      if (ghostW > fillW + 1) {
        ctx.fillStyle = "rgba(255, 255, 255, 0.48)";
        ctx.fillRect(barX + 2 + fillW, barY + 2, ghostW - fillW, barH - 4);
      }
      if (fillW > 2) {
        const grad = ctx.createLinearGradient(barX, 0, barX + barW, 0);
        if (manaState.resting) {
          grad.addColorStop(0, "#0284c7");
          grad.addColorStop(0.55, "#38bdf8");
          grad.addColorStop(1, "#6ee7b7");
        } else if (pct <= 0.28) {
          grad.addColorStop(0, "#6d28d9");
          grad.addColorStop(1, "#c084fc");
        } else {
          grad.addColorStop(0, "#2563eb");
          grad.addColorStop(0.58, "#38bdf8");
          grad.addColorStop(1, "#a5f3fc");
        }
        ctx.fillStyle = grad;
        ctx.fillRect(barX + 2, barY + 2, fillW, barH - 4);

        /* Luminous leading edge highlight */
        ctx.fillStyle = "rgba(255, 255, 255, 0.9)";
        ctx.fillRect(barX + 2 + Math.max(0, fillW - 4), barY + 2, Math.min(4, fillW), barH - 4);
      }
      ctx.restore();
    }

    /* Discrete 10-MP segment notches */
    ctx.strokeStyle = "rgba(5, 8, 22, 0.72)";
    ctx.lineWidth = 1.6;
    for (let k = 1; k < 10; k++) {
      const tx = barX + 2 + (innerW * k) / 10;
      ctx.beginPath();
      ctx.moveTo(tx, barY + 1);
      ctx.lineTo(tx, barY + barH - 1);
      ctx.stroke();
    }

    /* End-cap crystal diamonds */
    ctx.fillStyle = "#f4d58d";
    drawDiamond(ctx, barX - 2, barY + barH / 2, 4.5);
    ctx.fill();
    drawDiamond(ctx, barX + barW + 2, barY + barH / 2, 4.5);
    ctx.fill();
    void h;
  });
  registerHud(manaHud.redraw);
  const manaBarFace = new THREE.Mesh(
    new THREE.PlaneGeometry(2.62, 0.36),
    new THREE.MeshBasicMaterial({ map: manaHud.tex, transparent: true, depthTest: false, depthWrite: false })
  );
  manaBarFace.position.set(0, 0.68, 0.06);
  manaBarFace.renderOrder = 16;
  dlGroup.add(manaBarFace);

  /* 9. Refined Anime Cosmic RPG Camera-Locked Top Bar */
  const hudRightRailTex = makeCanvasTex(396, 24, (ctx, w, h) => {
    const cy = h / 2;
    const rg = ctx.createLinearGradient(0, cy, w, cy);
    rg.addColorStop(0, "rgba(244, 213, 141, 0)");
    rg.addColorStop(0.18, "rgba(244, 213, 141, 0.55)");
    rg.addColorStop(0.55, "rgba(125, 211, 252, 0.55)");
    rg.addColorStop(0.84, "rgba(244, 213, 141, 0.55)");
    rg.addColorStop(1, "rgba(244, 213, 141, 0)");
    ctx.strokeStyle = rg;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(0, cy);
    ctx.lineTo(w, cy);
    ctx.stroke();
    ctx.fillStyle = "#f4d58d";
    drawDiamond(ctx, 101, cy, 4);
    ctx.fill();
    drawDiamond(ctx, 205, cy, 4);
    ctx.fill();
  });
  registerHud(hudRightRailTex.redraw);
  const hudRightRail = new THREE.Mesh(
    new THREE.PlaneGeometry(1.98, 0.1),
    new THREE.MeshBasicMaterial({ map: hudRightRailTex.tex, transparent: true, depthTest: false, depthWrite: false })
  );
  hudRightRail.renderOrder = 15;
  hudCameraGroup.add(hudRightRail);

  function makeMinimalCharm(wWorld, hWorld, wPx, hPx, accentHex, drawFn) {
    const hud = makeCanvasTex(wPx, hPx, (ctx, w, h) => {
      drawAnimeHudPlate(ctx, w, h, accentHex);
      drawFn(ctx, w, h);
    });
    registerHud(hud.redraw);
    const mesh = new THREE.Mesh(
      new THREE.PlaneGeometry(wWorld, hWorld),
      new THREE.MeshBasicMaterial({ map: hud.tex, transparent: true, depthTest: false, depthWrite: false })
    );
    mesh.renderOrder = 16;
    hudCameraGroup.add(mesh);
    return { mesh, hoverSc: 1 };
  }

  const githubCharm = makeMinimalCharm(1.18, 0.44, 236, 88, "#7dd3fc", (ctx, w, h) => {
    const ink = "#f8f5ec";
    drawGitHubMark(ctx, 34, h / 2 - 14, 28, ink);
    ctx.font = `700 25px ${SYSTEM_FONT}`;
    ctx.fillStyle = ink;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText("GitHub", 74, h / 2 + 1);
    ctx.fillStyle = "#f4d58d";
    drawFourPointStar(ctx, w - 26, 20, 4.5, 1.5);
    ctx.fill();
  });

  const langCharm = makeMinimalCharm(0.6, 0.44, 120, 88, "#a5f3fc", (ctx, w, h) => {
    ctx.font = `700 25px ${SYSTEM_FONT}`;
    ctx.fillStyle = "#f8f5ec";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(t().langCharm, w / 2, h / 2 + 1);
  });

  const soundCharm = makeMinimalCharm(0.56, 0.44, 112, 88, "#a5f3fc", (ctx, w, h) => {
    const cx = w / 2;
    const cy = h / 2;
    const isMuted = ost.muted;
    const isBlocked = ost.blocked;
    ctx.save();
    ctx.translate(cx - 4, cy);
    ctx.fillStyle = isMuted ? "rgba(203, 213, 225, 0.62)" : isBlocked ? "#f4d58d" : "#f8f5ec";
    ctx.beginPath();
    ctx.moveTo(-13, -5);
    ctx.lineTo(-6, -5);
    ctx.lineTo(3, -13);
    ctx.lineTo(3, 13);
    ctx.lineTo(-6, 5);
    ctx.lineTo(-13, 5);
    ctx.closePath();
    ctx.fill();

    if (isMuted) {
      ctx.strokeStyle = "#f472b6";
      ctx.lineWidth = 3.2;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(8, -7);
      ctx.lineTo(19, 7);
      ctx.moveTo(19, -7);
      ctx.lineTo(8, 7);
      ctx.stroke();
    } else {
      ctx.strokeStyle = isBlocked ? "#f4d58d" : "#7dd3fc";
      ctx.lineWidth = 2.8;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.arc(4, 0, 8, -0.68, 0.68);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(4, 0, 14, -0.74, 0.74);
      ctx.stroke();
    }
    ctx.restore();
  });

  const uiTargets = [
    { obj: soundCharm.mesh, type: "sound" },
    { obj: githubCharm.mesh, type: "github" },
    { obj: langCharm.mesh, type: "lang" },
    { obj: dlHit, type: "download" },
    { obj: moreDlFace, type: "moreDownloads" }
  ];
  const hudTargets = uiTargets.map((u) => u.obj);
  const raycastTargets = [...satellites.map((s) => s.hitSphere), nanikaModel.hitMesh];

  /* 10. Responsive Camera Framing */
  function updateResponsiveLayout() {
    tooltipState.width = 0;
    sizeViewport();
    const aspect = camera.aspect;
    const dpr = renderer.getPixelRatio();
    renderer.getDrawingBufferSize(_vDrawBufSize);
    const drawW = Math.max(2, _vDrawBufSize.x);
    const drawH = Math.max(2, _vDrawBufSize.y);
    if (screenTex.image.width !== drawW || screenTex.image.height !== drawH) {
      screenTex.dispose();
      screenTex = makeScreenFbTex(drawW, drawH);
      jceFreezeTex.dispose();
      jceFreezeTex = makeScreenFbTex(drawW, drawH);
      gravLensUniforms.tDiffuse.value = screenTex;
      jceSliceUniforms.tDiffuse.value = screenTex;
      jceFreezeQuadMat.uniforms.tDiffuse.value = jceFreezeTex;
      jceDropMat.uniforms.tDiffuse.value = jceFreezeTex;
    }
    const fieldW = Math.min(drawW, 1920);
    const fieldH = Math.min(drawH, 1200);
    if (jceFieldRT[0].width !== fieldW || jceFieldRT[0].height !== fieldH) {
      jceFieldRT[0].setSize(fieldW, fieldH);
      jceFieldRT[1].setSize(fieldW, fieldH);
    }
    gravLensUniforms.uAspect.value = aspect;
    jceStampUniforms.uAspect.value = aspect;
    jceSliceUniforms.uAspect.value = aspect;
    jcePerspCamera.aspect = aspect;
    jcePerspCamera.updateProjectionMatrix();
    if (jceState.mode !== "idle") {
      jceState.mode = "idle";
      jceBladeGlintMesh.visible = false;
      jceDropGeo.setDrawRange(0, 0);
      clearJceField();
    }
    dustUniforms.uPixelRatio.value = dpr;
    const isNarrow = aspect < 0.85;
    riftCenter.set(riftScale * (isNarrow ? 0.665 : 0.70), riftScale * 0.28, camCtrl.baseDist - riftDistance)
      .applyQuaternion(initialView);
    rift.root.position.copy(riftCenter);
    rift.root.position.y -= 0.1;
    const halfHeight = riftScale * Math.max(0.96, 1.06 / aspect);
    camCtrl.framingDist = Math.min(2900, halfHeight / TAN_HALF_FOV);
    const stops = zoomStops(aspect);
    camCtrl.detailDist = stops.detail;
    camCtrl.farDist = stops.far;
    camCtrl.nearX = 0.19 * THREE.MathUtils.smoothstep(aspect, 1.1, 1.55);
    // Lower the distant arc so its leading flare clears the wordmark.
    camCtrl.farY = -0.31 - 0.12 * (1 - THREE.MathUtils.smoothstep(aspect, 1.03, 1.4));
    wheelZoom = createWheelZoom(stops.detail);
    camera.far = Math.max(4000, camCtrl.farDist + 2 * riftScale);
    camera.updateProjectionMatrix();

    const haloScale = isNarrow ? 0.72 : 1.0;
    for (let si = 0; si < satellites.length; si++) {
      const sat = satellites[si];
      sat.basePos = isNarrow ? sat.spec.mobilePos : sat.spec.desktopPos;
      if (companionSockets[si]) {
        companionSockets[si].sprite.position.set(
          sat.basePos[0] / haloScale,
          sat.basePos[1] / haloScale,
          sat.basePos[2] / haloScale - 0.12
        );
      }
      if (!sat.dragging) {
        sat.pos.set(...sat.basePos);
        sat.vel.set(0, 0, 0);
      }
    }
    companionHaloGroup.scale.setScalar(haloScale);
    const { halfH, halfW, padX, topY, hudScale } = layoutBrand();
    hudLayoutState.downloadY = isNarrow ? -halfH + 1.05 : -2.18;
    dlGroup.position.set(0, hudLayoutState.downloadY, 0);
    dlGroup.scale.setScalar(isNarrow ? Math.min(0.66, (halfW * 2 - padX * 2) / 4.2) : 0.84);

    hudLayoutState.scale = hudScale;

    langCharm.mesh.scale.setScalar(hudScale * langCharm.hoverSc);
    githubCharm.mesh.scale.setScalar(hudScale * githubCharm.hoverSc);
    soundCharm.mesh.scale.setScalar(hudScale * soundCharm.hoverSc);

    const lW = 0.6 * hudScale;
    const gW = 1.18 * hudScale;
    const sW = 0.56 * hudScale;
    const gap = isNarrow ? 0.06 : 0.12;

    githubCharm.mesh.position.set(halfW - padX - gW / 2, topY, 0);
    langCharm.mesh.position.set(githubCharm.mesh.position.x - gW / 2 - gap - lW / 2, topY, 0);

    if (aspect < 0.92) {
      const row2Y = topY - 0.54 * hudScale;
      soundCharm.mesh.position.set(halfW - padX - sW / 2, row2Y, 0);
      hudRightRail.scale.setScalar(hudScale);
      hudRightRail.position.set((langCharm.mesh.position.x - lW / 2 + githubCharm.mesh.position.x + gW / 2) / 2, topY, -0.02);
    } else {
      soundCharm.mesh.position.set(langCharm.mesh.position.x - lW / 2 - gap - sW / 2, topY, 0);
      const leftEdge = soundCharm.mesh.position.x - sW / 2;
      const rightEdge = githubCharm.mesh.position.x + gW / 2;
      hudRightRail.scale.set((rightEdge - leftEdge + 0.16 * hudScale) / 1.98, hudScale, 1);
      hudRightRail.position.set((leftEdge + rightEdge) / 2, topY, -0.02);
    }
  }

  function stepCriticallyDampedAngle(val, vel, target, omega, dt) {
    let diff = ((target - val + Math.PI) % (Math.PI * 2)) - Math.PI;
    if (diff < -Math.PI) diff += Math.PI * 2;
    return stepCriticallyDamped(val, vel, val + diff, omega, dt);
  }

  function computeCombatAimDir(sat) {
    updateCameraBasis();
    const rx = sat.pos.x - mascotState.x;
    const ry = sat.pos.y - (mascotState.y + 0.25);
    const rz = sat.pos.z - mascotState.z;
    const rLen = Math.hypot(rx, ry, rz);
    if (rLen < 0.25) {
      return sat.aimDir.clone();
    }
    const dir = new THREE.Vector3(
      rx + sat.vel.x * 0.12 - _vCamForward.x * 0.22,
      ry + sat.vel.y * 0.12 - _vCamForward.y * 0.22,
      rz + sat.vel.z * 0.12 - _vCamForward.z * 0.22
    );
    if (dir.lengthSq() < 0.001) return sat.aimDir.clone();
    return dir.normalize();
  }

  // Fan out in the image plane, perpendicular to aim even on a horizontal shot.
  function volleyAxis(direction) {
    _vAimRight.crossVectors(direction, _vCamForward);
    if (_vAimRight.lengthSq() < 1e-4) return _vAimRight.copy(_vCamRight);
    return _vAimRight.normalize();
  }

  const mascotState = {
    time: 0,
    x: 0,
    y: 0.12,
    z: 0,
    vx: 0,
    vy: 0,
    vz: 0,
    yaw: 0,
    yawVel: 0,
    restYaw: 0,
    pitch: 0,
    pitchVel: 0,
    roll: 0,
    rollVel: 0,
    homeX: 0,
    homeY: 0.12,
    homeZ: 0,
    squash: 0,
    squashVel: 0,
    nextBlinkAt: 2.8,
    blinkUntil: 0,
    happyUntil: 0,
    flusterUntil: 0,
    dragging: false,
    dragX: 0,
    dragY: 0,
    dragZ: 0
  };

  const blinkState = {
    active: false,
    phase: 0,
    swapped: false,
    destX: 0,
    destY: 0,
    destZ: 0,
    cooldownUntil: 0,
    stillTime: 0,
    pendingMove: false,
    holdDestUntil: 0,
    holdX: 0,
    holdY: 0,
    holdZ: 0,
    depthCycle: 0
  };

  // Gameplay owns hit timing even when the optional cast clip is unavailable.
  let stroke = null;
  let burstLeft = 0;
  let castDelay = 0;
  function advanceCast(key, dt) {
    if (key !== "ai" && key !== "clip") {
      stroke = null;
      burstLeft = 0;
      castDelay = 0;
      return null;
    }
    if (!stroke) {
      castDelay -= dt;
      if (castDelay > 0) return null;
      if (!burstLeft) burstLeft = 2 + Math.floor(Math.random() * 3);
      const heavy = --burstLeft === 0 && Math.random() < 0.55;
      stroke = {
        heavy, started: true, hit: false, phase: 0,
        power: heavy ? 1.32 : 0.88 + Math.random() * 0.28,
        speed: heavy ? 1.22 + Math.random() * 0.18 : 1.45 + Math.random() * 0.58
      };
    } else {
      stroke.started = false;
      const previous = stroke.phase;
      stroke.phase += dt * stroke.speed / 0.48;
      stroke.hit = previous < 0.48 && stroke.phase >= 0.48;
      if (stroke.phase >= 0.96) {
        castDelay = burstLeft ? Math.random() * 0.06 : 0.12 + Math.random() * 0.2;
        stroke = null;
      }
    }
    return stroke;
  }

  const syncState = {
    castRecoil: 0
  };

  const companionState = { x: 0, y: 0, vx: 0, vy: 0 };

  const foldPool = makeFxPool(4, createFold, (mesh) => mesh.material.dispose());

  const foldCenter = new THREE.Vector3();

  // Project in place to UV and the size of one world unit in screen heights.
  // This keeps the fold and its lens registered across orbit and zoom.
  function projectLens(point) {
    point.applyMatrix4(camera.matrixWorldInverse);
    const depth = -point.z;
    if (depth <= camera.near) return point.set(0, 0, 0);
    point.applyMatrix4(camera.projectionMatrix);
    return point.set(point.x * 0.5 + 0.5, point.y * 0.5 + 0.5, 0.5 / (TAN_HALF_FOV * depth));
  }

  function spawnAstralRift(arrival) {
    const mesh = foldPool.acquire();
    mesh.material.uniforms.uArrival.value = arrival;
    mesh.material.uniforms.uAge.value = 0;
    mesh.position.set(mascotState.x, mascotState.y, mascotState.z);
    pulseCombatImpact(mesh.position, arrival ? 0x67e8f9 : 0xc084fc, 2.2, 0.012);
    pushPropFx({
      kind: "fold",
      arrival,
      obj: mesh,
      vx: 0,
      vy: 0,
      vz: 0,
      life: 0,
      maxLife: arrival ? ARRIVE_TIME + 0.21 : DEPART_TIME + 0.22,
      recycle: () => foldPool.release(mesh)
    });
  }

  function enterManaRest(propKey) {
    if (!manaState.resting) {
      manaState.restAnchorY = THREE.MathUtils.clamp(mascotState.y, -0.9, 2.0);
    }
    manaState.resting = true;
    manaState.exhaustedPropKey = propKey;
  }

  function spendMana(cost, propKey) {
    if (cost <= 0) return true;
    const minCost = MANA_COST[propKey] || cost;
    if (manaState.value < minCost) {
      enterManaRest(propKey);
      return false;
    }
    manaState.drainGhost = Math.max(manaState.drainGhost, manaState.display);
    manaState.value = Math.max(0, manaState.value - cost);
    manaState.lastSpendAt = performance.now() / 1000;
    if (manaState.value < minCost) {
      enterManaRest(propKey);
    }
    return true;
  }

  const BLINK_DEPTH_OFFSETS = [-2.1, 2.3, -1.2, 1.5];
  function compute3DTeleportTarget(baseVec3, preferDepthShift = true, outVec = new THREE.Vector3()) {
    updateCameraBasis();
    _jceProjCenter.copy(baseVec3).project(camera);
    const uNdc = THREE.MathUtils.clamp(_jceProjCenter.x, -0.78, 0.78);
    const vNdc = THREE.MathUtils.clamp(_jceProjCenter.y, -0.58, 0.62);
    let targetDepth = _vTeleportDepth.copy(baseVec3).sub(camera.position).dot(_vCamForward);
    if (preferDepthShift) {
      const baseShift = BLINK_DEPTH_OFFSETS[blinkState.depthCycle % BLINK_DEPTH_OFFSETS.length];
      blinkState.depthCycle++;
      targetDepth += baseShift + (Math.random() - 0.5) * 0.4;
    }
    targetDepth = THREE.MathUtils.clamp(targetDepth, 6.8, Math.max(18.5, camCtrl.depth + 5.5));
    _vDragAnchor.copy(camera.position).addScaledVector(_vCamForward, targetDepth);
    dragPlane.setFromNormalAndCoplanarPoint(_vCamForward, _vDragAnchor);
    _vClampedNdc.set(uNdc, vNdc);
    raycaster.setFromCamera(_vClampedNdc, camera);
    if (!raycaster.ray.intersectPlane(dragPlane, outVec)) {
      outVec.copy(_vDragAnchor);
    }
    return outVec;
  }

  function triggerAstralBlink(destX, destY, destZ = mascotState.z) {
    if (!spendMana(MANA_COST.apps, "apps")) return;
    compute3DTeleportTarget(_vBlinkBase.set(destX, destY, destZ), false, _vBlinkTarget);
    const cx = _vBlinkTarget.x;
    const cy = _vBlinkTarget.y;
    const cz = _vBlinkTarget.z;
    if (reducedMotion.matches) {
      mascotState.x = cx;
      mascotState.y = cy;
      mascotState.z = cz;
      mascotState.vx = 0;
      mascotState.vy = 0;
      mascotState.vz = 0;
      mascotState.restYaw = Math.atan2(camera.position.x - cx, camera.position.z - cz);
      blinkState.active = false;
      blinkState.pendingMove = false;
      blinkState.holdX = cx;
      blinkState.holdY = cy;
      blinkState.holdZ = cz;
      blinkState.holdDestUntil = performance.now() / 1000 + 2.2;
      if (manaState.resting) {
        manaState.restAnchorY = cy;
      }
      blinkState.cooldownUntil = performance.now() / 1000 + 0.75;
      blinkState.stillTime = 0;
      return;
    }
    spawnAstralRift(false);
    gravLensState.depart.active = true;
    gravLensState.depart.age = 0;
    gravLensState.depart.x = mascotState.x;
    gravLensState.depart.y = mascotState.y + 0.15;
    gravLensState.depart.z = mascotState.z;
    blinkState.active = true;
    blinkState.phase = 0;
    blinkState.swapped = false;
    blinkState.destX = cx;
    blinkState.destY = cy;
    blinkState.destZ = cz;
    blinkState.holdX = cx;
    blinkState.holdY = cy;
    blinkState.holdZ = cz;
    blinkState.holdDestUntil = performance.now() / 1000 + 2.2;
    if (manaState.resting) {
      manaState.restAnchorY = cy;
    }
    blinkState.cooldownUntil = performance.now() / 1000 + 0.75;
    blinkState.stillTime = 0;
    blinkState.pendingMove = false;
  }

  /* 12. 3D Raycasting & Interactions */
  const raycaster = new THREE.Raycaster();
  const ndc = new THREE.Vector2();
  const dragPlane = new THREE.Plane();
  const dragIntersect = new THREE.Vector3();

  const pointer = {
    down: false,
    pointerId: null,
    mode: "none",
    startX: 0,
    startY: 0,
    lastX: 0,
    lastY: 0,
    lastNdcX: 0,
    lastNdcY: 0,
    hasNdc: false,
    moved: false,
    hoveredType: null,
    hoveredSat: null,
    activeSat: null
  };

  function toNdc(ev) {
    const rect = canvas.getBoundingClientRect();
    ndc.x = ((ev.clientX - rect.left) / Math.max(rect.width, 1)) * 2 - 1;
    ndc.y = -((ev.clientY - rect.top) / Math.max(rect.height, 1)) * 2 + 1;
    pointer.lastNdcX = ndc.x;
    pointer.lastNdcY = ndc.y;
    pointer.hasNdc = true;
  }

  const _vDragAnchor = new THREE.Vector3();
  const _vClampedNdc = new THREE.Vector2();
  function projectNdcToDepthPlane(nx, ny, anchorVec, marginWorld, outVec) {
    updateCameraBasis();
    dragPlane.setFromNormalAndCoplanarPoint(_vCamForward, anchorVec);
    const planeDist = Math.max(3.5, camera.position.distanceTo(anchorVec));
    const halfH = planeDist * TAN_HALF_FOV;
    const marginY = Math.min(0.45, marginWorld / Math.max(halfH, 0.1));
    const marginX = Math.min(0.45, marginY / Math.max(camera.aspect, 0.25));
    _vClampedNdc.set(
      THREE.MathUtils.clamp(nx, -1 + marginX, 1 - marginX),
      THREE.MathUtils.clamp(ny, -1 + marginY, 1 - marginY)
    );
    raycaster.setFromCamera(_vClampedNdc, camera);
    return Boolean(raycaster.ray.intersectPlane(dragPlane, outVec));
  }

  function projectNdcToPropDrag(nx, ny, outVec) {
    updateCameraBasis();
    _vDragAnchor.copy(nanikaRoot.position).addScaledVector(_vCamForward, -1.05);
    return projectNdcToDepthPlane(nx, ny, _vDragAnchor, 0.42, outVec);
  }

  function projectCursorToPropDrag(ev, outVec) {
    toNdc(ev);
    return projectNdcToPropDrag(ndc.x, ndc.y, outVec);
  }

  function updateCursorAndHover(ev) {
    toNdc(ev);
    raycaster.setFromCamera(ndc, camera);

    // Three raycasts transparent meshes too. Only expose controls once legible.
    const hits = raycaster.intersectObjects(hudTargets, false);
    for (let i = hits.length - 1; i >= 0; i--) {
      const obj = hits[i].object;
      const face = obj === dlHit ? dlMainFace : obj;
      if (face.material.opacity < 0.5) hits.splice(i, 1);
    }
    if (!hits.length) raycaster.intersectObjects(raycastTargets, false, hits);

    pointer.hoveredType = null;
    pointer.hoveredSat = null;

    for (let i = 0; i < hits.length; i++) {
      const hitObj = hits[i].object;
      const foundUi = uiTargets.find((u) => u.obj === hitObj);
      if (foundUi) {
        pointer.hoveredType = foundUi.type;
        canvas.style.cursor = "pointer";
        return;
      }
      const foundSat = satellites.find((s) => s.hitSphere === hitObj);
      if (foundSat) {
        if (
          !foundSat.pivot.visible || foundSat.pivot.scale.x < 0.5 ||
          foundSat.dragging ||
          foundSat.returning ||
          (foundSat.spec.key === "perf" && jceState.mode !== "idle")
        ) {
          continue;
        }
        pointer.hoveredType = "sat";
        pointer.hoveredSat = foundSat;
        canvas.style.cursor = pointer.down ? "grabbing" : "grab";
        return;
      }
      if (hitObj === nanikaModel.hitMesh && avatarAge >= 0.45) {
        pointer.hoveredType = "nanika";
        canvas.style.cursor = pointer.down ? "grabbing" : "grab";
        return;
      }
    }
    canvas.style.cursor = pointer.down && pointer.mode === "orbit" ? "grabbing" : "grab";
  }

  canvas.addEventListener("pointerdown", (ev) => {
    if (ev.pointerType === "mouse" && ev.button !== 0) return;
    if (pointer.down) return;
    updateCursorAndHover(ev);
    pointer.down = true;
    pointer.pointerId = ev.pointerId;
    pointer.startedAt = performance.now();
    pointer.startX = ev.clientX;
    pointer.startY = ev.clientY;
    pointer.lastX = ev.clientX;
    pointer.lastY = ev.clientY;
    pointer.moved = false;
    try {
      canvas.setPointerCapture(ev.pointerId);
    } catch {
      // Ignore unsupported synthetic pointer capture
    }

    if (pointer.hoveredType === "nanika") {
      pointer.mode = "mascot";
      mascotState.dragging = true;
      _vMascotDragAnchor.copy(nanikaRoot.position);
      toNdc(ev);
      if (projectNdcToDepthPlane(ndc.x, ndc.y, _vMascotDragAnchor, 0.95, dragIntersect)) {
        mascotState.dragX = dragIntersect.x;
        mascotState.dragY = dragIntersect.y;
        mascotState.dragZ = dragIntersect.z;
      } else {
        mascotState.dragX = mascotState.x;
        mascotState.dragY = mascotState.y;
        mascotState.dragZ = mascotState.z;
      }
      mascotState.flusterUntil = mascotState.time + 0.6;
      canvas.style.cursor = "grabbing";
    } else if (pointer.hoveredType === "sat" && pointer.hoveredSat) {
      const sat = pointer.hoveredSat;
      pointer.mode = "prop";
      pointer.activeSat = sat;
      pointer.hoveredSat = null;
      sat.dragging = true;
      sat.returning = false;
      sat.holdTime = 0;
      sat.emitAccum = 0.08;
      if (sat.spec.key === "apps") {
        blinkState.pendingMove = false;
        blinkState.stillTime = 0;
      } else if (sat.spec.key === "perf" && !reducedMotion.matches) {
        const rect = canvas.getBoundingClientRect();
        const su = THREE.MathUtils.clamp((ev.clientX - rect.left) / Math.max(rect.width, 1), 0, 1);
        const sv = THREE.MathUtils.clamp(1 - (ev.clientY - rect.top) / Math.max(rect.height, 1), 0, 1);
        clearJceField();
        jceState.mode = "slicing";
        jceState.cutCount = 0;
        jceState.strokeU = su;
        jceState.strokeV = sv;
        jceState.dragCooldown = 0;
        jceState.releaseAge = 0;
        jceState.needsFreezeCopy = false;
      }
      if (!projectCursorToPropDrag(ev, sat.dragTarget)) {
        camera.getWorldDirection(_vDragCamDir);
        sat.dragTarget.copy(sat.pos).addScaledVector(_vDragCamDir, -1.05);
      }
      sat.aimDir.set(sat.pos.x < 0 ? 0.65 : -0.65, 0.2, 0.55).normalize();
      canvas.style.cursor = "grabbing";
    } else if (pointer.hoveredType) {
      pointer.mode = "ui";
    } else {
      pointer.mode = "orbit";
      canvas.style.cursor = "grabbing";
    }
    requestRender();
  });

  canvas.addEventListener("pointermove", (ev) => {
    if (pointer.down) {
      if (ev.pointerId !== pointer.pointerId) return;
      if (ev.pointerType === "mouse" && ev.buttons === 0) {
        handlePointerRelease(ev);
        return;
      }
      const dx = ev.clientX - pointer.lastX;
      const dy = ev.clientY - pointer.lastY;
      pointer.lastX = ev.clientX;
      pointer.lastY = ev.clientY;
      if (Math.hypot(ev.clientX - pointer.startX, ev.clientY - pointer.startY) > 6) {
        pointer.moved = true;
      }

      if (pointer.mode === "mascot") {
        toNdc(ev);
        if (projectNdcToDepthPlane(ndc.x, ndc.y, _vMascotDragAnchor, 0.95, dragIntersect)) {
          mascotState.dragX = dragIntersect.x;
          mascotState.dragY = dragIntersect.y;
          mascotState.dragZ = dragIntersect.z;
          if (Math.hypot(dx, dy) > 2) {
            mascotState.flusterUntil = mascotState.time + 0.55;
          }
        }
        requestRender();
        return;
      }

      if (pointer.mode === "prop" && pointer.activeSat) {
        const sat = pointer.activeSat;
        if (sat.spec.key === "perf" && !reducedMotion.matches && jceState.mode === "slicing") {
          const rect = canvas.getBoundingClientRect();
          const u = THREE.MathUtils.clamp((ev.clientX - rect.left) / Math.max(rect.width, 1), 0, 1);
          const v = THREE.MathUtils.clamp(1 - (ev.clientY - rect.top) / Math.max(rect.height, 1), 0, 1);
          const aspect = camera.aspect || 1;
          const sdx = (u - jceState.strokeU) * aspect;
          const sdy = v - jceState.strokeV;
          const sDist = Math.hypot(sdx, sdy);
          const minCutDist = jceState.cutCount === 0 ? 0.036 : 0.135;
          if (sDist >= minCutDist && jceState.dragCooldown <= 0) {
            const ang = Math.atan2(sdy, sdx);
            const mu = (jceState.strokeU + u) * 0.5;
            const mv = (jceState.strokeV + v) * 0.5;
            const primaryAng = ang + (Math.random() - 0.5) * 0.72;
            spawnSpaceCut(
              THREE.MathUtils.clamp(mu + (Math.random() - 0.5) * 0.14, 0.04, 0.96),
              THREE.MathUtils.clamp(mv + (Math.random() - 0.5) * 0.14, 0.06, 0.94),
              primaryAng,
              1.75
            );
            if (sDist >= 0.24) {
              const crossAng = ang + (Math.random() < 0.5 ? 1 : -1) * (0.65 + Math.random() * 1.45);
              spawnSpaceCut(
                THREE.MathUtils.clamp(mu + (Math.random() - 0.5) * 0.68, 0.06, 0.94),
                THREE.MathUtils.clamp(mv + (Math.random() - 0.5) * 0.62, 0.08, 0.92),
                crossAng,
                1.68
              );
            }
            jceState.strokeU = u;
            jceState.strokeV = v;
            jceState.dragCooldown = 0.075;
            pulseCombatImpact(sat.pivot.position, 0x818cf8, 4.2, 0);
          }
        }
        const prevX = sat.dragTarget.x;
        const prevY = sat.dragTarget.y;
        if (projectCursorToPropDrag(ev, sat.dragTarget)) {
          const mvX = sat.dragTarget.x - prevX;
          const mvY = sat.dragTarget.y - prevY;
          if (Math.hypot(mvX, mvY) > 0.025) {
            sat.aimDir.set(mvX, mvY, Math.hypot(mvX, mvY) * 0.4).normalize();
            if (sat.spec.key === "apps") {
              blinkState.stillTime = 0;
              blinkState.pendingMove = true;
            }
          }
        }
        requestRender();
        return;
      }

      if (pointer.mode === "orbit") {
        camCtrl.pendingYaw -= dx * 0.0055;
        camCtrl.pendingPitch -= dy * 0.0055;
        requestRender();
        return;
      }
      return;
    }

    if (ev.pointerType === "mouse") {
      updateCursorAndHover(ev);
      requestRender();
    }
  });

  function triggerJceSheathRelease(sat) {
    if (reducedMotion.matches || jceState.mode !== "slicing") return false;
    if (jceState.stampedCount === 0 && jceState.cutCount === 0) {
      clearJceField();
      jceState.mode = "idle";
      return false;
    }
    if (sat?.pivot) {
      sat.pivot.getWorldPosition(_jceWorldPos);
      _jceProjCenter.copy(_jceWorldPos).project(camera);
      jceState.glintNdcX = THREE.MathUtils.clamp(_jceProjCenter.x, -0.92, 0.92);
      jceState.glintNdcY = THREE.MathUtils.clamp(_jceProjCenter.y, -0.88, 0.88);
    } else {
      jceState.glintNdcX = THREE.MathUtils.clamp(jceState.strokeU * 2 - 1, -0.92, 0.92);
      jceState.glintNdcY = THREE.MathUtils.clamp(jceState.strokeV * 2 - 1, -0.88, 0.88);
    }
    if (sat?.art) {
      sat.art.sheathFlash = 1.0;
    }
    jceState.mode = "freeze";
    jceState.releaseAge = 0;
    jceState.needsFreezeCopy = true;
    combatFxState.shakeAmp = 0;
    return true;
  }

  function handlePointerRelease(ev) {
    const cancelled = ev.type !== "pointerup";
    if (!pointer.down || (ev.pointerId != null && ev.pointerId !== pointer.pointerId)) return;
    try {
      if (ev.pointerId != null && canvas.hasPointerCapture?.(ev.pointerId)) {
        canvas.releasePointerCapture(ev.pointerId);
      }
    } catch {
      // Ignore release errors for lost capture
    }
    const wasMoved = pointer.moved;
    const mode = pointer.mode;
    const activeSat = pointer.activeSat;
    pointer.down = false;
    pointer.pointerId = null;
    pointer.mode = "none";
    pointer.activeSat = null;
    pointer.hoveredSat = null;
    pointer.hoveredType = null;
    const previousSelection = appState.selectedSat;
    appState.selectedSat = null;
    mascotState.dragging = false;
    let releasedJceImmediately = false;
    if (activeSat) {
      advanceCast(null, 0);
      activeSat.dragging = false;
      activeSat.returning = true;
      manaState.exhaustedPropKey = null;
      tooltipState.alpha = 0;
      satCardFace.visible = false;
      if (activeSat.spec.key === "perf") {
        if (cancelled) {
          jceState.mode = "idle";
          jceState.pendingCuts.length = 0;
        } else {
          releasedJceImmediately = triggerJceSheathRelease(activeSat);
        }
      }
    }

    if (cancelled) {
      blinkState.pendingMove = false;
      canvas.style.cursor = "grab";
      requestRender();
      return;
    }
    if (!wasMoved && (!activeSat || performance.now() - pointer.startedAt < 280)) {
      if (activeSat && ev.pointerType === "touch") {
        const key = activeSat.spec.key;
        appState.selectedSat = previousSelection === key ? null : key;
      }
      if (activeSat) {
        if (activeSat.spec.key === "apps") {
          updateCameraBasis();
          _jceProjCenter.copy(nanikaRoot.position).project(camera);
          const tapSide = _jceProjCenter.x > 0.15 ? -1 : 1;
          _vBlinkBase.copy(nanikaRoot.position).addScaledVector(_vCamRight, tapSide * 2.2).addScaledVector(_vCamUp, 0.35);
          compute3DTeleportTarget(_vBlinkBase, true, _vBlinkTarget);
          triggerAstralBlink(_vBlinkTarget.x, _vBlinkTarget.y, _vBlinkTarget.z);
        } else if (!reducedMotion.matches) {
          mascotState.squashVel = 2.0;
        }
      } else {
        updateCursorAndHover(ev);
        if (pointer.hoveredType === "lang") {
          toggleLanguage();
          refreshAllHud();
        } else if (pointer.hoveredType === "sound") {
          ost.toggleMute();
          refreshAllHud();
        } else if (pointer.hoveredType === "github") {
          window.open(GITHUB_URL, "_blank", "noopener,noreferrer");
        } else if (pointer.hoveredType === "download") {
          const url = appState.os === "win" ? appState.winUrl : appState.os === "mac" ? appState.macUrl : LATEST_RELEASE_URL;
          window.open(url, "_blank", "noopener,noreferrer");
          if (!reducedMotion.matches) {
            dlGroup.getWorldPosition(_vDlWorld);
            _vDlWorld.y += 0.25;
            spawnBurst(_vDlWorld, 18, "mix");
          }
          mascotState.happyUntil = mascotState.time + 1.2;
        } else if (pointer.hoveredType === "moreDownloads") {
          window.open(LATEST_RELEASE_URL, "_blank", "noopener,noreferrer");
        } else if (pointer.hoveredType === "nanika") {
          mascotState.happyUntil = mascotState.time + 1.2;
          if (!reducedMotion.matches) {
            mascotState.squashVel = 3.2;
            _vDlWorld.set(mascotState.x, mascotState.y + 1.4, mascotState.z + 0.5);
            spawnBurst(_vDlWorld, 14, "heart");
          }
        } else {
          appState.selectedSat = null;
          if (!reducedMotion.matches) {
            toNdc(ev);
            raycaster.setFromCamera(ndc, camera);
            _vDlWorld.copy(raycaster.ray.origin).addScaledVector(raycaster.ray.direction, Math.max(8.5, camCtrl.depth * 0.86));
            spawnShockwave(_vDlWorld);
            spawnBurst(_vDlWorld, 12, "star");
          }
        }
      }
    } else if (mode === "mascot") {
      mascotState.squashVel = 1.6;
    } else if (mode === "prop") {
      if (activeSat?.spec.key === "apps") {
        if (blinkState.pendingMove && !blinkState.active) {
          updateCameraBasis();
          _jceProjCenter.copy(activeSat.dragTarget).project(camera);
          const side = _jceProjCenter.x >= 0 ? -1 : 1;
          _vBlinkBase.copy(activeSat.dragTarget).addScaledVector(_vCamRight, side * 1.35);
          compute3DTeleportTarget(_vBlinkBase, true, _vBlinkTarget);
          triggerAstralBlink(_vBlinkTarget.x, _vBlinkTarget.y, _vBlinkTarget.z);
        } else if (blinkState.holdDestUntil > performance.now() / 1000) {
          blinkState.holdDestUntil = Math.max(blinkState.holdDestUntil, performance.now() / 1000 + 1.6);
        }
        blinkState.pendingMove = false;
      }
    }

    if (ev.pointerType === "mouse") {
      updateCursorAndHover(ev);
    } else {
      pointer.hoveredType = null;
      pointer.hoveredSat = null;
      canvas.style.cursor = "grab";
    }
    if (releasedJceImmediately && !contextLost && stepFn) {
      lastTs = performance.now();
      stepFn(0.001);
    } else {
      requestRender();
    }
  }

  window.addEventListener("pointerup", handlePointerRelease, true);
  window.addEventListener("pointercancel", handlePointerRelease, true);
  canvas.addEventListener("lostpointercapture", handlePointerRelease);
  window.addEventListener("blur", () => {
    focused = false;
    if (pointer.down) handlePointerRelease({ type: "blur" });
    pointer.hoveredType = null;
    pointer.hoveredSat = null;
    syncLoop();
  });
  window.addEventListener("focus", () => {
    focused = true;
    syncLoop();
  });
  // A double tap on empty sky also works with native pinch zoom enabled.
  canvas.addEventListener("dblclick", (ev) => {
    updateCursorAndHover(ev);
    if (pointer.hoveredType) return;
    camCtrl.targetDist = camCtrl.targetDist > camCtrl.baseDist * 2 ? camCtrl.baseDist : camCtrl.farDist;
    requestRender();
  });
  let wheelZoom;
  canvas.addEventListener("wheel", (ev) => {
    if (ev.ctrlKey || ev.metaKey) return;
    ev.preventDefault();
    const unit = ev.deltaMode === 1 ? 16 : ev.deltaMode === 2 ? window.innerHeight : 1;
    const target = wheelZoom(camCtrl.targetDist, camCtrl.farDist, ev.deltaY * unit, ev.timeStamp);
    if (target === camCtrl.targetDist) return;
    camCtrl.targetDist = target;
    requestRender();
  }, { passive: false });

  /* 13. Smooth Animation Loop */
  let lastTs = performance.now();
  let hasRenderedOnce = false;
  let entrance = 0;
  let avatarAge = 0;
  const entranceDuration = 1.08;

  function stageEntrance(dt, isReduced, time) {
    if (avatarReady) avatarAge = isReduced ? 1 : Math.min(1, avatarAge + dt);
    if (entrance >= entranceDuration) return;
    // Give the avatar a short lead, but never block navigation on a model fetch.
    if (isReduced) entrance = entranceDuration;
    else if (avatarReady || time >= 0.28) entrance = Math.min(entranceDuration, entrance + dt);

    const orbit = THREE.MathUtils.smoothstep(entrance, 0.08, 0.58);
    companionArcPrimaryMat.opacity = 0.34 * orbit;
    companionArcEchoMat.opacity = 0.16 * orbit;

    const corner = THREE.MathUtils.smoothstep(entrance, 0.62, 0.91);
    hudRightRail.material.opacity = corner;
    githubCharm.mesh.material.opacity = corner;
    langCharm.mesh.material.opacity = corner;
    soundCharm.mesh.material.opacity = corner;
    dlMainFace.material.opacity = THREE.MathUtils.smoothstep(entrance, 0.73, 1);
    if (entrance === entranceDuration) canvas.removeAttribute("aria-busy");
  }

  function step(elapsed) {
    const now = performance.now() / 1000;
    const isReduced = reducedMotion.matches;
    const dt = isReduced ? 0 : elapsed;
    if (isReduced) {
      // Only wake for gameplay deadlines. Pointer events must not advance decorative time.
      clearTimeout(deadlineTimer);
      const wakeAt = Math.min(
        blinkState.holdDestUntil > now ? blinkState.holdDestUntil : Infinity,
        manaState.lastSpendAt + 0.55 > now ? manaState.lastSpendAt + 0.55 : Infinity
      );
      if (Number.isFinite(wakeAt)) deadlineTimer = setTimeout(requestRender, (wakeAt - now) * 1000 + 1);
    }
    const tNow = (mascotState.time += dt);
    stageEntrance(dt, isReduced, tNow);
    skyUniforms.uTime.value = tNow;
    starUniforms.uTime.value = tNow;
    dustUniforms.uTime.value = tNow;

    combatFxState.lightIntensity *= Math.exp(-9 * dt);
    combatLight.intensity = combatFxState.lightIntensity;
    combatFxState.shakeAmp *= Math.exp(-18 * dt);

    const camLerp = isReduced ? 1 : 1 - Math.exp(-9 * dt);
    camera.rotateY(camCtrl.pendingYaw * camLerp);
    camera.rotateX(camCtrl.pendingPitch * camLerp);
    camCtrl.pendingYaw *= 1 - camLerp;
    camCtrl.pendingPitch *= 1 - camLerp;
    camCtrl.dist *= Math.pow(camCtrl.targetDist / camCtrl.dist, camLerp);
    const shakeOffX = isReduced ? 0 : (Math.random() - 0.5) * combatFxState.shakeAmp;
    const shakeOffY = isReduced ? 0 : (Math.random() - 0.5) * combatFxState.shakeAmp;
    const appear = isReduced ? 1 : THREE.MathUtils.smoothstep(tNow, 0, 0.68);
    const wide = THREE.MathUtils.smoothstep(camCtrl.dist, camCtrl.baseDist, camCtrl.framingDist);
    const detail = THREE.MathUtils.smoothstep(camCtrl.dist, 0.42 * camCtrl.detailDist, camCtrl.detailDist);
    const clearance = camera.aspect < 0.85 ? 0 : 0.39 * detail;
    dlGroup.position.y = hudLayoutState.downloadY - clearance - 0.14 * (1 - dlMainFace.material.opacity);
    const manaZoom = 1 - THREE.MathUtils.smoothstep(camCtrl.dist / camCtrl.baseDist, 2.5, 5);
    manaBarFace.material.opacity = THREE.MathUtils.smoothstep(entrance, 0.66, 0.9) * manaZoom;
    manaBarFace.visible = manaBarFace.material.opacity > 0;
    const panorama = THREE.MathUtils.smoothstep(camCtrl.dist, camCtrl.detailDist, camCtrl.farDist);
    positionCamera(shakeOffX, shakeOffY, wide, detail, panorama);
    rift.motion.hullScale = 1 + 0.34 * panorama;
    rift.update(tNow, appear, wide);
    ost.sync(tNow, !isReduced && !document.hidden && focused && !contextLost, wide);
    updateCameraBasis();

    starField.quaternion.setFromAxisAngle(mwNormal, tNow * 0.0015);
    if (!isReduced) {
      if (!meteorState.active && tNow >= meteorState.nextAt) {
        meteorState.active = true;
        meteorState.p = 0;
        meteorState.sx = -12 + Math.random() * 14;
        meteorState.sy = 6 + Math.random() * 4;
        meteorState.nextAt = tNow + 3.8 + Math.random() * 3.5;
      }
      if (meteorState.active) {
        meteorState.p += dt * 1.45;
        if (meteorState.p >= 1) {
          meteorState.active = false;
          meteorMat.opacity = 0;
        } else {
          meteor.position.set(meteorState.sx + meteorState.p * 20, meteorState.sy - meteorState.p * 11, -10);
          meteorMat.opacity = Math.sin(meteorState.p * Math.PI) * 0.85;
        }
      }
    } else {
      meteorState.active = false;
      meteorMat.opacity = 0;
    }

    meteor.visible = meteorState.active;
    meteorHead.material.opacity = meteorMat.opacity;
    gravLensUniforms.uTime.value = tNow;
    gravLensUniforms.uWarp.value.copy(rift.warp);
    gravLensUniforms.uFault.value.copy(rift.projectAxis(camera));
    gravLensUniforms.uContact.value = rift.contact.value;
    gravLensUniforms.uExitPoint.value.copy(rift.exitPoint);

    if (!isReduced || !hasRenderedOnce) {
      const lightPhase = tNow * 0.28;
      cyanLight.position.set(Math.cos(lightPhase) * 5.2, 1.5, Math.sin(lightPhase) * 4.5);
      sakuraLight.position.set(-Math.cos(lightPhase) * 5.2, -0.4, -Math.sin(lightPhase) * 4.5);

      for (let i = 0; i < DUST_COUNT; i++) {
        const v = dustVel[i];
        let x = dustPos[i * 3] + (v.vx + mascotState.vx * 0.04) * dt;
        let y = dustPos[i * 3 + 1] + v.vy * dt;
        let z = dustPos[i * 3 + 2] + v.vz * dt;
        if (x > 13) x = -13;
        else if (x < -13) x = 13;
        if (y > 7) y = -7;
        else if (y < -7) y = 7;
        if (z > 4) z = -9;
        else if (z < -9) z = 4;
        dustPos[i * 3] = x;
        dustPos[i * 3 + 1] = y;
        dustPos[i * 3 + 2] = z;
      }
      dustGeo.attributes.position.needsUpdate = true;
    }

    const activeProp = pointer.activeSat || pointer.hoveredSat;
    const activePropKeyRaw = pointer.activeSat ? pointer.activeSat.spec.key : null;

    if (activePropKeyRaw && !mascotState.dragging) {
      const needed = MANA_COST[activePropKeyRaw] || 0;
      if (needed === 0) {
        manaState.resting = false;
        manaState.exhaustedPropKey = null;
      } else if (manaState.resting) {
        const wakeThreshold = manaState.exhaustedPropKey === activePropKeyRaw ? Math.max(30, needed) : needed;
        if (manaState.value >= wakeThreshold) {
          manaState.resting = false;
          manaState.exhaustedPropKey = null;
        }
      } else if (manaState.value < needed) {
        enterManaRest(activePropKeyRaw);
      }
    }

    if (manaState.resting) {
      if (!isReduced) {
        manaState.value = Math.min(manaState.max, manaState.value + 25 * dt);
        manaState.moteAccum += dt * 11;
        while (manaState.moteAccum >= 1) {
          manaState.moteAccum -= 1;
          spawnManaMote(nanikaRoot.position);
        }
        if (manaState.value >= manaState.max) {
          manaState.value = manaState.max;
          manaState.resting = false;
          manaState.exhaustedPropKey = null;
          _vVfxOrigin.set(mascotState.x, mascotState.y + 0.15, mascotState.z + 0.2);
          spawnImpactRing(_vVfxOrigin, 0x38bdf8, 2.8, 0.72);
        }
      } else {
        manaState.resting = false;
        manaState.value = manaState.max;
      }
    } else if (manaState.value < manaState.max && now - manaState.lastSpendAt >= 0.55) {
      manaState.value = Math.min(manaState.max, manaState.value + (isReduced ? manaState.max : 18 * dt));
    }

    const uiLerp = isReduced ? 1 : 1 - Math.exp(-10 * dt);
    if (isReduced) {
      manaState.display = manaState.value;
      manaState.drainGhost = manaState.value;
    } else {
      manaState.display = THREE.MathUtils.lerp(manaState.display, manaState.value, 1 - Math.exp(-22 * dt));
      manaState.drainGhost = Math.max(
        manaState.display,
        THREE.MathUtils.lerp(manaState.drainGhost, manaState.display, 1 - Math.exp(-7 * dt))
      );
    }
    const manaDrawKey = `${Math.round(manaState.display)}-${Math.round(manaState.drainGhost)}-${manaState.resting}-${appState.lang}`;
    if (manaBarFace.visible && manaDrawKey !== manaState.lastDrawnKey) {
      manaState.lastDrawnKey = manaDrawKey;
      manaHud.redraw();
    }

    const canCastProp =
      activePropKeyRaw &&
      !mascotState.dragging &&
      (!manaState.resting && manaState.value >= (MANA_COST[activePropKeyRaw] || 0));
    const activePropKey = canCastProp ? activePropKeyRaw : null;
    if (mascotState.dragging) {
      const dragLatVx = mascotState.vx * _vCamRight.x + mascotState.vz * _vCamRight.z;
      _vLookTarget
        .copy(nanikaRoot.position)
        .addScaledVector(_vCamForward, -5.5)
        .addScaledVector(_vCamRight, dragLatVx * 0.35)
        .addScaledVector(_vCamUp, 1.15);
      nanikaModel.setLookTarget(_vLookTarget, { priority: "drag" });
    } else if (manaState.resting) {
      _vLookTarget.copy(nanikaRoot.position).addScaledVector(_vCamForward, -5.2);
      _vLookTarget.y += 0.65;
      nanikaModel.setLookTarget(_vLookTarget, { priority: "cursor" });
    } else if (activeProp && !manaState.resting) {
      activeProp.pivot.getWorldPosition(_vPropWorld);
      nanikaModel.setLookTarget(_vPropWorld, { priority: "prop" });
    } else {
      _vDragAnchor.copy(nanikaRoot.position).addScaledVector(_vCamForward, -5.2);
      dragPlane.setFromNormalAndCoplanarPoint(_vCamForward, _vDragAnchor);
      raycaster.setFromCamera(ndc, camera);
      if (!raycaster.ray.intersectPlane(dragPlane, _vLookTarget)) {
        _vLookTarget.copy(_vDragAnchor);
      }
      _vLookTarget.y += 0.45;
      nanikaModel.setLookTarget(_vLookTarget, { priority: "cursor" });
    }

    let targetX = mascotState.homeX + (isReduced ? 0 : Math.sin(tNow * 0.65) * 0.35);
    let targetY = mascotState.homeY + (isReduced ? 0 : Math.sin(tNow * 1.5) * 0.14);
    let targetZ = mascotState.homeZ;
    if (mascotState.dragging) {
      targetX = mascotState.dragX;
      targetY = mascotState.dragY;
      targetZ = mascotState.dragZ;
    } else if (manaState.resting) {
      targetX = mascotState.x;
      targetY = manaState.restAnchorY - 0.1 + (isReduced ? 0 : Math.sin(tNow * 2.4) * 0.04);
      targetZ = mascotState.z;
    } else if (pointer.hoveredType === "download") {
      targetX = 0;
      targetY = isReduced ? mascotState.homeY : -0.3;
      targetZ = 0;
    } else if (activePropKey === "apps") {
      targetX = mascotState.x;
      targetY = mascotState.y;
      targetZ = mascotState.z;
    } else if (now < blinkState.holdDestUntil) {
      targetX = blinkState.holdX;
      targetY = blinkState.holdY;
      targetZ = blinkState.holdZ;
    } else if (activeProp && activeProp.dragging && activePropKey) {
      activeProp.pivot.getWorldPosition(_vPropWorld);
      if (activePropKey === "perf") {
        _jceProjCenter.copy(_vPropWorld).project(camera);
        _vBlinkBase.copy(nanikaRoot.position).project(camera);
        const aimNdcX = _jceProjCenter.x - _vBlinkBase.x;
        const leadSide = Math.abs(aimNdcX) > 0.04 ? Math.sign(aimNdcX) : _jceProjCenter.x >= 0 ? 1 : -1;
        _vBlinkTarget.copy(_vPropWorld).addScaledVector(_vCamRight, -leadSide * 1.55);
        _vBlinkTarget.y = _vPropWorld.y * 0.44 - 0.16 + (isReduced ? 0 : Math.sin(tNow * 4.4) * 0.1);
        targetX = _vBlinkTarget.x;
        targetY = _vBlinkTarget.y;
        targetZ = _vBlinkTarget.z * 0.72;
      } else {
        targetX = THREE.MathUtils.clamp(_vPropWorld.x * 0.2, -1.2, 1.2);
        targetY = THREE.MathUtils.clamp(_vPropWorld.y * 0.16 + 0.08, -0.6, 0.8);
        targetZ = THREE.MathUtils.clamp(_vPropWorld.z * 0.2, -1.2, 1.2);
      }
    }

    const propEngage = pointer.activeSat ? THREE.MathUtils.smoothstep(pointer.activeSat.holdTime, 0, 0.85) : 1;
    const isGlidingBlade = activePropKey === "perf" && !mascotState.dragging;
    const isFollowingOtherProp = Boolean(activeProp && activeProp.dragging && activePropKey && !isGlidingBlade && !mascotState.dragging);
    const stiffness = mascotState.dragging
      ? 58
      : isGlidingBlade
        ? THREE.MathUtils.lerp(5.5, 22.0, propEngage)
        : isFollowingOtherProp
          ? THREE.MathUtils.lerp(6.5, 16.0, propEngage)
          : 16;
    const damping = mascotState.dragging ? 8.6 : isGlidingBlade ? THREE.MathUtils.lerp(4.6, 6.4, propEngage) : 5.2;
    if (isReduced) {
      blinkState.active = false;
      nanikaRoot.visible = true;
      mascotState.x = targetX;
      mascotState.y = targetY;
      mascotState.z = targetZ;
      mascotState.vx = 0;
      mascotState.vy = 0;
      mascotState.vz = 0;
    } else if (!blinkState.active) {
      mascotState.vx += ((targetX - mascotState.x) * stiffness - mascotState.vx * damping) * dt;
      mascotState.vy += ((targetY - mascotState.y) * stiffness - mascotState.vy * damping) * dt;
      mascotState.vz += ((targetZ - mascotState.z) * stiffness - mascotState.vz * damping) * dt;
      if (isGlidingBlade) {
        const maxGlideSpd = THREE.MathUtils.lerp(2.4, 7.6, propEngage);
        const curSpd = Math.hypot(mascotState.vx, mascotState.vy, mascotState.vz);
        if (curSpd > maxGlideSpd) {
          const capRatio = maxGlideSpd / curSpd;
          mascotState.vx *= capRatio;
          mascotState.vy *= capRatio;
          mascotState.vz *= capRatio;
        }
      }
      mascotState.x += mascotState.vx * dt;
      mascotState.y += mascotState.vy * dt;
      mascotState.z += mascotState.vz * dt;
    }

    let blinkArrived = false;
    let teleportDissolve = 0;
    if (!isReduced && blinkState.active) {
      blinkState.phase += dt;
      const elapsed = blinkState.phase;
      teleportDissolve = elapsed < DEPART_TIME
        ? elapsed / DEPART_TIME
        : Math.max(0, 1 - (elapsed - DEPART_TIME) / ARRIVE_TIME);
      if (elapsed >= DEPART_TIME && !blinkState.swapped) {
        blinkState.swapped = true;
        mascotState.x = blinkState.destX;
        mascotState.y = blinkState.destY;
        mascotState.z = blinkState.destZ;
        if (manaState.resting) {
          manaState.restAnchorY = blinkState.destY;
        }
        mascotState.vx = 0;
        mascotState.vy = 0;
        mascotState.vz = 0;
        mascotState.restYaw = Math.atan2(camera.position.x - mascotState.x, camera.position.z - mascotState.z);
        mascotState.squashVel = 2.4;
        blinkArrived = true;
        gravLensState.arrive.active = true;
        gravLensState.arrive.age = 0;
      }
      if (elapsed >= DEPART_TIME + ARRIVE_TIME) blinkState.active = false;
    }

    const camToN = _vTeleportDepth.set(
      mascotState.x - camera.position.x,
      mascotState.y - camera.position.y,
      mascotState.z - camera.position.z
    );
    const rawDepth = camToN.dot(_vCamForward);
    const clampedDepth = THREE.MathUtils.clamp(rawDepth, 5.8, Math.max(19.0, camCtrl.depth + 6.5));
    if (Math.abs(clampedDepth - rawDepth) > 1e-4) {
      camToN.addScaledVector(_vCamForward, clampedDepth - rawDepth);
      mascotState.x = camera.position.x + camToN.x;
      mascotState.y = camera.position.y + camToN.y;
      mascotState.z = camera.position.z + camToN.z;
      const vDot = mascotState.vx * _vCamForward.x + mascotState.vy * _vCamForward.y + mascotState.vz * _vCamForward.z;
      mascotState.vx -= vDot * _vCamForward.x * 1.3;
      mascotState.vy -= vDot * _vCamForward.y * 1.3;
      mascotState.vz -= vDot * _vCamForward.z * 1.3;
    }
    const fHalfH = clampedDepth * TAN_HALF_FOV;
    const fHalfW = fHalfH * camera.aspect;
    const fMaxX = Math.max(1.2, fHalfW - 0.94);
    const fMinY = -fHalfH + 2.05;
    const fMaxY = Math.max(fMinY + 0.5, fHalfH - 2.15);
    const latX = camToN.dot(_vCamRight);
    const latY = camToN.dot(_vCamUp);
    if (latX < -fMaxX || latX > fMaxX) {
      const corr = THREE.MathUtils.clamp(latX, -fMaxX, fMaxX) - latX;
      mascotState.x += _vCamRight.x * corr;
      mascotState.y += _vCamRight.y * corr;
      mascotState.z += _vCamRight.z * corr;
      const vLat = mascotState.vx * _vCamRight.x + mascotState.vy * _vCamRight.y + mascotState.vz * _vCamRight.z;
      mascotState.vx -= vLat * _vCamRight.x * 1.58;
      mascotState.vy -= vLat * _vCamRight.y * 1.58;
      mascotState.vz -= vLat * _vCamRight.z * 1.58;
      mascotState.squashVel = -3.6;
    }
    if (latY < fMinY || latY > fMaxY) {
      const corr = THREE.MathUtils.clamp(latY, fMinY, fMaxY) - latY;
      mascotState.x += _vCamUp.x * corr;
      mascotState.y += _vCamUp.y * corr;
      mascotState.z += _vCamUp.z * corr;
      const vUp = mascotState.vx * _vCamUp.x + mascotState.vy * _vCamUp.y + mascotState.vz * _vCamUp.z;
      mascotState.vx -= vUp * _vCamUp.x * 1.58;
      mascotState.vy -= vUp * _vCamUp.y * 1.58;
      mascotState.vz -= vUp * _vCamUp.z * 1.58;
      mascotState.squashVel = 3.6;
    }

    // Anchor the gate after the destination has been clamped to the viewport.
    if (blinkArrived) spawnAstralRift(true);

    if (isReduced) {
      mascotState.squash = 0;
      mascotState.squashVel = 0;
    } else {
      mascotState.squashVel += (-mascotState.squash * 95 - mascotState.squashVel * 9.5) * dt;
      mascotState.squash += mascotState.squashVel * dt;
    }

    if (!isReduced && mascotState.dragging && Math.hypot(mascotState.vx, mascotState.vy, mascotState.vz) > 3.5 && Math.random() < 0.45) {
      _vVfxOrigin.set(mascotState.x, mascotState.y, mascotState.z).addScaledVector(_vCamForward, -0.2);
      spawnBurst(_vVfxOrigin, 1, "mix");
    }

    nanikaRoot.position.set(mascotState.x, mascotState.y, mascotState.z);

    const camFacingYaw = Math.atan2(camera.position.x - mascotState.x, camera.position.z - mascotState.z);
    let targetYaw = isReduced ? 0 : mascotState.restYaw + THREE.MathUtils.clamp(ndc.x * 0.14, -0.28, 0.28);
    let targetPitch = 0;
    let targetRoll = 0;
    let weaponAimPitch = 0;
    let turnOmega = 4.2;
    if ((activePropKey === "perf" || activePropKey === "ai" || activePropKey === "clip" || activePropKey === "apps") && pointer.activeSat) {
      const dx = pointer.activeSat.pos.x - mascotState.x;
      const dy = pointer.activeSat.pos.y - (mascotState.y + 0.25);
      const dz = pointer.activeSat.pos.z - mascotState.z;
      const horizDist = Math.hypot(dx, dz);
      targetYaw = horizDist > 0.22 ? Math.atan2(dx, dz) : camFacingYaw;
      mascotState.restYaw = camFacingYaw;
      const pitchAng = Math.atan2(dy, Math.max(horizDist, 0.85));
      if (activePropKey === "perf") {
        targetPitch = THREE.MathUtils.clamp(0.14 - pitchAng * 0.18, -0.1, 0.24);
        const latOff = dx * _vCamRight.x + dz * _vCamRight.z;
        const latVel = mascotState.vx * _vCamRight.x + mascotState.vz * _vCamRight.z;
        targetRoll = isReduced ? 0 : THREE.MathUtils.clamp(-latOff * 0.05 - latVel * 0.048, -0.34, 0.34);
      } else {
        targetPitch = THREE.MathUtils.clamp(-pitchAng * 0.24, -0.18, 0.18);
      }
      weaponAimPitch = THREE.MathUtils.clamp(pitchAng * 0.42, -0.26, 0.26);
      turnOmega =
        activePropKey === "perf"
          ? THREE.MathUtils.lerp(4.4, 7.6, propEngage)
          : THREE.MathUtils.lerp(4.4, 7.2, propEngage);
    } else if (mascotState.dragging || now < blinkState.holdDestUntil) {
      targetYaw = camFacingYaw;
      mascotState.restYaw = camFacingYaw;
    }
    if (isReduced) {
      mascotState.yaw = targetYaw;
      mascotState.yawVel = 0;
      mascotState.pitch = targetPitch;
      mascotState.pitchVel = 0;
      mascotState.roll = targetRoll;
      mascotState.rollVel = 0;
    } else {
      [mascotState.yaw, mascotState.yawVel] = stepCriticallyDampedAngle(mascotState.yaw, mascotState.yawVel, targetYaw, turnOmega, dt);
      [mascotState.pitch, mascotState.pitchVel] = stepCriticallyDamped(
        mascotState.pitch,
        mascotState.pitchVel,
        targetPitch,
        turnOmega,
        dt
      );
      [mascotState.roll, mascotState.rollVel] = stepCriticallyDamped(mascotState.roll, mascotState.rollVel, targetRoll, 6.4, dt);
    }
    const latVxForRoll = mascotState.vx * _vCamRight.x + mascotState.vz * _vCamRight.z;
    nanikaRoot.rotation.y = mascotState.yaw;
    nanikaRoot.rotation.x = mascotState.pitch;
    nanikaRoot.rotation.z = isReduced
      ? 0
      : mascotState.roll +
        THREE.MathUtils.clamp(-latVxForRoll * 0.032, -0.24, 0.24) +
        (mascotState.dragging || activePropKey === "perf" ? 0 : Math.sin(tNow * 1.1) * 0.022);

    if (!isReduced && tNow >= mascotState.nextBlinkAt) {
      mascotState.blinkUntil = tNow + 0.14;
      mascotState.nextBlinkAt = tNow + 2.8 + Math.random() * 2.6;
    }
    if (mascotState.dragging || (!isReduced && tNow < mascotState.flusterUntil)) {
      nanikaModel.setExpression("flustered");
    } else if (manaState.resting) {
      nanikaModel.setExpression("resting");
    } else if (activePropKey === "perf") {
      nanikaModel.setExpression("battleSlash");
    } else if (activePropKey === "ai" || activePropKey === "clip") {
      nanikaModel.setExpression("spellCast");
    } else if (activePropKey === "apps") {
      nanikaModel.setExpression(!isReduced && tNow < mascotState.blinkUntil ? "blink" : "idle");
    } else if (!isReduced && tNow < mascotState.happyUntil) {
      nanikaModel.setExpression("happy");
    } else if (!isReduced && tNow < mascotState.blinkUntil) {
      nanikaModel.setExpression("blink");
    } else {
      nanikaModel.setExpression("idle");
    }

    const glideSpeed = isReduced ? 0 : Math.hypot(mascotState.vx, mascotState.vy, mascotState.vz);
    const cast = advanceCast(isReduced ? null : activePropKey, dt);
    nanikaModel.update({
      stroke: cast,
      dt,
      squash: mascotState.squash,
      teleportDissolve,
      dragging: mascotState.dragging,
      lateralSpeed: latVxForRoll,
      verticalSpeed: mascotState.vy,
      activePropKey,
      weaponAimPitch,
      glideSpeed,
      resting: manaState.resting,
      reducedMotion: isReduced
    });

    const castHitBeat = cast?.hit ? cast : null;
    syncState.castRecoil *= isReduced ? 0 : Math.exp(-16 * dt);
    if (castHitBeat && !isReduced) syncState.castRecoil = castHitBeat.power || 1.0;

    /* Per-Prop Spring Physics, Hover Animations & Active VFX Emitters (Zero global jitter!) */
    const isNarrow = camera.aspect < 0.85;
    const baseSc = isNarrow ? 0.78 : 1.0;
    const smoothLerp = uiLerp;
    const vfxWorldOrigin = _vVfxOrigin;
    const fireDir = _vFireDir;

    const lockFormation = Boolean(pointer.hoveredSat || pointer.activeSat);
    if (isReduced) {
      companionState.x = 0;
      companionState.y = 0;
      companionState.vx = 0;
      companionState.vy = 0;
      companionHaloGroup.position.set(0, 0, 0);
      companionHaloGroup.scale.setScalar(isNarrow ? 0.72 : 1.0);
    } else {
      const compTargetX = lockFormation
        ? companionState.x
        : THREE.MathUtils.clamp(mascotState.x * 0.24 - ndc.x * 0.22, -1.15, 1.15);
      const compTargetY = lockFormation
        ? companionState.y
        : THREE.MathUtils.clamp((mascotState.y - mascotState.homeY) * 0.18 - ndc.y * 0.12, -0.55, 0.65);
      [companionState.x, companionState.vx] = stepCriticallyDamped(
        companionState.x,
        companionState.vx,
        compTargetX,
        2.6,
        dt
      );
      [companionState.y, companionState.vy] = stepCriticallyDamped(
        companionState.y,
        companionState.vy,
        compTargetY,
        2.6,
        dt
      );
      companionHaloGroup.position.set(companionState.x, companionState.y, 0);
      companionHaloGroup.scale.setScalar((isNarrow ? 0.72 : 1.0) * (1 + Math.sin(tNow * 0.85) * 0.012));
    }

    for (let si = 0; si < satellites.length; si++) {
      const sat = satellites[si];
      // The upper pair opens first, followed by the lower pair.
      const start = sat.basePos[1] > 0 ? 0.1 : 0.21;
      const arrive = THREE.MathUtils.smoothstep(entrance, start, start + 0.48);
      const hovered = pointer.hoveredSat === sat;
      const selected = appState.selectedSat === sat.spec.key;
      const active = sat.dragging;
      const neededCost = MANA_COST[sat.spec.key] || 0;
      const activeCast = active && (neededCost === 0 || (!manaState.resting && manaState.value >= neededCost));
      const focused = hovered || selected || active;

      if (activeCast) {
        sat.holdTime += dt;
      }

      sat.hoverMix = THREE.MathUtils.lerp(sat.hoverMix, focused ? 1 : 0, smoothLerp);
      sat.castMix = THREE.MathUtils.lerp(sat.castMix, activeCast ? 1 : 0, smoothLerp);
      const sock = companionSockets[si];
      if (sock) {
        sock.mat.opacity = arrive * (0.14 + sat.hoverMix * 0.18 + sat.castMix * 0.2);
        const sockSc = isReduced ? 0.48 : 0.48 + sat.hoverMix * 0.16;
        sock.sprite.scale.set(sockSc, sockSc, 1);
      }

      if (active && pointer.hasNdc) {
        projectNdcToPropDrag(pointer.lastNdcX, pointer.lastNdcY, sat.dragTarget);
      }
      const bp = sat.basePos || sat.spec.desktopPos;
      // Share one clock per row so hovering or grabbing cannot leave the pair out of phase.
      const phase = tNow + sat.spec.phase;
      const drift = isReduced ? 0 : 1 - 0.92 * sat.hoverMix;
      const bobY = Math.sin(phase * 1.25) * 0.1 * drift;
      const bobX = Math.cos(phase * 0.85) * 0.065 * drift * Math.sign(bp[0]);
      const bobZ = Math.sin(phase * 0.65) * 0.06 * drift;
      const tx = active ? sat.dragTarget.x : bp[0] + companionState.x + bobX;
      const ty = active ? sat.dragTarget.y : bp[1] + companionState.y + bobY;
      const tz = active ? sat.dragTarget.z : bp[2] + bobZ;

      if (isReduced) {
        sat.pos.set(tx, ty, tz);
        sat.vel.set(0, 0, 0);
      } else if (active) {
        const prevX = sat.pos.x;
        const prevY = sat.pos.y;
        const prevZ = sat.pos.z;
        sat.pos.set(tx, ty, tz);
        const invDt = 1 / Math.max(dt, 0.008);
        sat.vel.lerp(_vDragVel.set((tx - prevX) * invDt, (ty - prevY) * invDt, (tz - prevZ) * invDt), 0.35);
      } else {
        const pStiff = 24;
        const pDamp = 6.4;
        sat.vel.x += ((tx - sat.pos.x) * pStiff - sat.vel.x * pDamp) * dt;
        sat.vel.y += ((ty - sat.pos.y) * pStiff - sat.vel.y * pDamp) * dt;
        sat.vel.z += ((tz - sat.pos.z) * pStiff - sat.vel.z * pDamp) * dt;
        sat.pos.addScaledVector(sat.vel, dt);
      }
      sat.pivot.visible = arrive > 0;
      if (!sat.pivot.visible) continue;
      sat.pivot.position.copy(sat.pos);
      sat.pivot.position.x *= 0.81 + 0.19 * arrive;
      sat.pivot.position.y -= 0.32 * (1 - arrive);
      if (!active && sat.returning) {
        const distToHome = Math.hypot(sat.pos.x - tx, sat.pos.y - ty, sat.pos.z - tz);
        const speed = sat.vel.length();
        const effectBusy =
          (sat.spec.key === "perf" && jceState.mode !== "idle") ||
          (sat.spec.key === "apps" && (blinkState.active || gravLensState.arrive.active));
        if (distToHome < 0.18 && speed < 0.4 && !effectBusy) {
          sat.returning = false;
        }
      }

      const art = sat.art;
      // The weapon compresses during the same windup that drives the VRMA clip.
      const charge = activeCast && cast && cast.phase < 0.48 ? THREE.MathUtils.smoothstep(cast.phase, 0, 0.48) : 0;
      const recoil = activeCast ? syncState.castRecoil : 0;
      if (art.kind === "staff") {
        const spinRate = 0.9 + sat.hoverMix * 1.6 + sat.castMix * 3.0;
        art.orb.rotation.y += dt * spinRate;
        art.orb.scale.setScalar(1 - 0.23 * charge + 0.11 * recoil);
        const castDir = activeCast ? computeCombatAimDir(sat) : null;
        if (castDir) {
          _qTargetRot.setFromUnitVectors(UP_AXIS, castDir);
        } else {
          _ePropIdle.set(0, 0, -0.32);
          _qTargetRot.setFromEuler(_ePropIdle);
        }
        art.body.quaternion.slerp(_qTargetRot, 1 - Math.exp(-12 * dt));
        art.body.position.set(-0.08, -0.29, 0).multiplyScalar(1 - sat.castMix);
        if (!isReduced) {
          const sun = gravLensUniforms.uSun.value;
          projectLens(art.orb.getWorldPosition(sun));
          sun.z *= baseSc * sat.hoverScale * arrive;
        }
        art.orbMat.uniforms.uBoost.value = sat.hoverMix * 0.55 + sat.castMix * 0.85 + recoil * 0.6;
        art.solarCorona.material.uniforms.uBoost.value = sat.hoverMix * 0.3 + sat.castMix * 0.65 + recoil;
        art.flameAuraMat.opacity = 0.24 + sat.hoverMix * 0.12 + sat.castMix * 0.22;
        const auraSc = 1.05 + sat.hoverMix * 0.18 + sat.castMix * 0.35 + Math.sin(tNow * 14) * 0.04 * sat.hoverMix;
        art.flameAura.scale.set(auraSc, auraSc, 1);

        if (art.coins) {
          art.coinPhase += dt * (0.55 + sat.hoverMix * 0.28);
          for (const c of art.coins) {
            const a = c.baseA + art.coinPhase;
            const r = 0.68 + sat.hoverMix * 0.11;
            c.holder.position.set(Math.cos(a) * r, -0.29 + Math.sin(a * 2) * 0.12, Math.sin(a) * r);
            c.holder.lookAt(camera.position);
          }
        }

        if (activeCast) {
          art.tipMarker.getWorldPosition(vfxWorldOrigin);
          if (castHitBeat && spendMana(castHitBeat.heavy ? FINISHER_COST.ai : MANA_COST.ai, "ai")) {
            const volleyCount = castHitBeat.heavy ? 2 : 1;
            pushPropFx(createSeal("fireball", vfxWorldOrigin, castDir, castHitBeat.heavy ? 1.36 : 1.05, false));
            pulseCombatImpact(vfxWorldOrigin, 0xf97316, castHitBeat.heavy ? 7.6 : 6.2, castHitBeat.heavy ? 0.11 : 0.045);
            const axis = volleyAxis(castDir);
            for (let v = 0; v < volleyCount; v++) {
              const offset = volleyCount > 1 ? (v === 0 ? -0.17 : 0.17) : 0;
              const spreadDir = castDir.clone().addScaledVector(axis, offset).normalize();
              pushPropFx(createProjectile("fireball", vfxWorldOrigin, spreadDir));
            }
            for (let k = 0; k < (castHitBeat.heavy ? 6 : 4); k++) {
              spawnFireParticle(vfxWorldOrigin, castDir, 1.05 * (castHitBeat.power || 1));
            }
          } else {
            sat.emitAccum += dt * 14;
            while (sat.emitAccum >= 1) {
              sat.emitAccum -= 1;
              fireDir.set((Math.random() - 0.5) * 0.4, 1, 0.2).normalize();
              spawnFireParticle(vfxWorldOrigin, fireDir, 0.78);
            }
          }
        } else if (!isReduced && arrive > 0.7) {
          const idleFlameRate = sat.hoverMix > 0.25 ? 8 : 5;
          sat.emitAccum += dt * idleFlameRate;
          art.tipMarker.getWorldPosition(vfxWorldOrigin);
          while (sat.emitAccum >= 1) {
            sat.emitAccum -= 1;
            _vChillOrigin.copy(vfxWorldOrigin);
            _vChillOrigin.x += (Math.random() - 0.5) * 0.32;
            fireDir.set((Math.random() - 0.5) * 0.35, 1, 0.2).normalize();
            spawnFireParticle(_vChillOrigin, fireDir, sat.hoverMix > 0.25 ? 0.42 : 0.32);
          }
          sat.chillAccum += dt * (sat.hoverMix > 0.25 ? 10 : 5.2);
          while (sat.chillAccum >= 1) {
            sat.chillAccum -= 1;
            _vChillOrigin.copy(vfxWorldOrigin);
            _vChillOrigin.x += (Math.random() - 0.5) * 0.44;
            _vSparkleVel.set((Math.random() - 0.5) * 0.5, 1.15, 0.12);
            spawnFrostSparkle(_vChillOrigin, _vSparkleVel, {
              color: Math.random() < 0.5 ? 0xfef08a : 0xfb923c,
              scale: 0.78,
              maxLife: 0.58
            });
          }
        }
      } else if (art.kind === "book") {
        const openAngle = 0.38 - sat.hoverMix * 0.17 + sat.castMix * 0.28 + 0.32 * charge - 0.24 * recoil;
        art.leftCoverPivot.rotation.y = openAngle;
        art.rightCoverPivot.rotation.y = -openAngle;
        const bookAimDir = activeCast ? computeCombatAimDir(sat) : null;
        if (bookAimDir) {
          _vAimRight.crossVectors(_vCamUp, bookAimDir);
          if (_vAimRight.lengthSq() < 1e-4) _vAimRight.copy(_vCamRight);
          else _vAimRight.normalize();
          _vAimUp.crossVectors(bookAimDir, _vAimRight).normalize();
          _mAimBasis.makeBasis(_vAimRight, _vAimUp, bookAimDir);
          _qTargetRot.setFromRotationMatrix(_mAimBasis);
        } else {
          const latTiltX = sat.vel.dot(_vCamRight);
          const latTiltY = sat.vel.dot(_vCamUp);
          _ePropIdle.set(
            0.14 - THREE.MathUtils.clamp(latTiltY * 0.035, -0.25, 0.25),
            -0.18 + THREE.MathUtils.clamp(latTiltX * 0.04, -0.35, 0.35),
            0.06
          );
          _qTargetRot.setFromEuler(_ePropIdle);
        }
        art.body.quaternion.slerp(_qTargetRot, 1 - Math.exp(-10 * dt));

        for (const page of art.pages) page.emissiveIntensity = 0.48 + sat.hoverMix * 0.21 + charge * 0.42;
        for (const rack of art.racks) {
          rack.position.y = 0.066 + 0.032 * Math.sin(tNow * 2.4) + 0.09 * charge;
          rack.scale.setScalar(1 + 0.14 * sat.hoverMix + 0.28 * charge - 0.18 * recoil);
        }
        art.spineGem.rotation.y += dt * (1.4 + sat.hoverMix * 1.4);
        art.spineGem.position.y = 0.48 + Math.sin(tNow * 2.4) * 0.035 + 0.15 * charge;
        art.runeSeal.position.z = 0.27 + 0.22 * charge + 0.37 * recoil;
        art.runeSeal.rotation.z -= dt * (0.45 + sat.hoverMix * 1.1 + sat.castMix * 2.2);
        art.runeSealMat.opacity = 0.09 + sat.hoverMix * 0.07 + charge * 0.15;
        const sealSc = 1.04 + sat.hoverMix * 0.14 + sat.castMix * 0.18;
        art.runeSeal.scale.set(sealSc, sealSc, 1);
        art.frostHalo.material.uniforms.uBoost.value = sat.hoverMix * 0.3 + sat.castMix * 0.62;
        art.auraGlowMat.opacity = 0.09 + sat.hoverMix * 0.04 + sat.castMix * 0.11;

        if (activeCast) {
          art.muzzleMarker.getWorldPosition(vfxWorldOrigin);
          if (castHitBeat && spendMana(castHitBeat.heavy ? FINISHER_COST.clip : MANA_COST.clip, "clip")) {
            const castDir = computeCombatAimDir(sat);
            pushPropFx(createSeal("iceBolt", vfxWorldOrigin, castDir, castHitBeat.heavy ? 1.85 : 1.45, false));
            pulseCombatImpact(vfxWorldOrigin, 0x38bdf8, castHitBeat.heavy ? 8.6 : 6.8, castHitBeat.heavy ? 0.065 : 0.04);
            const axis = volleyAxis(castDir);
            const fanOffsets = castHitBeat.heavy ? [-0.46, -0.22, 0, 0.22, 0.46] : [-0.28, 0, 0.28];
            for (let k = 0; k < fanOffsets.length; k++) {
              const spreadDir = castDir.clone().addScaledVector(axis, fanOffsets[k]).normalize();
              const isCenter = fanOffsets[k] === 0;
              const lanceScale = castHitBeat.heavy ? (isCenter ? 1.42 : 1.08) : isCenter ? 1.22 : 0.98;
              pushPropFx(createProjectile("iceBolt", vfxWorldOrigin, spreadDir, lanceScale));
            }
          } else {
            sat.emitAccum += dt * 14;
            while (sat.emitAccum >= 1) {
              sat.emitAccum -= 1;
              _vSparkleVel.set(0, 0.75, 0.2);
              spawnFrostSparkle(vfxWorldOrigin, _vSparkleVel, { color: 0xe0f2fe });
            }
          }
        } else if (!isReduced && arrive > 0.7) {
          art.muzzleMarker.getWorldPosition(vfxWorldOrigin);
          const idleChillRate = sat.hoverMix > 0.25 ? 6 : 4;
          sat.chillAccum += dt * idleChillRate;
          while (sat.chillAccum >= 1) {
            sat.chillAccum -= 1;
            const sideSign = Math.random() < 0.5 ? -1 : 1;
            _vChillOrigin.set(
              vfxWorldOrigin.x + sideSign * (0.34 + Math.random() * 0.28),
              vfxWorldOrigin.y - 0.32 - Math.random() * 0.18,
              vfxWorldOrigin.z - 0.06
            );
            _vChillVel.set(sideSign * (0.22 + Math.random() * 0.3), -0.45 - Math.random() * 0.2, 0.08);
            spawnFrostMist(_vChillOrigin, _vChillVel, 0.95 + Math.random() * 0.32, {
              softVapor: true,
              gravity: -0.32,
              opacity: 0.11,
              maxLife: 1.02,
              color: Math.random() < 0.5 ? 0xbae6fd : 0x7dd3fc
            });
          }
          const idleSparkRate = sat.hoverMix > 0.25 ? 7.0 : 4.5;
          sat.emitAccum += dt * idleSparkRate;
          while (sat.emitAccum >= 1) {
            sat.emitAccum -= 1;
            const sideSign = Math.random() < 0.5 ? -1 : 1;
            _vChillOrigin.set(
              vfxWorldOrigin.x + sideSign * (0.38 + Math.random() * 0.24),
              vfxWorldOrigin.y - 0.26 - Math.random() * 0.28,
              vfxWorldOrigin.z + 0.05
            );
            _vSparkleVel.set(sideSign * 0.24 + (Math.random() - 0.5) * 0.24, -0.28, 0.14);
            spawnFrostSparkle(_vChillOrigin, _vSparkleVel, {
              color: Math.random() < 0.5 ? 0xe0f2fe : 0x7dd3fc,
              scale: 0.45,
              opacity: 0.65,
              maxLife: 0.65
            });
          }
        }
      } else if (art.kind === "cube") {
        const spinRate = 0.32 + sat.hoverMix * 0.66 + sat.castMix * 1.4;
        art.body.rotation.y += dt * spinRate;
        art.body.rotation.x += dt * spinRate * 0.45;
        art.gate.material.uniforms.uBoost.value = sat.hoverMix * 0.46 + sat.castMix;
        art.gate.scale.setScalar(1 + sat.hoverMix * 0.14 + sat.castMix * 0.38);
        for (const tObj of art.tiles) {
          const pop = 1 + sat.hoverMix * 0.2 + sat.castMix * 0.24;
          tObj.tile.position.set(tObj.basePos[0] * pop, tObj.basePos[1] * pop, 0.305 + sat.hoverMix * 0.05);
          tObj.mat.emissiveIntensity = 0.55 + sat.hoverMix * 0.6 + sat.castMix * 0.7;
        }
        sat.pivot.getWorldPosition(vfxWorldOrigin);
        const echoRate = activeCast ? 8 : sat.hoverMix > 0.35 ? 3.5 : isReduced ? 0 : 1.8;
        if (echoRate > 0 && arrive > 0.7) {
          sat.emitAccum += dt * echoRate;
          while (sat.emitAccum >= 1) {
            sat.emitAccum -= 1;
            spawnPortalEcho(vfxWorldOrigin, Math.random() < 0.5 ? 0x67e8f9 : 0xc084fc);
          }
        }
        if (activeCast && blinkState.pendingMove) {
          blinkState.stillTime += dt;
          if (blinkState.stillTime >= 0.18 && now >= blinkState.cooldownUntil && !blinkState.active) {
            updateCameraBasis();
            _jceProjCenter.copy(sat.pos).project(camera);
            const side = _jceProjCenter.x >= 0 ? -1 : 1;
            _vBlinkBase.copy(sat.pos).addScaledVector(_vCamRight, side * 1.35);
            compute3DTeleportTarget(_vBlinkBase, true, _vBlinkTarget);
            triggerAstralBlink(_vBlinkTarget.x, _vBlinkTarget.y, _vBlinkTarget.z);
          }
        }
      } else if (art.kind === "blade") {
        const slashDir = activeCast ? computeCombatAimDir(sat) : null;
        if (slashDir) {
          _qTargetRot.setFromUnitVectors(UP_AXIS, slashDir);
        } else {
          _ePropIdle.set(0, Math.sin(tNow * 1.1) * 0.18, 0.34);
          _qTargetRot.setFromEuler(_ePropIdle);
        }
        art.body.quaternion.slerp(_qTargetRot, 1 - Math.exp(-12 * dt));
        art.body.position.set(0, -art.center * (1 - sat.castMix), 0).applyQuaternion(art.body.quaternion);
        art.sheathFlash *= Math.exp(-26 * dt);
        const phantomBoost = sat.hoverMix * 0.2 + sat.castMix * 0.55 + art.sheathFlash * 2.2;
        art.bladeMat.uniforms.uBoost.value = phantomBoost;
        // Integrate spin independently of the sky clock. Finish the turn under
        // the sheath flash so a new cut can interrupt the return without a jump.
        const wake = art.bladeMat.uniforms.uWake.value;
        const turn = Math.PI * 2;
        if (isReduced) {
          wake.set(0, 0, 0);
        } else {
          wake.x = sat.castMix;
          if (activeCast) {
            const spin = 6.8 + Math.min(4.2, sat.vel.length() * 0.32);
            wake.y = (wake.y + spin * dt * wake.x) % turn;
          } else if (wake.y > 0) {
            wake.y += (turn - wake.y) * (1 - Math.exp(-13 * dt));
            if (turn - wake.y < 0.001) wake.y = 0;
          }
          wake.z = art.sheathFlash;
        }
        art.gripMat.uniforms.uTime.value = tNow;
        art.gripMat.uniforms.uBoost.value = phantomBoost;
        art.guardMat.uniforms.uTime.value = tNow;
        art.guardMat.uniforms.uBoost.value = phantomBoost;
        art.coreGemMat.opacity = 0.48 + sat.hoverMix * 0.08 + sat.castMix * 0.1 + art.sheathFlash * 0.2;
        for (let gi = 0; gi < art.ghosts.length; gi++) {
          const g = art.ghosts[gi];
          g.mat.uniforms.uTime.value = tNow - g.lag * 0.35;
          g.mat.uniforms.uBoost.value = phantomBoost;
          const phase = tNow * 2.1 + gi * 1.55;
          const velOffX = THREE.MathUtils.clamp(-sat.vel.x * 0.024 * g.lag, -0.22, 0.22);
          const velOffY = THREE.MathUtils.clamp(-sat.vel.y * 0.024 * g.lag, -0.22, 0.22);
          g.group.position.set(
            Math.cos(phase) * 0.025 * g.lag + velOffX,
            Math.sin(phase * 1.2) * 0.045 * g.lag + velOffY,
            -0.06 * (gi + 1)
          );
          g.group.rotation.z = Math.sin(phase) * 0.021 * g.lag;
          g.group.rotation.y = Math.cos(phase * 0.8) * 0.12 * g.lag;
        }
        if (art.qiAuraMat) {
          art.qiAuraMat.uniforms.uTime.value = tNow;
          art.qiAuraMat.uniforms.uBoost.value = sat.hoverMix * 0.2 + sat.castMix * 0.55 + art.sheathFlash * 1.2;
        }
        art.auraGlowMat.opacity = Math.min(0.45, 0.06 + sat.hoverMix * 0.04 + sat.castMix * 0.06 + art.sheathFlash * 0.28);
        const glowSc = 0.95 + sat.hoverMix * 0.12 + sat.castMix * 0.18 + art.sheathFlash * 0.45;
        art.auraGlow.scale.set(glowSc, glowSc, 1);

        if (activeCast) {
          art.tipMarker.getWorldPosition(vfxWorldOrigin);
          if (!isReduced) {
            _vTipNdc.copy(vfxWorldOrigin).project(camera);
            const bu = _vTipNdc.x * 0.5 + 0.5;
            const bv = _vTipNdc.y * 0.5 + 0.5;
            if (jceState.mode !== "slicing") {
              clearJceField();
              jceState.mode = "slicing";
              jceState.cutCount = 0;
              jceState.strokeU = bu;
              jceState.strokeV = bv;
              jceState.dragCooldown = 0;
              jceState.releaseAge = 0;
              jceState.needsFreezeCopy = false;
            }
            jceState.dragCooldown = Math.max(0, jceState.dragCooldown - dt);
            sat.emitAccum += dt * 8;
            while (sat.emitAccum >= 1) {
              sat.emitAccum -= 1;
              _vSparkleVel.set((Math.random() - 0.5) * 1.4, (Math.random() - 0.5) * 1.4, 0.16);
              spawnFrostSparkle(vfxWorldOrigin, _vSparkleVel, {
                color: Math.random() < 0.5 ? 0x67e8f9 : 0x818cf8,
                scale: 0.42,
                opacity: 0.82,
                maxLife: 0.36
              });
            }
          }
          const speedNorm = THREE.MathUtils.clamp(glideSpeed / 5.5, 0, 1);
          const wakeRate = 18 + Math.min(26, glideSpeed * 4.5);
          sat.glideWakeAccum += dt * wakeRate;
          const trailDirX = Math.abs(mascotState.vx) > 0.45 ? -Math.sign(mascotState.vx) : -slashDir.x;
          _vTrailDir.set(trailDirX || -1, -mascotState.vy * 0.08, 0.12).normalize();
          while (sat.glideWakeAccum >= 1) {
            sat.glideWakeAccum -= 1;
            spawnGlideWake(nanikaRoot.position, _vTrailDir, speedNorm);
          }
        } else {
          if (jceState.mode === "slicing") {
            triggerJceSheathRelease(sat);
          }
          if (!isReduced && arrive > 0.7) {
            sat.emitAccum += dt * (sat.hoverMix > 0.25 ? 6.5 : 4.5);
            sat.pivot.getWorldPosition(vfxWorldOrigin);
            while (sat.emitAccum >= 1) {
              sat.emitAccum -= 1;
              const sideSign = Math.random() < 0.5 ? -1 : 1;
              _vChillOrigin.set(
                vfxWorldOrigin.x + sideSign * (0.24 + Math.random() * 0.26),
                vfxWorldOrigin.y + (Math.random() - 0.5) * 0.85,
                vfxWorldOrigin.z + 0.05
              );
              _vSparkleVel.set(sideSign * 0.22 + (Math.random() - 0.5) * 0.35, 0.72 + Math.random() * 0.35, 0.14);
              spawnFrostSparkle(_vChillOrigin, _vSparkleVel, {
                color: Math.random() < 0.55 ? 0xa7f3d0 : 0xbae6fd,
                scale: 0.45,
                opacity: 0.62,
                maxLife: 0.58
              });
            }
          }
        }
      }

      sat.hoverScale = isReduced
        ? 1.0
        : THREE.MathUtils.lerp(sat.hoverScale, active ? 1.05 : hovered || selected ? 1.13 : 1.0, smoothLerp);
      sat.pivot.scale.setScalar(baseSc * sat.hoverScale * arrive);
    }

    /* Update Active 3D Prop VFX Particles & Projectiles */
    const pendingSpawns = [];
    for (let i = propFx.length - 1; i >= 0; i--) {
      const fx = propFx[i];
      // A frame can straddle the swap. Reuse the avatar clock through that frame.
      if (fx.kind === "fold" && blinkState.active) {
        fx.life = blinkState.phase - (fx.arrival ? DEPART_TIME : 0);
      } else {
        fx.life += dt;
      }
      if (fx.life >= fx.maxLife) {
        if (fx.kind === "fireball" || fx.kind === "iceBolt") {
          const remaining = fx.maxLife - (fx.life - dt);
          const end = fx.obj.position.clone().addScaledVector(fx.dir, fx.speed * remaining);
          pendingSpawns.push({ type: fx.kind === "fireball" ? "fireImpact" : "iceShatter", pos: end });
        }
        releaseFxEntry(fx);
        propFx.splice(i, 1);
        continue;
      }
      const p = fx.life / fx.maxLife;
      fx.obj.position.x += fx.vx * dt;
      fx.obj.position.y += fx.vy * dt;
      fx.obj.position.z += fx.vz * dt;

      if (fx.kind === "flame") {
        fx.vy += 1.8 * dt;
        const sc = fx.baseSc * (1 - p * 0.72);
        fx.obj.scale.set(sc * (fx.burning ? 1.05 : 0.42), sc * (fx.burning ? 2.95 : 1.32), 1);
        fx.mats[0].opacity = (1 - p) * (fx.burning ? 0.52 : 0.92);
      } else if (fx.kind === "fireball" || fx.kind === "iceBolt") {
        const ice = fx.kind === "iceBolt";
        fx.head.rotation.y += dt * (ice ? 9.5 : 6.5);
        fx.uniforms.uTime.value = fx.life;
        fx.uniforms.uFade.value = 1 - THREE.MathUtils.smoothstep(p, 0.88, 1);
        fx.wake.scale.y = Math.min(ice ? 2.45 : 2.9, fx.speed * fx.life / fx.obj.scale.x);
        const fade = fx.uniforms.uFade.value;
        fx.shell.rotation.y -= dt * (ice ? 12 : 8.5);
        fx.glow.material.opacity = fade * (ice ? 0.31 : 0.52);
        const size = ice ? 1.94 : 1.65 + 0.16 * Math.sin(fx.life * 28);
        fx.glow.scale.set(size, size, 1);
        fx.glint.material.opacity = 0.59 * fade;
        // Space samples along the flight path even on slower frames. Never
        // trade the mist for a glint, both must outlive the lance.
        const rate = ice ? 33 : 48;
        fx.trailAccum += dt * rate;
        while (fx.trailAccum >= 1) {
          fx.trailAccum -= 1;
          pendingSpawns.push({
            type: ice ? "iceTrail" : "fireTrail",
            pos: fx.obj.position.clone().addScaledVector(fx.dir, -fx.speed * fx.trailAccum / rate),
            dir: fx.dir.clone().negate()
          });
        }
      } else if (fx.kind === "spark") {
        fx.mat.opacity = (1 - p) * 0.88;
        const sc = fx.baseSc * (1 - p * 0.45);
        fx.obj.scale.set(sc, sc, 1);
      } else if (fx.kind === "frostMist") {
        if (fx.gravity) fx.vy += fx.gravity * dt;
        fx.mat.rotation += 0.69 * dt;
        fx.mat.opacity = (1 - p) * fx.baseOpacity * THREE.MathUtils.smoothstep(p, 0, 0.16);
        const sc = fx.baseSc * (1 + p * 0.95);
        fx.obj.scale.set(sc * (fx.aspectX || 1), sc, 1);
      } else if (fx.kind === "manaMote") {
        fx.mat.opacity = Math.sin(p * Math.PI) * fx.baseOpacity;
        const sc = fx.baseSc * (0.85 + Math.sin(p * Math.PI) * 0.35);
        fx.obj.scale.set(sc, sc, 1);
      } else if (fx.kind === "iceShard") {
        fx.obj.rotation.x += dt * 12;
        fx.obj.rotation.z += dt * 10;
        fx.mat.opacity = (1 - p) * 0.94;
      } else if (fx.kind === "seal") {
        fx.mat.uniforms.uProgress.value = p;
        const scale = fx.impact ? 1 - 0.91 * (1 - p) ** 3 : 0.56 + 0.44 * p;
        fx.obj.scale.setScalar(fx.radius * scale);
        if (!fx.impact) fx.obj.rotateZ(dt * 4.5);
      } else if (fx.kind === "impactRing") {
        const ease = 1 - Math.pow(1 - p, 3);
        fx.obj.scale.setScalar(1 + ease * fx.maxScale);
        fx.mat.opacity = (1 - p) * 0.9;
      } else if (fx.kind === "fold") {
        fx.obj.material.uniforms.uAge.value = fx.life;
      } else if (fx.kind === "glideStreak") {
        fx.mat.opacity = (1 - p) * fx.baseOpacity;
      } else if (fx.kind === "glideWisp") {
        fx.mat.opacity = (1 - p) * fx.baseOpacity;
        const sc = fx.baseSc * (1 + p * 0.45);
        fx.obj.scale.set(sc * 1.85, sc * (0.48 - p * 0.14), 1);
      }
    }
    for (const sp of pendingSpawns) {
      if (sp.type === "fireTrail") {
        spawnFireParticle(sp.pos, sp.dir, 0.92, true);
      } else if (sp.type === "iceTrail") {
        sp.dir.multiplyScalar(0.42);
        spawnFrostMist(sp.pos, sp.dir, 1.66, {
          color: Math.random() < 0.48 ? 0xc7eeff : 0x4abaff,
          softVapor: true, opacity: 0.39, gravity: -1.32, maxLife: 0.62 + Math.random() * 0.24
        });
        if (Math.random() < 0.52) {
          spawnFrostSparkle(sp.pos, sp.dir, { scale: 0.36 + Math.random() * 0.47, maxLife: 0.67 });
        }
      } else if (sp.type === "fireImpact") {
        pushPropFx(createSeal("fireball", sp.pos, impactNormal.subVectors(camera.position, sp.pos).normalize(), 2.45, true));
        for (let k = 0; k < 10; k++) {
          const a = (k / 10) * Math.PI * 2;
          spawnFireParticle(sp.pos, new THREE.Vector3(Math.cos(a) * 1.3, Math.sin(a) * 1.3, 0.2), 1.08, true);
        }
      } else if (sp.type === "iceShatter") {
        pushPropFx(createSeal("iceBolt", sp.pos, impactNormal.subVectors(camera.position, sp.pos).normalize(), 2.18, true));
        spawnIceShardBurst(sp.pos);
        for (let k = 0; k < 6; k++) {
          const a = (k / 6) * Math.PI * 2;
          spawnFrostMist(sp.pos, new THREE.Vector3(Math.cos(a) * 1.4, Math.sin(a) * 1.4, 0.15), 1.15);
        }
        for (let k = 0; k < 8; k++) {
          const a = (k / 8) * Math.PI * 2;
          spawnFrostSparkle(sp.pos, new THREE.Vector3(Math.cos(a) * 2.2, Math.sin(a) * 2.2, 0.2));
        }
      }
    }

    if (pointer.hoveredSat && (pointer.hoveredSat.dragging || pointer.hoveredSat.returning)) {
      pointer.hoveredSat = null;
    }
    const anyPropBusy =
      Boolean(pointer.activeSat) ||
      jceState.mode !== "idle" ||
      satellites.some((s) => s.dragging || s.returning);
    const desiredTooltipKey = anyPropBusy
      ? null
      : pointer.hoveredSat
        ? pointer.hoveredSat.spec.key
        : appState.selectedSat || null;
    const changed = desiredTooltipKey !== tooltipState.key;
    if (desiredTooltipKey && (changed || !satCardFace.visible || !tooltipState.width)) {
      positionItemCard(satellites.find((sat) => sat.spec.key === desiredTooltipKey));
    }
    if (desiredTooltipKey && changed) {
      tooltipState.key = desiredTooltipKey;
      satCardHud.redraw();
    }
    tooltipState.alpha = isReduced || anyPropBusy
      ? desiredTooltipKey ? 1 : 0
      : THREE.MathUtils.lerp(
          tooltipState.alpha,
          desiredTooltipKey ? 1 : 0,
          1 - Math.exp(-29 * dt)
        );
    satCardFace.visible = tooltipState.alpha > 0.01;
    satCardFace.material.opacity = tooltipState.alpha;

    if (satCardFace.visible) {
      const pop = isReduced ? 1 : 0.965 + tooltipState.alpha * 0.035;
      satCardFace.scale.set(tooltipState.width * pop, tooltipState.height * pop, 1);
    }

    const dlTargetScale = isReduced || pointer.hoveredType !== "download" ? 1.0 : 1.045;
    const dlSc = isReduced ? 1.0 : THREE.MathUtils.lerp(dlCapsule.scale.x, dlTargetScale, smoothLerp);
    dlCapsule.scale.set(dlSc, dlSc, 1);
    dlAuraMat.opacity = THREE.MathUtils.lerp(
      dlAuraMat.opacity,
      pointer.hoveredType === "download" ? (isReduced ? 0.34 : 0.38) : 0.18,
      smoothLerp
    );

    const moreHover = pointer.hoveredType === "moreDownloads";
    const moreSc = isReduced ? 1.0 : THREE.MathUtils.lerp(moreDlFace.scale.x, moreHover ? 1.055 : 1.0, smoothLerp);
    moreDlFace.scale.set(moreSc, moreSc, 1);
    moreDlFace.material.opacity = THREE.MathUtils.lerp(moreDlFace.material.opacity, moreHover ? 1.0 : 0.88, smoothLerp);

    if (entrance < entranceDuration) {
      dlAuraMat.opacity = 0.18 * dlMainFace.material.opacity;
      moreDlFace.material.opacity = 0.88 * THREE.MathUtils.smoothstep(entrance, 0.82, entranceDuration);
    }

    githubCharm.hoverSc = isReduced
      ? 1.0
      : THREE.MathUtils.lerp(githubCharm.hoverSc, pointer.hoveredType === "github" ? 1.07 : 1.0, smoothLerp);
    langCharm.hoverSc = isReduced
      ? 1.0
      : THREE.MathUtils.lerp(langCharm.hoverSc, pointer.hoveredType === "lang" ? 1.07 : 1.0, smoothLerp);
    const blockedPulse = !isReduced && ost.blocked ? 0.045 * Math.sin(tNow * 6.5) : 0;
    soundCharm.hoverSc = isReduced
      ? 1.0
      : THREE.MathUtils.lerp(soundCharm.hoverSc, (pointer.hoveredType === "sound" ? 1.07 : 1.0) + blockedPulse, smoothLerp);
    githubCharm.mesh.scale.setScalar(hudLayoutState.scale * githubCharm.hoverSc);
    langCharm.mesh.scale.setScalar(hudLayoutState.scale * langCharm.hoverSc);
    soundCharm.mesh.scale.setScalar(hudLayoutState.scale * soundCharm.hoverSc);

    for (let i = burstParticles.length - 1; i >= 0; i--) {
      const bp = burstParticles[i];
      bp.life += dt;
      if (bp.life >= bp.maxLife) {
        scene.remove(bp.sp);
        bp.sp.material.dispose();
        burstParticles.splice(i, 1);
      } else {
        const p = bp.life / bp.maxLife;
        const damp = Math.exp(-(bp.drag || 0) * dt);
        bp.vx *= damp;
        bp.vy = bp.vy * damp - (bp.gravity || 0) * dt;
        bp.vz *= damp;
        bp.sp.position.x += bp.vx * dt;
        bp.sp.position.y += bp.vy * dt;
        bp.sp.position.z += bp.vz * dt;
        const twinkle = bp.twinklePhase ? 0.65 + 0.35 * Math.sin(tNow * 22 + bp.twinklePhase) : 1;
        bp.sp.material.opacity = Math.pow(1 - p, 1.75) * twinkle;
        const sc = (bp.baseSc || 0.3) * (1 - p * 0.72);
        bp.sp.scale.set(sc, sc, 1);
      }
    }

    for (let i = shockwaves.length - 1; i >= 0; i--) {
      const sw = shockwaves[i];
      sw.age += dt;
      if (sw.age >= sw.maxAge) {
        scene.remove(sw.ring);
        sw.mat.dispose();
        shockwaves.splice(i, 1);
      } else {
        sw.mat.uniforms.uProgress.value = sw.age / sw.maxAge;
        sw.ring.lookAt(camera.position);
      }
    }

    const viewAspect = camera.aspect || 1;
    if (!isReduced) {
      const head = gravLensUniforms.uHead.value;
      if (nanikaRoot.visible && nanikaModel.getHeadPosition(head)) projectLens(head);
      else head.set(0, 0, 0);

      /* Well 0: Astral Cube continuous pure-optical Einsteinian gravitational lensing */
      const cubeSat = satellites.find((s) => s.spec.key === "apps");
      if (cubeSat) {
        cubeSat.pivot.getWorldPosition(_jceWorldPos);
        _jceProjCenter.copy(_jceWorldPos).project(camera);
        _jceRadWorld.copy(_jceWorldPos).addScaledVector(_vCamRight, 0.62);
        _jceProjEdge.copy(_jceRadWorld).project(camera);
        const cu = _jceProjCenter.x * 0.5 + 0.5;
        const cv = _jceProjCenter.y * 0.5 + 0.5;
        const eu = _jceProjEdge.x * 0.5 + 0.5;
        const ev = _jceProjEdge.y * 0.5 + 0.5;
        const rCube = THREE.MathUtils.clamp(Math.hypot((eu - cu) * viewAspect, ev - cv), 0.036 * Math.min(1, camCtrl.baseDist / camCtrl.depth), 0.14);
        const cubeRScale = 1.14 + cubeSat.hoverMix * 0.16 + cubeSat.castMix * 0.34;
        const cubeStrength = 0.24 + cubeSat.hoverMix * 0.14 + cubeSat.castMix * 0.34;
        const cubeSwirl = 0.08 + cubeSat.hoverMix * 0.07 + cubeSat.castMix * 0.18;
        gravLensUniforms.uWells.value[0].set(cu, cv, rCube * cubeRScale, cubeStrength);
        gravLensUniforms.uWellMeta.value[0].set(1.09, cubeSwirl, 0, 0);
      } else {
        gravLensUniforms.uWells.value[0].set(0, 0, 0, 0);
      }

      /* Well 1: Teleport departure spatial collapse */
      if (gravLensState.depart.active) {
        gravLensState.depart.age = blinkState.active ? blinkState.phase : gravLensState.depart.age + dt;
        const p = gravLensState.depart.age / gravLensState.depart.duration;
        if (p >= 1) {
          gravLensState.depart.active = false;
          gravLensUniforms.uWells.value[1].set(0, 0, 0, 0);
        } else {
          projectLens(foldCenter.set(gravLensState.depart.x, gravLensState.depart.y, gravLensState.depart.z));
          const env = Math.sin(p * Math.PI);
          gravLensUniforms.uWells.value[1].set(
            foldCenter.x,
            foldCenter.y,
            foldCenter.z * THREE.MathUtils.lerp(1.35, 0.24, p),
            0.07 * env
          );
          gravLensUniforms.uWellMeta.value[1].set(1.82, -0.034 * env, 0, p);
        }
      } else {
        gravLensUniforms.uWells.value[1].set(0, 0, 0, 0);
      }

      /* Well 2: Teleport arrival localized spatial distortion directly around Nanika */
      if (gravLensState.arrive.active) {
        gravLensState.arrive.age = blinkState.active ? blinkState.phase - DEPART_TIME : gravLensState.arrive.age + dt;
        const p = gravLensState.arrive.age / gravLensState.arrive.duration;
        if (p >= 1) {
          gravLensState.arrive.active = false;
          gravLensUniforms.uWells.value[2].set(0, 0, 0, 0);
        } else {
          projectLens(foldCenter.set(mascotState.x, mascotState.y + 0.15, mascotState.z));
          const fadeOut = 1 - THREE.MathUtils.smoothstep(p, 0.72, 1.0);
          const decay = Math.exp(-p * 3.8) * fadeOut;
          const osc = 0.68 + 0.32 * Math.cos(p * Math.PI * 3.5);
          // Start the refractive shell beyond the avatar silhouette.
          const rE = foldCenter.z * (1.62 + 0.62 * (1 - Math.pow(1 - p, 2.4)));
          gravLensUniforms.uWells.value[2].set(
            foldCenter.x,
            foldCenter.y,
            rE,
            0.21 * decay * osc
          );
          gravLensUniforms.uWellMeta.value[2].set(2.84, 0.09 * decay * Math.sin(p * Math.PI * 2.5), 0, p);
        }
      } else {
        gravLensUniforms.uWells.value[2].set(0, 0, 0, 0);
      }

      if (jceState.mode === "slicing") {
        flushJcePendingCuts(viewAspect);
        for (let i = 0; i < JCE_FRESH_SLOTS; i++) {
          const fc = jceState.freshCuts[i];
          if (!fc.active) {
            jceFreshUniformMeta[i].z = 0;
            continue;
          }
          fc.age += dt;
          if (fc.age >= 0.35) {
            fc.active = false;
            jceFreshUniformMeta[i].z = 0;
          } else {
            jceFreshUniformCuts[i].set(fc.u, fc.v, fc.angle, fc.age);
            jceFreshUniformMeta[i].set(fc.halfLen, fc.colorMix, 1, 0);
          }
        }
        jceSliceUniforms.uFlash.value = 0;
        jceBladeGlintMesh.visible = false;
      } else if (jceState.mode === "freeze" || jceState.mode === "drop") {
        jceState.releaseAge += dt;
        const freezeDur = 0.18;
        if (jceState.mode === "freeze" && jceState.releaseAge >= freezeDur) {
          jceState.mode = "drop";
        }
        if (jceState.mode === "freeze") {
          combatFxState.shakeAmp = 0;
          jceBladeGlintMesh.visible = true;
          jceBladeGlintMesh.position.set(jceState.glintNdcX, jceState.glintNdcY, -0.1);
          const freezeP = THREE.MathUtils.clamp(jceState.releaseAge / freezeDur, 0, 1);
          const glintP = THREE.MathUtils.clamp(freezeP / 0.64, 0, 1);
          const gFade = freezeP < 0.64 ? Math.pow(1 - Math.max(0, (glintP - 0.18) / 0.82), 1.45) : 0;
          jceBladeGlintMat.uniforms.uStrength.value = gFade * 1.4;
          jceBladeGlintMat.uniforms.uProgress.value = glintP;
        } else {
          jceBladeGlintMesh.visible = false;
          const dropElapsed = jceState.releaseAge - freezeDur;
          rebuildDropGeometry(viewAspect, dropElapsed);
          if (jceDropGeo.drawRange.count === 0) {
            jceState.mode = "idle";
            jceState.shards.length = 0;
            clearJceField();
          }
        }
      } else {
        jceBladeGlintMesh.visible = false;
      }
    } else if (jceState.mode !== "idle") {
      jceState.mode = "idle";
      jceBladeGlintMesh.visible = false;
      jceDropGeo.setDrawRange(0, 0);
    }

    if (!postReady && !isReduced) warmUpPostShaders();
    if (isReduced) {
      renderer.setRenderTarget(null);
      renderer.render(scene, camera);
    } else if (jceState.mode === "slicing") {
      renderer.setRenderTarget(null);
      renderer.render(scene, camera);
      renderer.copyFramebufferToTexture(screenTex);
      renderer.render(jceSliceScene, postCamera);
    } else if (jceState.mode === "freeze") {
      if (jceState.needsFreezeCopy) {
        jceState.needsFreezeCopy = false;
        flushJcePendingCuts(viewAspect);
        for (let i = 0; i < JCE_FRESH_SLOTS; i++) jceFreshUniformMeta[i].z = 0;
        jceSliceUniforms.uFlash.value = -0.18;
        renderer.setRenderTarget(null);
        renderer.render(scene, camera);
        renderer.copyFramebufferToTexture(screenTex);
        renderer.render(jceSliceScene, postCamera);
        renderer.copyFramebufferToTexture(jceFreezeTex);
        buildReleaseDropShards(viewAspect);
        jceSliceUniforms.uFlash.value = 0;
      }
      renderer.setRenderTarget(null);
      renderer.render(jceFreezeScene, postCamera);
    } else if (jceState.mode === "drop") {
      renderer.setRenderTarget(null);
      renderer.render(scene, camera);
      renderer.copyFramebufferToTexture(screenTex);
      renderer.render(gravLensScene, postCamera);
      renderer.autoClear = false;
      renderer.clearDepth();
      renderer.render(jceDropScene, jcePerspCamera);
      renderer.autoClear = true;
    } else {
      renderer.setRenderTarget(null);
      renderer.render(scene, camera);
      renderer.copyFramebufferToTexture(screenTex);
      renderer.render(gravLensScene, postCamera);
    }
    if (satCardFace.visible) {
      renderer.autoClear = false;
      renderer.render(cardScene, postCamera);
      renderer.autoClear = true;
    }
    hasRenderedOnce = true;
  }
  stepFn = step;

  function tick(now) {
    rafId = requestAnimationFrame(tick);
    const dt = THREE.MathUtils.clamp((now - lastTs) / 1000, 0, 0.06);
    lastTs = now;
    step(dt);
  }

  function syncLoop() {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    if (singleRenderRaf) {
      cancelAnimationFrame(singleRenderRaf);
      singleRenderRaf = 0;
    }
    clearTimeout(deadlineTimer);
    if (contextLost || document.hidden || !focused) {
      ost.sync(mascotState.time, false, 0);
      return;
    }
    if (reducedMotion.matches) {
      ost.sync(mascotState.time, false, 0);
      step(0.016);
      return;
    }
    lastTs = performance.now();
    rafId = requestAnimationFrame(tick);
  }

  refreshHudFn = refreshAllHud;
  bakeStudioEnv();
  updateResponsiveLayout();
  refreshAllHud();
  hudReady = true;
  step(0.016);
  syncLoop();

  window.addEventListener("resize", () => {
    updateResponsiveLayout();
    requestRender();
  });
  document.addEventListener("visibilitychange", syncLoop);
  reducedMotion.addEventListener("change", () => {
    if (reducedMotion.matches) {
      gravLensState.arrive.active = false;
      gravLensState.depart.active = false;
      blinkState.active = false;
      jceState.mode = "idle";
      jceState.pendingCuts.length = 0;
      jceState.shards.length = 0;
      jceBladeGlintMesh.visible = false;
      jceDropGeo.setDrawRange(0, 0);
      combatFxState.lightIntensity = combatFxState.shakeAmp = 0;
      for (const sat of satellites) sat.returning = false;
      for (const fx of propFx) releaseFxEntry(fx);
      propFx.length = 0;
      for (const { sp } of burstParticles) {
        scene.remove(sp);
        sp.material.dispose();
      }
      burstParticles.length = 0;
      for (const { ring, mat } of shockwaves) {
        scene.remove(ring);
        mat.dispose();
      }
      shockwaves.length = 0;
    }
    syncLoop();
  });

  /* Live GitHub Releases Hydration */
  hydrateLatestRelease(refreshAllHud);
}

initUniverse();
