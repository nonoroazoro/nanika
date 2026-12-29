import * as THREE from "three";
import { cutProfile, horizons } from "./horizons.js";
import { createFlight } from "./flight.js";

const DEPARTURE_DELAY = 8;
const TRACK_START = 2; // The baked paths include two seconds of pre-roll.
const BEAM_GOLD = "vec3(1., 0.62, 0.28)";
// Keep ignition and impact fixed while tuning the opening and subsequent flight.
const IMPACT = 8.51;
const FIRE = IMPACT - 0.095;
const DETACH = FIRE - 0.265;
const GATHER = DETACH - 0.34;
const IGNITION = GATHER - 0.54;
const OPEN_DURATION = 0.8;
const TIME_SAVED = IMPACT + OPEN_DURATION - 6;
const NOZZLE = 0.93;
const RELEASE = 1.045;
const { smoothstep, lerp } = THREE.MathUtils;

const ASSEMBLY = 3;
const TRACK_END = 22 * 0.36 - TRACK_START; // Last clamped spline span.
const CRUISE_START = IGNITION - TIME_SAVED;
const RAMP = CRUISE_START - ASSEMBLY;

function _orbitTime(age) {
  const u = Math.min(age / ASSEMBLY, 1);
  return age + (TRACK_END - ASSEMBLY) * u * u * (1.85 - 0.85 * u);
}

function _spin(s) {
  return 0.045 * s ** 2 + 0.00026 * s ** 5;
}

function _sweep(s) {
  return 2 * Math.PI * smoothstep(s, 0, 6.6);
}

// Match the incoming angular velocities, then integrate a smooth rise
// to the established cruise rates (rad/s) exactly as the bead ignites.
const BEFORE_END = _orbitTime(ASSEMBLY - 0.001);
const SPIN_START = (_spin(TRACK_END) - _spin(BEFORE_END)) * 1000;
const SWEEP_START = (_sweep(TRACK_END) - _sweep(BEFORE_END)) * 1000;
const SPIN_RATE = 5.428;
const SWEEP_RATE = 2.129;

/**
 * Two banks of articulated alloy plates split along a luminous fault.
 * @param time Shared scene clock, in seconds.
 */
export function createRift(time) {
  // Public cue times use the scene clock. The rings and the flash share
  // one launch interval, even when the opening duration changes mid-scene.
  const motion = {
    duration: OPEN_DURATION, easing: 1.75, lead: 0.42, acceleration: 0.48,
    depth: 0.35, shift: 1, gap: 1.4, hullScale: 1,
    get exit() { return NOZZLE + this.gap / this.hullScale; },
    impact: DEPARTURE_DELAY + IMPACT - TIME_SAVED,
    get launch() { return this.impact + this.duration; },
    get clear() { return this.launch + this.acceleration; },
    get end() { return this.clear + 2.02; }
  };
  const root = new THREE.Group();
  const fault = new THREE.Group();
  fault.rotation.z = -0.46;
  fault.scale.z = 0.48;
  root.add(fault);

  // The banks have separate rhythms and silhouettes. The lower left shelf
  // frames the opening shot, so keep its anchors and restrict its excursions.
  const plates = [];
  const left = [0.11, 0.26, 0.23, 0.4, 0.62, 0.44, 0.52, 0.32, 0.75, 0.19, 0.54, 0.85, 0.69, 0.28, 0.41, 0.16, 0.09];
  const right = [0.21, 0.51, 0.36, 0.84, 0.68, 0.24, 0.39, 0.15, 0.62, 0.47, 0.26, 0.54, 0.7, 0.29, 0.18];
  const heights = [-0.74, -0.65, -0.57, -0.41, -0.31, -0.15, -0.04, 0.035, 0.14, 0.265, 0.36, 0.56, 0.63, 0.75, 0.85];
  for (const side of [-1, 1]) {
    const lengths = side < 0 ? left : right;
    lengths.forEach((length, i) => {
      const phase = i * 1.77 + side * 0.94;
      const shelf = side < 0 && i < 7;
      const y = side > 0 ? heights[i] : shelf ? (i - 8.5) * 0.096 : (i - 8.5) * 0.096 + 0.016 * Math.sin(phase * 2.4);
      const gap = shelf ? 0.056 + 0.034 * Math.sin(phase) : 0.059 + 0.076 * (1 + Math.cos(phase * 2.8));
      const depth = 0.17 + 0.095 * Math.cos(phase);
      const h = shelf ? 0.075 + 0.012 * Math.cos(phase * 2) : 0.055 + 0.019 * Math.cos(phase);
      plates.push({ side, phase, y, gap, length, depth, h, range: shelf ? 0.18 : 1 });
    });
  }
  // Drifting fragments have independent pivots, not copies of the adjacent plates.
  for (const [side, y, gap, length, h] of [
    [-1, -0.02, 0.94, 0.17, 0.052],
    [-1, 0.03, 1.02, 0.045, 0.016], [-1, 0.57, 0.62, 0.10, 0.025],
    [1, -0.24, 0.67, 0.055, 0.022], [1, 0.43, 0.56, 0.24, 0.032],
    [1, 0.82, 0.31, 0.062, 0.019]
  ]) {
    plates.push({ side, phase: y * 62, y, gap, length, h, depth: 0.105, range: 1.35 });
  }

  const flight = createFlight(plates);
  // Separately extruded decks give the gaps real parallax at grazing angles.
  const decks = [
    // Offset, thickness, footprint, material.
    [0, 0.94, 0.92, 0],
    [0.41, 0.18, 1, 1],
    [0.03, 0.51, 0.985, 2],
    [-0.38, 0.22, 1, 1],
    [-0.248, 0.027, 0.998, 3]
  ];
  const casings = plates.map(_makeCasings);
  const count = casings.reduce((sum, panels) => sum + decks.length + panels.length, 0);
  // A slot owns one entire pass, including the fading tail. Both banks and
  // all the detached pieces share this limit, regardless of camera position.
  const scans = Array.from({ length: 3 }, (_, i) => ({
    beam: new THREE.Vector3(-1, 0, 0),
    start: 0.6 + i * 0.45 + Math.random() * 0.7,
    duration: 0
  }));
  const pending = [];
  function updateScans(seconds) {
    for (const scan of scans) {
      if (seconds < scan.start) continue;
      const beam = scan.beam;
      if (beam.x < 0) {
        // Draw without replacement so even the smallest fragments get a turn.
        if (!pending.length) {
          for (let i = 0; i < plates.length; i++) {
            if (!scans.some(other => other.beam.x === i)) pending.push(i);
          }
        }
        const pick = Math.floor(Math.random() * pending.length);
        const id = pending[pick];
        pending[pick] = pending[pending.length - 1];
        pending.pop();
        beam.set(id, 0, Math.random() < 0.5 ? -1 : 1);
        scan.start = seconds;
        scan.duration = (0.29 + 0.52 * Math.sqrt(plates[id].length)) * (0.78 + 0.28 * Math.random());
      }
      beam.y = (seconds - scan.start) / scan.duration - 0.05;
      if (beam.y > 1.28) {
        beam.x = -1;
        scan.start = seconds + 0.32 + 1.55 * Math.random();
      }
    }
  }
  const geo = new THREE.BoxGeometry();
  // The number of casings now varies. Keep the parent ID explicit so each
  // scan still travels uninterrupted across all the surfaces of one plate.
  const owners = new Float32Array(count);
  geo.setAttribute("aOwner", new THREE.InstancedBufferAttribute(owners, 1));
  const panelData = new Float32Array(count * 4);
  geo.setAttribute("aPanel", new THREE.InstancedBufferAttribute(panelData, 4));
  const pivots = new Float32Array(count * 3);
  geo.setAttribute("aPivot", new THREE.InstancedBufferAttribute(pivots, 3));
  // Shared by the hull, optical effects and screen refraction, in order:
  // drive charge, core compression, axial jump, expanding aftershock.
  const warp = new THREE.Vector4();
  const uniforms = {
    uTime: time, uSeed: { value: new THREE.Vector4() }, uThrust: { value: flight.thrust }, uOpacity: { value: 0 }, uWide: { value: 0 },
    uFrames: { value: flight.frames }, uSpin: { value: 0 }, uWarp: { value: warp },
    uCut: { value: new THREE.Vector4(0, 0, 0, -1) }, uShear: { value: new THREE.Vector4() }, uContact: { value: 0 },
    uDrop: { value: new THREE.Vector3() }, uWake: { value: flight.wake },
    uAperture: { value: new THREE.Vector4() }, uProfile: { value: new THREE.Vector3() },
    uTaper: { value: 0.48 }, uRim: { value: 0.58 },
    uTear: { value: 0.8 }, uInstability: { value: 1 }, uDefocus: { value: 0.85 },
    uHull: { value: _makeHullTexture() },
    uScans: { value: scans.map(scan => scan.beam) }
  };
  const hull = new THREE.ShaderMaterial({
    transparent: true,
    uniforms,
    vertexShader: `
      uniform mat4 uFrames[${plates.length}];
      uniform float uWide;
      uniform vec4 uWarp;
      uniform vec4 uCut, uShear;
      varying float vDistance;
      uniform vec3 uScans[${scans.length}];
      attribute float aOwner;
      attribute vec4 aPanel;
      attribute vec3 aPivot;
      float scanOffset(float along) {
        for (int i = 0; i < ${scans.length}; ++i) {
          vec3 beam = uScans[i];
          if (beam.x == aOwner) return beam.y - (beam.z > 0. ? along : 1. - along);
        }
        return -2.;
      }
      varying vec4 vPanel;
      varying vec4 vRail;
      varying vec3 vLamp;
      varying vec2 vTile;
      varying vec3 vToAxis;
      varying vec3 vSurface;
      varying vec3 vView;
      varying vec3 vN;
      void main() {
        vec4 p = instanceMatrix * vec4(position, 1.);
        float side = sign(aPivot.x);
        float phase = aPanel.x;
        // A shared coordinate along the actual pillar keeps the sweep aligned
        // across the recessed strip, armour and individually extruded ribs.
        vec3 fromHinge = p.xyz - aPivot;
        float along = side * dot(fromHinge, normalize(instanceMatrix[0].xyz)) / aPanel.z;
        float height = dot(fromHinge, normalize(instanceMatrix[1].xyz)) / aPanel.w;
        float charge = uWarp.x;
        vRail = vec4(along, height, scanOffset(along), fract(phase * 2.49));
        // Keep individual brightness and a trace of each tint at a distance.
        // The banks read as one silver-blue structure around the warm axis.
        float luma = dot(instanceColor, vec3(0.21, 0.72, 0.07));
        vec3 silver = vec3(0.88, 1.02, 1.17) * luma;
        vLamp = mix(instanceColor, silver, 0.64 * smoothstep(0.08, 0.95, uWide));
        vec3 mineral = mix(vec3(0.26, 0.67, 1.), vec3(1., 0.62, 0.26), smoothstep(0.61, 0.99, vRail.w));
        vLamp = mix(vLamp, mineral, charge * 0.69);
        // Offset every face independently, even on adjacent blocks of equal size.
        float tile = float(gl_InstanceID) + dot(normal, vec3(0.13, 0.34, 0.46));
        vTile = fract(tile * vec2(0.75487767, 0.56984029));
        if (aPanel.y == 3.) {
          // Keep the recessed filament visible as it shrinks below one pixel.
          p.xyz += instanceMatrix[1].xyz * position.y * (0.66 * uWide + 2.4 * charge);
        }
        vec3 dim = vec3(length(instanceMatrix[0].xyz), length(instanceMatrix[1].xyz), length(instanceMatrix[2].xyz));
        vec3 local = (position * vec3(side, 1., 1.) + 0.5) * dim;
        vPanel = vec4(abs(normal.x) > 0.5 ? local.zy : abs(normal.y) > 0.5 ? local.xz : local.xy, phase, aPanel.y);
        vSurface = vec3(abs(normal.x) > 0.5 ? dim.zy : abs(normal.y) > 0.5 ? dim.xz : dim.xy, normal.z);
        mat4 pose = uFrames[int(aOwner)];
        vec3 depth = vec3(1., 1., 0.48);
        p.xyz = (pose * vec4((p.xyz - aPivot) * depth, 1.)).xyz / depth;
        vec3 n = mat3(pose) * (normalize(mat3(instanceMatrix) * normal) / depth) * depth;
        // The inverse transpose of the final axial stretch corrects normals.
        vec3 axial = vec3(pose[0].y, pose[1].y, pose[2].y);
        n.y /= dot(axial, axial);
        vN = normalize(normalMatrix * n);
        // Measure the animated surface against the shared axis, including the
        // compressed depth of the banks. Keep distance in fault-width units.
        vToAxis = -(mat3(modelViewMatrix) * vec3(p.x, 0., p.z)) / length(modelViewMatrix[0].xyz);
        vec4 mv = modelViewMatrix * p;
        vView = -mv.xyz;
        mv.xy += uShear.zw * dot(uShear.xy, p.xz);
        vDistance = dot(uCut, mv);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform float uOpacity;
      uniform vec4 uWarp;
      uniform float uSpin;
      uniform float uWide;
      uniform float uTime;
      uniform sampler2D uHull;
      varying float vDistance;
      varying vec4 vPanel;
      varying vec4 vRail;
      varying vec3 vLamp;
      varying vec2 vTile;
      varying vec3 vToAxis;
      varying vec3 vSurface;
      varying vec3 vView;
      varying vec3 vN;
      // Route a trace from the seam to a contact, in physical panel units
      // so the chamfer stays square on unequal rectangles.
      float contact(vec2 p, float width, float pixel) {
        float offset = 0.002 + 0.003 * vRail.w;
        vec2 end = vec2(min(0.048, width * (0.32 + 0.41 * vTile.x)), offset + 0.003);
        float rise = clamp(p.x - end.x * (0.18 + 0.42 * vTile.y), 0., 0.003);
        float line = abs(p.y - offset - rise);
        float wire = 1. - smoothstep(0., pixel + 0.00026, line);
        wire *= 1. - smoothstep(-pixel, pixel, p.x - end.x + 0.00155);
        if (vTile.y < 0.65) {
          vec2 bars = abs(p - end);
          float slot = max(abs(bars.x - 0.00077) - 0.00022, bars.y - 0.0012);
          return 0.44 * wire + 0.84 * (1. - smoothstep(-pixel, pixel, slot));
        }
        float diamond = dot(abs(p - end), vec2(1.));
        float ring = 1. - smoothstep(0., pixel + 0.00035, abs(diamond - 0.00155));
        float pad = 1. - smoothstep(0.00024, pixel + 0.00052, diamond);
        return 0.44 * wire + 0.65 * ring + pad;
      }
      void main() {
        float phase = vPanel.z;
        float deck = vPanel.w;
        float seed = vRail.w;
        // Even the longest plate (0.85) samples less than one horizontal
        // repeat. Fine, non-emissive engraving lives at a separate scale.
        vec2 uv = vPanel.xy * mix(vec2(0.87, 8.5), vec2(1.15, 12.5), seed) + vTile;
        vec3 plate = texture2D(uHull, uv).rgb;
        float micro = texture2D(uHull, vPanel.xy * vec2(5.6, 22.4) + vTile.yx).r;
        vec2 face = vPanel.xy / vSurface.xy;
        vec2 margin = min(vPanel.xy, vSurface.xy - vPanel.xy);
        float edge = min(margin.x, margin.y);
        float pixel = max(fwidth(edge), 0.00005);
        float rim = 1.0 - smoothstep(0.0, 0.00065 + pixel, edge);

        // Keep the sky reflections broad and faint as the plates turn.
        vec3 n = normalize(vN);
        vec3 eye = normalize(vView);
        vec3 ray = (vec4(reflect(-eye, n), 0.0) * viewMatrix).xyz;
        float grazing = 1.0 - clamp(dot(n, eye), 0.0, 1.0);
        float fresnel = grazing * grazing * grazing;
        float bow = (face.y - 0.5) * 0.21 + (plate.r - 0.32) * 0.042;
        float sky = dot(ray, vec3(-0.38, 0.87, 0.31)) + bow;
        float arc = dot(ray, vec3(0.72, 0.39, -0.57)) - bow * 0.48;
        float band = abs(abs(sky) - 0.42);
        float ribbon = abs(arc + 0.22);
        float glint = 1.0 - smoothstep(0.0, 0.095, band);
        float sheen = 1.0 - smoothstep(0.0, 0.28, band);
        float pulse = 0.66 + 0.34 * cos(phase + uTime * (0.48 + 0.24 * sin(phase)));
        vec3 amber = vec3(1.0, 0.59, 0.22);
        vec3 ice = vec3(0.44, 0.79, 1.0);
        vec3 film = mix(vec3(0.54, 0.46, 1.0), vec3(0.33, 0.91, 1.0),
          0.5 + 0.5 * sin(7.5 * grazing + 4.0 * arc + 0.45 * sin(phase)));
        float alloy = deck < 0.5 ? 0.32 : deck < 1.5 ? 1.0 : deck > 3.5 ? 0.78 : 0.58;
        float finish = 0.78 + 0.39 * plate.r + 0.25 * micro;
        vec3 col = vec3(0.032, 0.046, 0.10) + alloy * vec3(0.09, 0.14, 0.21) * (0.72 + 0.46 * abs(sky));
        col += film * (0.075 * sheen + 0.10 * fresnel + 0.06 * (1.0 - smoothstep(0.0, 0.16, ribbon))) * alloy;
        col += vec3(0.78, 0.91, 1.0) * (0.065 * glint + 0.05 * (1.0 - smoothstep(0.0, 0.075, ribbon))) * alloy;
        col *= finish;
        col += (ice + film) * rim * (0.045 + 0.055 * sheen) * alloy;
        vec3 primary = mix(vLamp, vec3(1., 0.90, 0.72), 0.24 + 0.22 * seed);
        vec3 secondary = mix(vLamp, vec3(0.40, 0.73, 1.), 0.32 + 0.25 * seed);
        // Let the markings disappear into the bevels, including on cut panels.
        float closeUp = 1. - smoothstep(0.02, 0.73, uWide);
        float markings = smoothstep(0., 0.002 + pixel, edge) * closeUp;
        vec3 indicators = mix(primary, vec3(1., 0.67, 0.32), 0.42) * plate.g * (0.68 + 0.30 * pulse);
        vec3 trace = mix(secondary, vec3(0.32, 0.91, 1.), 0.50);
        col += (indicators + trace * plate.b) * markings;
        float along = vRail.x;
        float dy = abs(vRail.y + 0.25);
        float dx = vRail.z;
        // Once a drive engages it runs its own repeating inward sweep.
        float charge = uWarp.x;
        float drive = smoothstep(0.02 + 0.50 * seed, 0.22 + 0.50 * seed, charge);
        float surge = fract(uSpin * 0.21 + phase * 0.71) * 1.38 - 0.12;
        if (drive > 0.) dx = surge - (1. - along);
        float footprint = clamp(fwidth(along), 0.001, 0.06);
        float head = 1. - smoothstep(0., 0.009 + footprint, abs(dx));
        float wake = exp(-abs(dx) * (dx > 0. ? 19. : 97.));
        vec3 signal = (mix(vLamp, vec3(1.), 0.72) * head + vLamp * wake) * (drive > 0. ? 3. * drive : 1.);
        col += (signal * (0.68 + 0.32 * uWide) + vLamp * (0.045 + 0.13 * uWide)) * exp(-14. * dy);
        vec2 panelPixel = fwidth(vPanel.xy);
        if (closeUp > 0. && deck > 3.5 && vSurface.z > 0.5 && vSurface.x > 0.026 && vSurface.y > 0.014 && vTile.y > 0.41) {
          vec2 p = mix(vPanel.xy, vSurface.xy - vPanel.xy, step(vec2(0.5), vTile));
          float span = max(panelPixel.x, panelPixel.y);
          float detail = 1. - smoothstep(0.00055, 0.0017, span);
          col += trace * contact(p, vSurface.x, span) * detail * closeUp * (0.76 + wake);
        }
        if (deck > 2.5 && deck < 3.5) {
          // The gaps close from both ends of each cell, at slightly different
          // distances. Use the actual camera position so reversing zoom retraces it.
          float join = smoothstep(0.035 + seed * 0.14, 0.88 + seed * 0.1, max(uWide, uWarp.x));
          float cell = vPanel.x * mix(22., 47., seed) + phase;
          float aa = max(fwidth(cell), 0.014);
          float groupSize = 2. + floor(seed * 4.);
          float divider = 1. - step(1., mod(floor(cell), groupSize));
          float halfGap = (0.085 + 0.075 * seed + 0.105 * divider) * (1. - join);
          float lit = smoothstep(halfGap - aa, halfGap + aa, abs(fract(cell) - 0.5));
          float bank = mix(lit, 1., join * join);
          float accent = 1. - step(1., mod(floor(cell + 0.5), groupSize));
          float filament = 1. - smoothstep(0.0, 0.012, dy);
          vec3 pearl = mix(primary, secondary, smoothstep(0., 1., along));
          vec3 lamp = mix(vLamp, pearl, join * (0.23 + 0.31 * seed));
          lamp = mix(lamp, vec3(1.), 0.17 * accent * (1. - join) + 0.09 * filament);
          col = lamp * (0.085 + bank * (0.39 + 0.25 * pulse + 0.14 * accent * (1. - join) + 0.16 * join + 0.14 * filament));
          col += signal * 1.35;
        }

        // A pair of tapered optical seams is sealed below the rear face.
        // Its reflected color shifts independently of the light in the slit.
        if (deck > 1.5 && deck < 2.5 && vSurface.z < -0.5) {
          float taper = 4.0 * face.x * (1.0 - face.x);
          float center = 0.5 + 0.12 * taper * sin(phase + 4.0 * face.x);
          float slit = abs(face.y - center) - 0.22 * taper;
          float aa = max(fwidth(slit), 0.008);
          float bevel = 1.0 - smoothstep(0.0, 0.026 + aa, abs(slit));
          float caustic = 0.5 + 0.5 * cos(10.0 * face.x + phase - uTime * 0.65);
          col *= 0.40 + 0.60 * smoothstep(-aa, aa, slit);
          col += mix(film, vec3(0.87, 0.98, 1.0), caustic) * bevel * (0.10 + 0.16 * caustic) * taper;
        }
        // Soft bounce on grazing surfaces, direct light on the inward faces.
        float distanceToAxis = length(vToAxis);
        float incidence = max(0., dot(n, vToAxis) / max(distanceToAxis, 0.012));
        float hot = (0.53 + 1.65 * incidence) * exp(-6.1 * distanceToAxis);
        if (deck > 3.5) hot *= 0.24;
        col += amber * hot * (0.40 + 0.34 * pulse);
        vec3 ion = mix(vLamp, ice, 0.19);
        float heat = charge * (0.53 + 0.47 * pulse);
        col += heat * ion * (0.14 * rim + 0.25 * signal + 0.54 * exp(-8. * dy));
        col += heat * (ion * 0.38 * incidence + amber * 0.12) * exp(-3. * distanceToAxis);
        // Uneven mineral seams carry the last pulse along each broad face.
        // Leave unlit stone between them even at peak compression.
        if (deck > 0.5 && deck < 1.5 && charge > 0.) {
          float split = phase + along * (5. + 9. * seed);
          float seam = face.y - (0.23 + 0.54 * seed) - 0.11 * abs(sin(split)) - 0.028 * sin(4.7 * split);
          float fork = seam + (along - 0.46) * (0.42 + seed) + 0.019 * sin(8. * split);
          float d = min(abs(seam), abs(fork) + 0.01);
          float width = max(fwidth(d), 0.012);
          float vein = exp(-d / width) * min(1., 0.028 / width) + 0.25 * exp(-14. * d);
          float flow = 0.52 + 0.48 * sin(split + uSpin * 0.49);
          col += ion * vein * (flow + wake + 0.7 * uWarp.y) * heat * smoothstep(0.4, 0.45, abs(vRail.y));
        }
        float crest = exp(-11. * abs(along - 1. + uWarp.y + 0.18 * sin(phase)));
        col += uWarp.y * (0.34 * rim + 0.47 * crest + 0.2 * incidence) * ion;
        // Roll off overbright faces without bleaching their individual tint.
        float peak = max(col.r, max(col.g, col.b));
        col /= 1. + charge * max(0., peak - 0.66) * 0.93;
        // Preserve the solid right up to the plane. The contact strip is
        // attached to the actual intersection, even on a skipped frame.
        float px = max(fwidth(vDistance), 0.001);
        if (vDistance >= 0.) discard;
        float contactLight = exp(vDistance / px) + 0.33 * exp(39. * vDistance);
        col += (ion + vec3(0.86, 0.6, 0.24)) * contactLight;
        gl_FragColor = vec4(col, uOpacity);
      }
    `
  });
  const stack = new THREE.InstancedMesh(geo, hull, count);
  // Sample a continuous range of pearl tints, from sea glass to champagne.
  const lamps = [
    [0.49, 0.93, 0.83], [0.57, 0.84, 0.98], [0.69, 0.73, 1.00],
    [0.86, 0.72, 0.96], [1.00, 0.74, 0.76], [1.00, 0.87, 0.63]
  ].map(rgb => new THREE.Color().fromArray(rgb));
  const lamp = new THREE.Color();
  const part = new THREE.Object3D();
  const deck = new THREE.Matrix4();
  let slot = 0;
  plates.forEach(({ side, phase, y, gap, length, depth, h }, index) => {
    part.position.set(side * (gap + length / 2), y, 0.08 * Math.sin(phase));
    part.rotation.set(0.24, side * 0.28, 0.024 * Math.sin(phase));
    part.updateMatrix();
    const pivot = new THREE.Vector3(-side * length / 2, 0, 0).applyMatrix4(part.matrix);
    const hue = ((index * 0.618034 + 0.09) % 1) * (lamps.length - 1);
    const band = Math.floor(hue);
    lamp.lerpColors(lamps[band], lamps[band + 1], hue - band).multiplyScalar(0.93 + 0.08 * Math.cos(phase * 2.5));
    function addPanel(x, y, z, width, height, thickness, material) {
      deck.makeScale(width, height, thickness);
      deck.setPosition(x, y, z).premultiply(part.matrix);
      stack.setMatrixAt(slot, deck);
      stack.setColorAt(slot, lamp);
      owners[slot] = index;
      pivot.toArray(pivots, slot * 3);
      panelData.set([phase, material, length, h], slot * 4);
      slot++;
    }
    for (const [offset, thickness, footprint, material] of decks) {
      addPanel(0, offset * h, 0, length * footprint, h * thickness, depth * footprint, material);
    }
    for (const panel of casings[index]) {
      addPanel(panel.x, panel.y, depth * 0.49 + panel.relief / 2, panel.w, panel.h, panel.relief, 4);
    }
  });
  stack.renderOrder = -2;
  stack.frustumCulled = false;
  fault.add(stack);

  // Keep the white filament inside a translucent gold shell. The projected
  // radius of the cylinder supplies the cross-section from either bank.
  const plasma = new THREE.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    uniforms,
    vertexShader: `
      uniform vec4 uCut;
      uniform vec2 uThrust;
      varying float vDistance;
      varying vec2 vCore;
      void main() {
        float y = position.y * uThrust.y + uThrust.x;
        vec4 mv = modelViewMatrix * vec4(position.x, y, position.z, 1.);
        vec3 axis = normalize(modelViewMatrix[1].xyz);
        vec3 across = cross(axis, -modelViewMatrix[3].xyz);
        across /= max(length(across), 0.0001);
        vec3 radius = mat3(modelViewMatrix) * vec3(position.x, 0., position.z);
        vCore = vec2(dot(radius, across) / length(modelViewMatrix[0].xyz), position.y);
        vDistance = dot(uCut, mv);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying float vDistance;
      varying vec2 vCore;
      uniform float uTime;
      uniform float uOpacity;
      uniform vec4 uWarp, uSeed;
      void main() {
        float y = vCore.y;
        float x = abs(vCore.x) / (1. + 1.65 * uWarp.x + 0.75 * uWarp.y);
        float wave = 0.5 + 0.5 * sin(16. * y - 2.4 * uTime + sin(7. * y + uTime));
        float line = 1. - smoothstep(0.0008, 0.0036 + 0.0016 * wave, x);
        float current = 0.006 + 0.0024 * sin(22. * y + 2.2 * uTime + 1.25 * sin(9. * y) + sign(vCore.x));
        float glass = exp(-185. * x) + 0.38 * exp(-930. * abs(x - current));
        vec3 energy = ${BEAM_GOLD} * glass * (0.62 + 0.26 * wave);
        energy += vec3(0.86, 0.92, 1.0) * line;
        energy *= 1. - smoothstep(0.010, 0.014, x);
        float excitation = uSeed.x * (1. - 0.65 * uSeed.y);
        vec3 ion = mix(vec3(0.21, 0.76, 1.), ${BEAM_GOLD}, excitation);
        energy += uWarp.x * ion * (0.32 + line);
        if (vDistance >= 0.) discard;
        gl_FragColor = vec4(energy, uOpacity * (1. - uWarp.z) * (1. - smoothstep(0.72, 0.99, abs(y))));
      }
    `
  });
  const core = new THREE.Mesh(new THREE.CylinderGeometry(0.014, 0.014, 2, 32, 1, true), plasma);
  const corona = new THREE.Mesh(new THREE.PlaneGeometry(0.62, 2), new THREE.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    blending: THREE.AdditiveBlending,
    uniforms,
    vertexShader: `
      uniform vec4 uCut;
      uniform vec2 uThrust;
      varying float vDistance;
      varying vec2 vPoint;
      void main() {
        vPoint = position.xy;
        float y = position.y * uThrust.y + uThrust.x;
        vec4 mv = modelViewMatrix * vec4(0.0, y, 0.0, 1.0);
        vec3 axis = normalize(modelViewMatrix[1].xyz);
        // Use the same width at both ends or interpolation across the two
        // triangles pulls the glow away from the core on oblique views.
        vec3 across = cross(axis, normalize(modelViewMatrix[3].xyz));
        mv.xyz += across * position.x * length(modelViewMatrix[0].xyz);
        vDistance = dot(uCut, mv);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying float vDistance;
      uniform float uOpacity;
      uniform float uTime;
      uniform vec4 uWarp;
      uniform float uSpin;
      varying vec2 vPoint;
      void main() {
        float x = abs(vPoint.x);
        float y = vPoint.y;
        // Depth-tested folds catch the core's light even against empty sky.
        float flow = 8.5 * (y + 1.0) - 1.55 * uTime - uSpin;
        float phase = 45.0 * x - 3.2 * uTime - uSpin + 1.25 * sin(flow) + 0.6 * sin(2.1 * flow + sign(vPoint.x));
        float folds = 0.5 + 0.5 * cos(phase);
        float crest = pow(folds, 9.0);
        float ends = 1.0 - smoothstep(0.60, 1.0, abs(y));
        float envelope = smoothstep(0.012, 0.054, x) * (1.0 - smoothstep(0.09, 0.28, x));
        vec3 light = vec3(1.0, 0.43, 0.17) * exp(-18. * x) * (0.49 + 0.08 * sin(flow));
        light += vec3(1.0, 0.73, 0.42) * exp(-75. * x) * 0.34;
        light += vec3(1.0, 0.64, 0.34) * envelope * (0.05 * folds + 0.145 * crest);

        // Fine strands split from the core and rejoin it. Keep their highlights
        // intermittent and filter the edges when a strand is thinner than a pixel.
        float side = sign(vPoint.x);
        float twist = 13. * y - 1.35 * uTime + side * 2.1 + 0.75 * sin(6. * y + uTime);
        float fork = 0.5 + 0.5 * sin(twist);
        float d = x - (0.006 + 0.028 * fork * fork);
        float width = max(0.0011, fwidth(d));
        float thread = exp(-abs(d) / width) * (0.0011 / width);
        float stream = pow(0.5 + 0.5 * cos(38. * y - 5.2 * uTime + side * 1.8), 6.);
        light += vec3(1., 0.77, 0.48) * (thread + 0.19 * exp(-150. * abs(d))) * (0.34 + 0.84 * stream);
        float charge = uWarp.x;
        float front = 0.5 + 0.5 * sin(flow * 2. + sin(flow * 3.));
        float braid = abs(x - (0.01 + 0.062 * charge * front) * (1. - uWarp.y));
        vec3 ion = vec3(0.18, 0.65, 1.);
        light += charge * ion * (exp(-135. * braid) + exp(-12. * x) * (0.4 + crest));
        light += vec3(0.5, 0.79, 1.) * (0.74 + uWarp.y) * charge * exp(-35. * x);
        light *= 1. - smoothstep(0.23, 0.31, x);
        if (vDistance >= 0.) discard;
        gl_FragColor = vec4(light, ends * uOpacity * (1. - uWarp.z));
      }
    `
  }));
  core.renderOrder = corona.renderOrder = -1;
  fault.add(core, corona);
  const trails = _makeTrails(flight.rates, plates, uniforms);
  const sparks = _makeInflow(uniforms);
  const wake = _makeWake(flight.wakeAxes, uniforms);
  const flash = _makeFlash(uniforms);
  const reflection = _makeReflection(stack, plates.length, uniforms);
  fault.add(trails, sparks, reflection, wake, flash);

  // Pull the line through the flash back into fault space. It is a plane
  // through the eye, so front and rear banks meet the same pixel boundary.
  const view = new THREE.Matrix4();
  const tip = new THREE.Vector3();
  const direction = new THREE.Vector3();
  const local = new THREE.Vector4();
  const plane = new THREE.Vector4();
  const box = new THREE.Vector4();
  const skyCut = new THREE.Vector4();
  // Tip sweep, displaced stars, refracted nebula. Only stars lag closure.
  const skyPull = new THREE.Vector3();
  function updateCut(camera) {
    const cut = uniforms.uCut.value;
    cut.set(0, 0, 0, -1);
    const shear = uniforms.uShear.value.set(0, 0, 0, 0);
    reflection.visible = false;
    uniforms.uContact.value = 0;
    const aperture = uniforms.uAperture.value.setScalar(0);
    const opening = uniforms.uSeed.value.w;
    // Let displaced stars settle after the hull and aperture are gone.
    const tension = 1 - smoothstep(warp.w, 0.006, 0.125);
    if (opening <= 0 || (!stack.visible && tension <= 0)) return;
    view.multiplyMatrices(camera.matrixWorldInverse, fault.matrixWorld);
    tip.set(0, motion.exit, 0).applyMatrix4(view);
    direction.setFromMatrixColumn(view, 1);
    const onScreen = tip.z < -camera.near &&
      Math.abs(tip.x * camera.projectionMatrix.elements[0]) < -tip.z * 1.65 &&
      Math.abs(tip.y * camera.projectionMatrix.elements[5]) < -tip.z * 1.65;
    // A faster pair of tips scores the seam before the near lip peels
    // away. Both spans reach zero velocity at lock.
    const rest = 1 - opening;
    const radius = 2.48;
    const lead = radius * (1 - rest ** 3);
    const halfChord = radius * (1 - rest ** 2);
    const depth = lerp(0.038, motion.depth, smoothstep(opening, 0.045, 1));
    const offset = halfChord * (1 - depth ** 2) / (2 * depth);
    aperture.set(lead, offset, offset + halfChord * depth, halfChord);
    // Measure the impulse from the moving beam instead of running a second clock.
    const advance = flight.thrust.x + NOZZLE * (flight.thrust.y - 1);
    const draw = stack.visible ? smoothstep(advance, 0, motion.exit) : 1;
    uniforms.uProfile.value.set(uniforms.uTaper.value, opening, draw);
    if (tip.z < -camera.near) {
      direction.addScaledVector(tip, -direction.z / tip.z);
      // The wings can still be in view after the center leaves the frame.
      // Keep the sky lens in the same camera-facing frame as the aperture.
      const length = Math.hypot(direction.x, direction.y);
      if (length > 1e-5 && motion.shift > 0) {
        const unit = root.scale.x / length;
        skyCut.set(tip.x, tip.y, direction.x * unit, direction.y * unit).multiplyScalar(-1 / tip.z);
        skyPull.set(1 - smoothstep(opening, 0.55, 1), motion.shift * tension * smoothstep(opening, 0, 0.10), 0);
      }
    }
    if (!stack.visible) return;
    if (onScreen) {
      direction.z = -(direction.x * tip.x + direction.y * tip.y) / tip.z;
      cut.set(direction.x, direction.y, direction.z, 0);
      plane.copy(cut).applyMatrix4(view.transpose());
      view.transpose();
    }
    if (!onScreen || plane.y < 1e-6) {
      // The tip is outside the view or the beam projects to a single point.
      plane.set(0, 1, 0, -motion.exit);
      cut.copy(plane).applyMatrix4(view.invert().transpose());
    } else {
      cut.multiplyScalar(1 / plane.y);
      plane.multiplyScalar(1 / plane.y);
      // Looking nearly down the beam, parallax alone can put a bank past
      // the line before launch. Limit only that excess in the projected
      // image, leaving the rigid flight frames and normal views untouched.
      const tilt = Math.hypot(plane.x, plane.z / 0.48);
      if (tilt > 0.26) {
        const shift = (0.26 / tilt - 1) * smoothstep(opening, 0, 1);
        const lengthSq = cut.x * cut.x + cut.y * cut.y;
        shear.set(plane.x * shift, plane.z * shift, cut.x / lengthSq, cut.y / lengthSq);
        plane.x += shear.x;
        plane.z += shear.y;
      }
    }
    // Project the unit boxes onto the cut normal. Their exact support
    // distances drive the light without a second timer or collision response.
    let last = Infinity;
    const railHeight = 1 + 0.66 * uniforms.uWide.value + 2.4 * warp.x;
    for (let i = 0; i < count; i++) {
      if (!i || owners[i] !== owners[i - 1]) {
        view.copy(flight.frames[owners[i]]).transpose();
        local.set(plane.x, plane.y, plane.z / 0.48, plane.w).applyMatrix4(view);
        local.z *= 0.48;
        local.w -= local.x * pivots[i * 3] + local.y * pivots[i * 3 + 1] + local.z * pivots[i * 3 + 2];
      }
      stack.getMatrixAt(i, view);
      box.copy(local).applyMatrix4(view.transpose());
      if (panelData[i * 4 + 1] === 3) box.y *= railHeight;
      const center = box.w;
      const radius = 0.5 * (Math.abs(box.x) + Math.abs(box.y) + Math.abs(box.z));
      last = Math.min(last, center - radius);
    }
    uniforms.uContact.value = smoothstep(opening, 0, 0.1) * (1 - smoothstep(last, 0, 0.12));
    skyPull.z = skyPull.y * uniforms.uContact.value;
    reflection.visible = onScreen && uniforms.uContact.value > 0;
  }

  const exitPoint = new THREE.Vector2();
  const axis = new THREE.Vector4();
  const end = new THREE.Vector3();
  function projectAxis(camera) {
    skyPull.setScalar(0);
    if (!root.visible) return axis.set(0, 0, 0, 0);
    fault.updateWorldMatrix(true, false);
    updateCut(camera);
    end.set(0, -1, 0).applyMatrix4(fault.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
    if (end.z >= -camera.near) return axis.set(0, 0, 0, 0);
    end.applyMatrix4(camera.projectionMatrix);
    axis.set(end.x, end.y, 0, 0);
    end.set(0, 1, 0).applyMatrix4(fault.matrixWorld).applyMatrix4(camera.matrixWorldInverse);
    if (end.z >= -camera.near) return axis.set(0, 0, 0, 0);
    end.applyMatrix4(camera.projectionMatrix);
    axis.z = end.x;
    axis.w = end.y;
    if (warp.z > 0) {
      end.copy(flash.position).applyMatrix4(fault.matrixWorld).project(camera);
      exitPoint.set(end.x, end.y);
    }
    return axis;
  }

  let departed = false;
  function update(seconds, opacity, wide) {
    if (departed) return;
    const age = Math.max(0, seconds - DEPARTURE_DELAY);
    const orbitTime = _orbitTime(age);
    const t = age + TIME_SAVED * smoothstep(age, 0, CRUISE_START);
    // Traverse the pre-roll once. The exponent matches playback speed
    // at lift-off without reversing the shafts during the entrance.
    const poseTime = seconds - DEPARTURE_DELAY + TRACK_START;
    const trackTime = seconds < DEPARTURE_DELAY
      ? TRACK_START * (seconds / DEPARTURE_DELAY) ** (DEPARTURE_DELAY / TRACK_START)
      : TRACK_START + orbitTime;
    if (seconds >= motion.end) {
      // The jump is irreversible for this page, including across resize
      // and WebGL context restoration. Retire the atlas and all draw calls.
      departed = true;
      root.visible = false;
      root.removeFromParent();
      warp.set(0, 0, 0, 0);
      uniforms.uHull.value.dispose();
      uniforms.uHull.value = null;
      stack.dispose();
      reflection.dispose();
      for (const mesh of fault.children) {
        if (mesh !== reflection) mesh.geometry.dispose();
        mesh.material.dispose();
      }
      return;
    }
    root.visible = opacity > 0;
    const form = smoothstep(orbitTime, 0, 5.2);
    const run = THREE.MathUtils.clamp((seconds - motion.launch) / motion.acceleration, 0, 1);
    const clear = motion.clear - DEPARTURE_DELAY + TIME_SAVED;
    const charge = smoothstep(t, 2.5, clear - 0.6 * motion.acceleration);
    const pinch = smoothstep(t, IMPACT + 0.75 * motion.duration, clear - 0.54 * motion.acceleration);
    const jump = smoothstep(run, 0.56, 1);
    const echo = smoothstep(seconds, motion.clear - 0.18 * motion.acceleration, motion.end);
    warp.set(charge, pinch, jump, echo);
    stack.visible = jump < 1;
    core.visible = corona.visible = jump < 1;
    trails.visible = orbitTime > 5 && jump < 1;
    wake.visible = run > 0 && jump < 1;
    sparks.visible = charge > 0 && jump < 1;
    // Transport the light itself. Opening and impact have the same origin
    // and start instant, and no part of the cut is lit during free flight.
    const seed = uniforms.uSeed.value;
    const gather = THREE.MathUtils.clamp((t - IGNITION) / (GATHER - IGNITION), 0, 1);
    const stretch = THREE.MathUtils.clamp((t - GATHER) / (DETACH - GATHER), 0, 1);
    const outbound = THREE.MathUtils.clamp((t - FIRE) / (IMPACT - FIRE), 0, 1);
    // Ease out from impact, keeping the lead edge faster than the curved lip.
    const elapsed = THREE.MathUtils.clamp((t - IMPACT) / motion.duration, 0, 1);
    const spread = 1 - (1 - elapsed) ** motion.easing;
    // Flow through the nozzle, then arrest only the detached bead. The neck
    // recoils for 65 ms, leaving 200 ms of stillness before the impulse.
    const tipSpeed = (RELEASE - NOZZLE) / (DETACH - GATHER);
    const start = 0.24;
    const slope = tipSpeed * (GATHER - IGNITION) / (NOZZLE - start);
    const intake = gather * gather * (3 - slope + (slope - 2) * gather);
    const travel = outbound * (0.84 + 0.16 * outbound);
    seed.set(smoothstep(gather, 0, 0.78), travel, smoothstep(t, IMPACT, IMPACT + 0.12), spread);
    flash.position.y = lerp(start, NOZZLE, intake) + stretch * (RELEASE - NOZZLE) + travel * (motion.exit - RELEASE);
    // The bead starts in nozzle units and arrives in aperture units.
    flash.scale.setScalar(lerp(1, 1 / motion.hullScale, travel));
    uniforms.uDrop.value.set(stretch, smoothstep(t, DETACH, DETACH + 0.065), flash.position.y - NOZZLE);
    flash.visible = seed.x > 0;
    // Once the cut opens, approaching hulls must occlude the other sky.
    flash.renderOrder = spread > 0 && jump < 1 ? -2.5 : -0.5;
    if (charge < 0.73) updateScans(seconds);
    uniforms.uOpacity.value = opacity;
    uniforms.uWide.value = wide;
    // Integrated angle keeps all shafts and their wakes phase-locked, even
    // after a slow frame. Stop the drive once the last deck clears the tip.
    const s = Math.min(orbitTime, TRACK_END);
    const ramp = THREE.MathUtils.clamp((age - ASSEMBLY) / RAMP, 0, 1);
    // Integral of smoothstep, followed by constant angular velocity.
    const fast = RAMP * ramp ** 3 * (1 - 0.5 * ramp);
    const slow = RAMP * ramp - fast;
    const cruise = Math.max(0, Math.min(seconds, motion.clear) - DEPARTURE_DELAY - CRUISE_START);
    uniforms.uSpin.value = _spin(s) + SPIN_START * slow + SPIN_RATE * (fast + cruise);
    const sweep = _sweep(s) + SWEEP_START * slow + SWEEP_RATE * (fast + cruise);
    fault.rotation.y = Math.sin(poseTime * 0.15) * 0.072 * (1 - form);
    fault.rotation.x = lerp(0.046 * Math.cos(poseTime * 0.19), 0.64, form);
    // Scale about the nozzle so the cut, its lens and the flight gap stay
    // fixed in world space. Only the user's zoom changes the scale.
    const size = motion.hullScale;
    fault.scale.set(size, size, 0.48 * size);
    fault.position.set(0, NOZZLE * (1 - size), 0).applyQuaternion(fault.quaternion);
    if (stack.visible) flight.update(trackTime, poseTime + (orbitTime - age), uniforms.uSpin.value, form, sweep, run, motion);
  }
  return {
    root, update, projectAxis, warp, exitPoint, skyCut, skyPull, taper: uniforms.uTaper, rim: uniforms.uRim,
    aperture: uniforms.uAperture.value, profile: uniforms.uProfile.value,
    contact: uniforms.uContact,
    motion, tear: uniforms.uTear, instability: uniforms.uInstability, defocus: uniforms.uDefocus
  };
}

// A short exposure swept backwards from each shaft's long axis. Clip
// against the source, so no trace survives the last piece of the hull.
function _makeWake(axes, uniforms) {
  const geo = new THREE.InstancedBufferGeometry();
  const strip = new THREE.PlaneGeometry(1, 1);
  geo.setIndex(strip.index);
  geo.setAttribute("position", strip.attributes.position);
  geo.setAttribute("aAxis", new THREE.InstancedBufferAttribute(axes, 4));
  geo.instanceCount = axes.length / 4;
  const mesh = new THREE.Mesh(geo, new THREE.ShaderMaterial({
    uniforms,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    vertexShader: `
      uniform mat4 uFrames[${geo.instanceCount}];
      uniform vec3 uWake;
      uniform vec4 uCut, uShear;
      attribute vec4 aAxis;
      varying vec4 vWake;
      void main() {
        vec3 p = (uFrames[gl_InstanceID] * vec4(aAxis.xyz * (1. + 2. * position.x), 1.)).xyz;
        p.z /= 0.48;
        vec4 mv = modelViewMatrix * vec4(p, 1.);
        mv.xy += uShear.zw * dot(uShear.xy, p.xz);
        float speed = uWake[int(aAxis.w)];
        float age = 0.5 - position.y;
        vWake = vec4(position.x, age, speed, dot(uCut, mv));
        gl_Position = projectionMatrix * (mv - modelViewMatrix[1] * (age * speed));
      }
    `,
    fragmentShader: `
      varying vec4 vWake;
      void main() {
        if (vWake.w >= 0.) discard;
        float edge = exp(-62. * (0.5 - abs(vWake.x)));
        float fade = (1. - vWake.y) * (1. - vWake.y) * smoothstep(0., 0.17, vWake.z);
        gl_FragColor = vec4(vec3(0.54, 0.81, 1.), (0.28 + edge * 0.62) * fade);
      }
    `
  }));
  mesh.frustumCulled = false;
  mesh.renderOrder = -1;
  return mesh;
}

// One tapered strip per shaft. Its leading edge follows the outer tip in
// three dimensions, so the far half of an orbit passes behind the hull.
function _makeTrails(rates, plates, uniforms) {
  const geo = new THREE.InstancedBufferGeometry();
  const strip = new THREE.PlaneGeometry(1, 1, 48, 1);
  geo.setIndex(strip.index);
  geo.setAttribute("position", strip.attributes.position);
  const tips = new Float32Array(plates.length * 4);
  plates.forEach((plate, i) => {
    const { phase, side, length, h } = plate;
    const tip = new THREE.Vector3(rates[i] > 0 ? 0 : side * length, 0.4 * h, 0)
      .applyEuler(new THREE.Euler(0.24, side * 0.28, 0.024 * Math.sin(phase)));
    tips.set([tip.x, tip.y, tip.z * 0.48, phase], i * 4);
  });
  geo.setAttribute("aRate", new THREE.InstancedBufferAttribute(new Float32Array(rates), 1));
  geo.setAttribute("aTip", new THREE.InstancedBufferAttribute(tips, 4));
  geo.instanceCount = plates.length;
  const mesh = new THREE.Mesh(geo, new THREE.ShaderMaterial({
    uniforms,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    vertexShader: `
      uniform vec4 uWarp;
      uniform mat4 uFrames[${plates.length}];
      uniform vec4 uCut, uShear;
      attribute float aRate;
      attribute vec4 aTip;
      varying float vDistance;
      varying vec4 vTrail;
      void main() {
        float t = position.x + 0.5;
        float speed = smoothstep(0.24, 0.91, uWarp.x);
        float seed = 0.5 + 0.5 * sin(aTip.w * 5.);
        float lag = t * speed * (0.84 + 1.48 * seed);
        vec3 p = (uFrames[gl_InstanceID] * vec4(aTip.xyz, 1.)).xyz;
        float a = -lag * aRate;
        p.xz = mat2(cos(a), sin(a), -sin(a), cos(a)) * p.xz;
        p.y += t * (0.09 * seed - 0.05 - 0.12 * uWarp.z);
        // Widen in the image plane, perpendicular to the orbit's tangent.
        // A vertical strip would disappear along the near and far arcs.
        vec3 tangent = mat3(modelViewMatrix) * vec3(-p.z, 0., p.x / 0.48);
        p.z /= 0.48;
        vec4 mv = modelViewMatrix * vec4(p, 1.);
        vec2 dir = tangent.xy * mv.z - mv.xy * tangent.z;
        vec2 normal = vec2(-dir.y, dir.x) / max(length(dir), 0.0001);
        mv.xy += normal * position.y * (0.026 + 0.048 * speed) * length(modelViewMatrix[0].xyz);
        mv.xy += uShear.zw * dot(uShear.xy, p.xz);
        // Each wake fades with its own departing ring.
        vTrail = vec4(t, position.y * 2., seed, 1. - smoothstep(0.35, 0.88, p.y));
        vDistance = dot(uCut, mv);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform vec4 uWarp;
      varying float vDistance;
      varying vec4 vTrail;
      void main() {
        if (vDistance >= 0.) discard;
        float t = vTrail.x;
        float d = abs(vTrail.y);
        float core = 1.8 * exp(-10. * d) + 0.51 * exp(-23. * abs(d - 0.45));
        float strength = smoothstep(0.24, 0.91, uWarp.x) * vTrail.w * (1. - 0.32 * uWarp.y);
        vec3 color = mix(vec3(0.17, 0.52, 1.), vec3(0.63, 0.94, 1.), vTrail.z);
        color += vec3(1., 0.64, 0.27) * exp(-18. * t);
        gl_FragColor = vec4(color * (core + 0.38 * exp(-3.8 * d)), strength * (0.53 + 0.47 * vTrail.z) * (1. - t));
      }
    `
  }));
  mesh.frustumCulled = false;
  mesh.renderOrder = -1;
  return mesh;
}

// Short, tangential streaks spiral up the gaps between the tiers. Project
// both ends before widening so they stay fine even when viewed end-on.
function _makeInflow(uniforms) {
  const quad = new THREE.PlaneGeometry(1, 1);
  const geo = new THREE.InstancedBufferGeometry();
  geo.setIndex(quad.index);
  geo.setAttribute("position", quad.attributes.position);
  geo.instanceCount = 384;
  const mesh = new THREE.Mesh(geo, new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    vertexShader: `
      uniform vec4 uWarp;
      uniform float uSpin, uTime;
      uniform vec2 uThrust;
      uniform vec4 uCut;
      varying vec2 vPoint;
      varying vec3 vLight;
      varying float vDistance;
      vec3 stream(float t, float theta, float spread) {
        float radius = (0.18 + 0.68 * (1. - t) + spread) * (1. - uWarp.y * 0.94);
        float y = (-0.94 + t * 1.88) * uThrust.y + uThrust.x;
        return vec3(radius * cos(theta), y, radius * sin(theta));
      }
      void main() {
        float id = float(gl_InstanceID);
        vec3 seed = fract(id * vec3(0.618034, 0.414214, 0.732051));
        float age = fract(seed.x + (uTime * 0.19 + uSpin * 0.028) * (0.68 + seed.z));
        float direction = seed.z > 0.6 ? -1. : 1.;
        float angle = seed.y * 6.283 + uSpin * direction * (0.64 + 0.36 * seed.z);
        float stretch = (0.008 + 0.074 * uWarp.x) * (0.28 + seed.y);
        vec3 a = stream(age, angle, seed.z * 0.14);
        vec3 b = stream(age - stretch * (0.14 + uWarp.y), angle - direction * stretch, seed.z * 0.14);
        vec4 head = modelViewMatrix * vec4(a, 1.);
        vec4 tail = modelViewMatrix * vec4(b, 1.);
        vec2 delta = head.xy * tail.z - tail.xy * head.z;
        vec2 normal = vec2(-delta.y, delta.x) / max(length(delta), 0.0001);
        vec4 mv = mix(head, tail, position.x + 0.5);
        mv.xy += normal * position.y * (0.006 + 0.007 * seed.x) * length(modelViewMatrix[0].xyz);
        vDistance = dot(uCut, mv);
        gl_Position = projectionMatrix * mv;
        vPoint = vec2(position.x + 0.5, position.y * 2.);
        vLight = mix(vec3(0.39, 0.81, 1.), vec3(1., 0.68, 0.31), step(0.72, seed.x));
        vLight *= 2.4 * uWarp.x * (1. - uWarp.z) * smoothstep(0., 0.16, min(age, 1. - age));
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      varying vec3 vLight;
      varying float vDistance;
      void main() {
        if (vDistance >= 0.) discard;
        gl_FragColor = vec4(vLight, exp(-5. * abs(vPoint.y)) * (1. - vPoint.x));
      }
    `
  }));
  mesh.frustumCulled = false;
  mesh.renderOrder = -1;
  return mesh;
}

// A grazing reflection of the real decks on the incident side. Compress
// along the projected normal only, so silhouette and image meet exactly
// at the cut even while the viewer is orbiting.
function _makeReflection(stack, count, uniforms) {
  const mesh = stack.clone();
  mesh.material = new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    vertexShader: `
      uniform mat4 uFrames[${count}];
      uniform vec4 uCut, uShear;
      attribute vec3 aPivot;
      attribute float aOwner;
      attribute vec4 aPanel;
      varying vec3 vImage;
      varying vec3 vTint;
      void main() {
        vec3 depth = vec3(1., 1., 0.48);
        vec3 p = (instanceMatrix * vec4(position, 1.)).xyz;
        p = (uFrames[int(aOwner)] * vec4((p - aPivot) * depth, 1.)).xyz / depth;
        vec4 mv = modelViewMatrix * vec4(p, 1.);
        mv.xy += uShear.zw * dot(uShear.xy, p.xz);
        float d = dot(uCut, mv);
        mv.xy -= 0.73 * d * uCut.xy / max(dot(uCut.xy, uCut.xy), 1e-10);
        vImage = vec3(d, position.x, aPanel.y);
        vTint = instanceColor;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform float uContact;
      varying vec3 vImage;
      varying vec3 vTint;
      void main() {
        float gap = -vImage.x;
        if (gap <= 0. || gap > 0.73) discard;
        float border = exp(-abs(0.5 - abs(vImage.y)) * 103.);
        float trim = abs(vImage.z - 1.) < 0.1 ? 0.24 : 0.;
        float strength = uContact * (1. - smoothstep(0.03, 0.73, gap));
        vec3 glass = mix(vec3(0.2, 0.45, 1.), vTint, 0.46);
        gl_FragColor = vec4(glass * (0.105 + trim + 0.34 * border), strength);
      }
    `
  });
  mesh.renderOrder = -1;
  return mesh;
}

// A camera-facing diffraction pattern fixed to the escape point. The wave
// continues across the sky after the last solid and its depth buffer are gone.
function _makeFlash(uniforms) {
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(3.6, 3.6), new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    depthTest: false,
    depthWrite: false,
    premultipliedAlpha: true,
    vertexShader: `
      uniform vec4 uSeed, uWarp, uAperture;
      uniform vec3 uDrop;
      varying float vNozzle;
      varying vec2 vEye;
      varying vec2 vPoint;
      void main() {
        vec4 mv = modelViewMatrix[3];
        vec2 axis = modelViewMatrix[1].xy * -mv.z + mv.xy * modelViewMatrix[1].z;
        axis /= max(length(axis), 0.0001);
        vec3 sight = normalize(mv.xyz);
        vEye = vec2(dot(sight.xy, vec2(axis.y, -axis.x)), dot(sight.xy, axis)) * 0.42;
        float unit = length(modelViewMatrix[0].xyz);
        vec4 tip = mv - uDrop.z * modelViewMatrix[1];
        vNozzle = dot(tip.xy * (mv.z / min(-0.001, tip.z)) - mv.xy, axis) / unit;
        // Bound free-flight shading to the seed. Widen only along the cut.
        vec2 extent = vec2(0.65 + uAperture.x + 0.62 * uSeed.w, 0.65 + 0.51 * uSeed.w + 0.72 * uWarp.z);
        extent.x = max(extent.x, 3.75 * uWarp.z);
        vPoint = position.xy * extent / 1.8;
        mv.xy += mat2(axis.y, -axis.x, axis.x, axis.y) * vPoint * unit;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform vec4 uWarp;
      uniform float uContact, uTime, uRim;
      uniform vec4 uSeed;
      uniform vec3 uDrop;
      ${cutProfile}
      ${horizons}
      varying float vNozzle;

      // Stretch the bright neck between the projected nozzle and the
      // droplet. The waist pinches off first, leaving two retracting ends.
      vec3 meniscus(vec2 p, vec3 gold) {
        float pull = uDrop.x;
        float recoil = uDrop.y;
        float reach = max(0.001, -vNozzle);
        float z = clamp(-p.y / reach, 0., 1.);
        float waist = 4. * z * (1. - z);
        float width = mix(0.02, 0.0007, pow(waist, 1.7) * pull);
        float bridge = smoothstep(vNozzle - 0.018, vNozzle, p.y) * (1. - smoothstep(-0.012, 0., p.y));
        bridge *= 1. - smoothstep(0.02, 0.22, recoil - abs(z - 0.5));
        float vein = exp(-abs(p.x) / width) * bridge;
        float radius = 0.010 + 0.023 * smoothstep(0., 0.88, pull) - 0.013 * recoil;
        vec2 bulb = vec2(p.x, p.y * (0.9 - 0.14 * pull));
        float d = length(bulb) - radius;
        float rim = exp(-abs(d) * 295.);
        float glint = exp(-length(bulb - vec2(-0.34, 0.42) * radius) * 174.);
        vec3 drop = gold * (rim + 0.51 * (1. - smoothstep(-0.004, 0., d)));
        drop += vec3(1., 0.91, 0.65) * (glint + 0.53 * rim);
        return (1. - recoil) * smoothstep(0., 0.17, pull) * (drop + gold * 2.1 * vein);
      }

      vec4 aperture(vec2 p, float open, float px) {
        if (uContact <= 0.) return vec4(0.);
        float peel = 16. * open * open * (1. - open) * (1. - open);
        vec2 surface = vec2(p.x, -p.y);
        float height = lipHeight(p.x);
        float d = surface.y - height;
        float pixel = max(0.0001, length(vec2(dFdx(d), dFdy(d))));
        // Intersect in pixel units before stroking. The two sides share a
        // single hairline even at the tips, with no additive overlap.
        float straightPx = max(0.0001, length(vec2(dFdx(p.y), dFdy(p.y))));
        float edge = max(d / pixel, p.y / straightPx);
        float coverage = 1. - smoothstep(-0.65, 0.65, edge);
        float rim = uRim * (1. - smoothstep(0., 1.35, abs(edge + 0.18)));
        if (coverage + rim <= 0.) return vec4(0.);
        // Grazing rays turn back through the far scene, folding a compressed
        // image of its planet and dust into the near lip, inside the same mask.
        float draw = uProfile.z;
        vec2 normal = normalize(vec2(-lipSlope(p.x), 1.));
        float depth = max(0., -d * normal.y);
        float gate = smoothstep(0., 0.23, height);
        float reach = 0.114 + 0.056 * peel + 0.03 * draw;
        float grazing = exp(-depth / reach) * gate;
        float back = exp(-max(0., surface.y) * 21.) * gate;
        vec2 ray = surface - vec2(0., 0.092);
        ray -= normal * grazing * (0.54 + 0.06 * draw);
        ray += vec2(-0.15 * p.x, 0.18) * back;
        ray.x *= 1. - 0.18 * grazing - 0.09 * draw * exp(-p.x * p.x);
        vec3 view = horizon(ray, px, uTime, peel, open, draw);
        view *= 1. - 0.46 * grazing - 0.29 * back;
        vec4 sky = vec4(view, 1.) * coverage;
        return mix(sky, vec4(1., 0.77, 0.48, 1.), rim) * uContact;
      }

      varying vec2 vPoint;
      void main() {
        float jump = uWarp.z;
        float echo = uWarp.w;
        float r = length(vPoint);
        float burst = smoothstep(0., 0.79, jump) * exp(-11. * echo);
        float charge = uSeed.x;
        float flight = uSeed.y;
        float arrival = uSeed.z;
        float open = uSeed.w;
        float hit = 4. * arrival * (1. - arrival);
        float heat = arrival * (1. - jump) + 1.26 * burst;
        vec2 p = abs(vPoint);
        vec3 coreColor = ${BEAM_GOLD};
        vec3 rimColor = mix(coreColor, vec3(1., 0.98, 0.87), 0.62);
        vec3 color = (coreColor + rimColor * jump) * heat * (exp(-8. * r) + 2. * exp(-31. * r));
        color += rimColor * burst * exp(-3.4 * r) * 0.45;

        // A hot seed travels up the core, detaches and draws out a pair
        // of unequal filaments. Both terminate exactly at the focal point.
        float behind = max(0., -vPoint.y);
        float flying = smoothstep(0., 0.13, flight) * (1. - arrival);
        float held = uDrop.y * (1. - smoothstep(0., 0.13, flight));
        float pulse = 0.5 + 0.5 * sin(uTime * 29.);
        float seed = charge * (1. - arrival);
        float spindle = length(vec2(p.x * mix(1.23, 1., held), p.y / (1. + 0.83 * flying)));
        vec3 halo = mix(coreColor * coreColor, coreColor, 0.55);
        color += meniscus(vPoint, coreColor);
        float bead = 1. - 0.76 * uDrop.x * (1. - uDrop.y);
        color += seed * bead * ((coreColor + vec3(0.51)) * exp(-60. * spindle) * 2.5 +
          halo * ((0.76 + 0.23 * pulse) * exp(-(15. + 21. * held) * r) + 0.28 * exp(-6. * r)));
        color += held * rimColor * exp(-480. * abs(r - 0.022));
        float tail = smoothstep(0., 0.024, behind) * exp(-behind * (7.2 - 3. * flying));
        float bend = 0.029 * sin(16. * behind) * sin(30. * behind + flight * 7.);
        float fork = exp(-360. * abs(vPoint.x + bend)) + 0.5 * exp(-490. * abs(vPoint.x - 0.64 * bend));
        color += charge * flying * tail * (coreColor * (1.68 * exp(-158. * p.x) + 0.82 * fork) + halo * 0.51 * exp(-28. * p.x));
        color += seed * (coreColor + 0.49 * rimColor) * exp(-390. * p.y - 16. * p.x) * (1. - 0.86 * flying) * bead;
        // Free flight covers a small patch and needs no surface shading.
        if (open <= 0.) {
          gl_FragColor = vec4(color, 0.) * (1. - smoothstep(0.51, 0.61, r));
          return;
        }
        // The core briefly flattens into a pair of opposed grazing rays.
        color += hit * (coreColor + rimColor) * (exp(-28. * r) + 1.6 * exp(-241. * p.y - 8. * p.x));
        // A thin transverse diffraction spike and the departing axial streak.
        color += mix(coreColor, vec3(1.), 0.75) * heat * smoothstep(0.67, 1., open) * exp(-3.8 * p.x) * (exp(-160. * p.y) + 0.22 * exp(-43. * p.y));
        color += (rimColor + 0.62 * coreColor) * burst * exp(-1.5 * p.y) * (exp(-68. * p.x) + 0.53 * exp(-18. * p.x));
        float line = max(0.001, fwidth(vPoint.y));
        float nearSide = 1. - smoothstep(-line, 0., vPoint.y);
        float span = uAperture.x;
        float lock = smoothstep(0.64, 1., open);
        vec4 windowColor = aperture(vPoint, open, line);
        float blade = 1. - smoothstep(span - line, span + line, p.x);
        color *= 1. - uContact * (1. - hit);
        color += windowColor.rgb;
        float jet = max(0., vPoint.y);
        float beam = exp(-p.x * 335.) + 0.28 * exp(-p.x * 61.);
        color += (coreColor + rimColor) * (1. - uContact) * burst * beam * exp(-jet * 1.24) * step(0., vPoint.y);
        // Only the moving tips cast light beyond the rim.
        float runner = abs(p.x - span);
        float trail = max(0., span - p.x);
        float wake = blade * exp(-3.9 * trail) * (1. - lock);
        color += wake * (coreColor + rimColor) * (0.63 * exp(-54. * p.y) + 1.1 * exp(-p.y / line));
        float glint = 1.8 * exp(-26. * runner - 44. * p.y) + exp(-195. * runner - 9. * p.y);
        glint += 0.42 * exp(-35. * abs(runner - 0.52 * p.y) - 13. * p.y);
        color += (coreColor + rimColor) * uContact * glint * (1. - lock) * mix(1., nearSide, lock);

        float front = 1.58 * sqrt(echo);
        float d = r - front;
        float width = 0.005 + 0.018 * front;
        float wave = exp(-abs(d) / width) + 0.25 * exp(-abs(d + 3. * width) / width);
        float angle = atan(vPoint.y, vPoint.x);
        float rays = pow(0.5 + 0.5 * sin(113. * angle + 4. * sin(angle * 31.)), 16.);
        float arc = 0.57 + 0.43 * sin(4. * angle + 3. * front);
        color += (rimColor + 0.4 * coreColor * arc) * (arc * wave + rays * exp(-6. * abs(d))) *
          (1. - uContact) * smoothstep(0., 0.15, front) * (1. - echo) * exp(-1.2 * front);
        gl_FragColor = vec4(color, windowColor.a) * (1. - smoothstep(3.21, 3.69, p.x)) * (1. - smoothstep(1.52, 1.8, p.y));
      }
    `
  }));
  return mesh;
}

// Stable across reloads. Lighting events use a separate, live clock.
function _randomSequence(seed) {
  return () => {
    seed = (1664525 * seed + 1013904223) >>> 0;
    return seed / 4294967296;
  };
}

function _makeCasings({ length, h }, index) {
  const random = _randomSequence((index + 1) * 7919);
  const pitch = h * (0.68 + 0.71 * random());
  const columns = THREE.MathUtils.clamp(Math.round(length / pitch), 2, 16);
  const widths = Array.from({ length: columns }, () => 0.48 + 1.2 * random());
  const unit = length * 0.973 / widths.reduce((a, b) => a + b, 0);
  const splitRate = 0.08 + 0.56 * random();
  const panels = [];
  let cursor = -0.4865 * length;
  for (const width of widths) {
    const span = width * unit;
    const x = cursor + span / 2;
    cursor += span;
    const w = span * (0.74 + 0.21 * random());
    const height = h * (0.36 + 0.106 * random());
    const bottom = 0.03 * h - height / 2;
    const relief = h * (0.075 + 0.12 * random());
    if (random() < splitRate) {
      const split = height * (0.28 + 0.42 * random());
      const gap = h * 0.022;
      panels.push({ x, y: bottom + split / 2, w, h: split - gap, relief });
      panels.push({ x, y: bottom + (height + split) / 2, w, h: height - split - gap, relief: relief * 0.62 });
    } else {
      panels.push({ x, y: 0.03 * h, w, h: height, relief });
    }
  }
  return panels;
}

/**
 * Pack relief and two independent lamp masks into linear RGB channels.
 * Mipmaps filter the panel pattern as individual decks recede.
 */
function _makeHullTexture() {
  const tile = document.createElement("canvas");
  tile.width = 2048;
  tile.height = 512;
  const ctx = tile.getContext("2d");
  const random = _randomSequence(93);
  function rect(x, y, w, h, color) {
    ctx.fillStyle = color;
    ctx.fillRect(x, y, w, h);
  }
  // The atlas is stretched along the long axis. A two-to-one rise projects
  // as a chamfer rather than a shallow zigzag on the hull.
  function insignia(x, y, w, h) {
    ctx.save();
    ctx.translate(x + 5, y + 5);
    const span = Math.min(32, w - 11);
    const lit = random() < 0.5 ? "#32ef00" : "#3600ff";
    const kind = random();
    if (kind < 0.46 && h >= 32 && w >= 48) {
      // Recessed guide with a dogleg, a short return rail and a terminal.
      const bend = Math.floor(span * (0.28 + 0.38 * random()));
      ctx.beginPath();
      ctx.moveTo(0, 3);
      ctx.lineTo(bend, 3);
      ctx.lineTo(bend + 5, 13);
      ctx.lineTo(span - 5, 13);
      ctx.lineWidth = 4;
      ctx.strokeStyle = "#170000";
      ctx.stroke();
      ctx.lineWidth = 1.25;
      ctx.strokeStyle = "#3800a8";
      ctx.stroke();
      rect(0, 7, bend - 2, 1, "#360061");
      rect(span - 4, 10, 4, 6, "#140000");
      rect(span - 3, 11, 2, 4, lit);
    } else if (kind < 0.76 && h >= 32) {
      // A recessed scale with a single active index.
      const ticks = 4 + Math.floor(random() * 4);
      const active = Math.floor(random() * ticks);
      rect(0, 0, ticks * 3 + 1, 13, "#210000");
      for (let i = 0; i < ticks; i++) {
        const height = i === active ? 10 : i % 3 === 0 ? 7 : 4;
        rect(1 + i * 3, 11 - height, 1, height, i === active ? lit : "#320086");
      }
      if (span > ticks * 3 + 3) rect(ticks * 3 + 3, 8, span - ticks * 3 - 3, 1, "#390054");
    } else {
      // Keyed slots, with a bright lock on only one end.
      const slots = 2 + Math.floor(random() * 3);
      ctx.transform(1, 0, -0.32, 1, 2, 0);
      for (let i = 0; i < slots; i++) {
        rect(i * 5, 0, 4, 6, "#1a0000");
        rect(i * 5 + 1, 1, 2, 4, i === 0 ? lit : "#38007a");
      }
    }
    ctx.restore();
  }
  rect(0, 0, tile.width, tile.height, "#230000");
  for (let y = 0; y < tile.height;) {
    const height = Math.min(tile.height - y, 16 * (1 + Math.floor(random() * 4)));
    for (let x = 0; x < tile.width;) {
      const width = Math.min(tile.width - x, 16 * (2 + Math.floor(random() * 10)));
      const red = 52 + Math.floor(random() * 78);
      rect(x + 1, y + 1, width - 2, height - 2, 'rgb(' + red + ',0,0)');
      rect(x + 1, y + 1, width - 3, 1, "#cf0000");
      rect(x + 1, y + 2, 1, height - 4, "#8f0000");
      const inset = Math.floor(width * 0.63);
      rect(x + inset, y + 2, 1, height - 3, "#350000");
      if (random() < 0.38) {
        for (let k = 6; k < inset - 3; k += 4) rect(x + k, y + 5, 2, height / 3, "#270000");
      } else {
        rect(x + 4, y + 4, inset * 0.67, 1, "#440000");
        rect(x + 4, y + height - 6, 2, 2, "#c00000");
      }
      if (width >= 32 && random() < 0.12) insignia(x, y, width, height);
      x += width;
    }
    y += height;
  }
  const map = new THREE.CanvasTexture(tile);
  map.wrapS = map.wrapT = THREE.RepeatWrapping;
  map.anisotropy = 4;
  return map;
}
