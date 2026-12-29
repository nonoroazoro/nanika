import * as THREE from "three";

export const DEPART_TIME = 0.275;
export const ARRIVE_TIME = 0.345;

const segments = 72;
const fold = new THREE.InstancedBufferGeometry().copy(new THREE.PlaneGeometry());
fold.instanceCount = 3 * segments + 192 + 1;
// The vertex shader expands the unit quad into trails around the posed avatar.
fold.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 4);

/**
 * Tapered orbital arcs and motes peel off the moving edge of the VRM.
 * Each endpoint keeps its own clock so the old trail can fade after the swap.
 */
export function createFold() {
  const material = new THREE.ShaderMaterial({
    uniforms: { uAge: { value: 0 }, uArrival: { value: false } },
    defines: { SEGMENTS: segments, DEPART: DEPART_TIME, ARRIVE: ARRIVE_TIME },
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      uniform float uAge;
      uniform bool uArrival;
      varying vec2 vPoint;
      varying vec3 vLight;
      flat varying int vKind;

      void main() {
        int id = gl_InstanceID;
        float duration = uArrival ? ARRIVE : DEPART;
        float t = clamp(uAge / duration, 0.0, 1.0);
        float hand = uArrival ? -1.0 : 1.0;
        float fade = 1.0 - smoothstep(duration, duration + 0.20, uAge);
        float phase = uArrival ? 1.0 - t : t;
        float sweep = mix(-2.87, 2.85, phase);
        vec3 pos;
        vec2 shift = vec2(0.0);
        float tint;
        float strength;
        vPoint = 2.0 * position.xy;
        if (id == 3 * SEGMENTS + 192) {
          // A narrow lens flare travels with the skin's dissolution front.
          vKind = 2;
          pos = vec3(0., sweep, 0.);
          shift = vPoint * vec2(1.56, 0.32);
          strength = (1. - smoothstep(1.37, 2.18, abs(sweep))) * (0.8 + 0.2 * hand);
          tint = 0.54;
        } else if (id < 3 * SEGMENTS) {
          vKind = 0;
          float band = float(id / SEGMENTS);
          float u = (float(id % SEGMENTS) + uv.x) / float(SEGMENTS);
          float a = u * 4.65 + band * 2.0944 + uAge * hand * 8.5;
          float taper = sin(u * 3.14159265);
          float r = 0.62 + 0.08 * band + 0.21 * sin(phase * 3.14159);
          float y = sweep + hand * (u - 0.8) * 0.98 + 0.27 * sin(a + band);
          pos = vec3(cos(a) * r, y, sin(a) * r);
          pos.y += vPoint.y * (0.025 + 0.044 * taper);
          tint = 0.5 + 0.5 * sin(a * 0.7 + band);
          strength = taper * (1.0 - smoothstep(1.72, 2.39, abs(y)));
          // Leave space for the face as the sweep crosses the head.
          strength *= 1.0 - 0.84 * smoothstep(0.92, 1.31, y);
        } else {
          vKind = 1;
          float i = float(id);
          float seed = fract(i * 0.618034);
          float h = fract(i * 0.75488) * 4.2 - 2.1;
          float birth = (h + 2.87) / 5.72;
          float lag = uAge - duration * (uArrival ? 1.0 - birth : birth);
          float drift = clamp((uArrival ? -lag : lag) / 0.25, 0.0, 1.0);
          float a = i * 2.39996 + drift * 1.25;
          float r = 0.29 + seed * 0.36 + drift * (0.46 + seed * 0.77);
          pos = vec3(cos(a) * r, h + drift * (0.39 + 0.2 * sin(i)), sin(a) * r);
          float size = 0.016 + 0.036 * seed + 0.054 * step(0.95, seed);
          shift = vPoint * size;
          tint = fract(i * 0.51923);
          strength = (1.0 - smoothstep(0.0, 0.22, abs(lag))) * (0.72 + 0.28 * sin(i + uAge * 29.0));
          strength *= 1.0 - smoothstep(0.025, 0.085, uArrival ? lag : -lag);
        }
        vec4 mv = modelViewMatrix * vec4(pos, 1.0);
        mv.xy += shift;
        vLight = mix(vec3(0.69, 0.34, 1.0), vec3(0.19, 0.94, 1.0), tint) * strength * fade;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      varying vec3 vLight;
      flat varying int vKind;
      void main() {
        vec2 q = abs(vPoint);
        float glow;
        if (vKind == 2) {
          float line = exp(-34. * q.y) * (1. - smoothstep(0.12, 0.98, q.x));
          glow = 1.6 * line + 0.64 * exp(-5.4 * dot(q,q));
        } else if (vKind == 0) {
          float width = max(fwidth(vPoint.y), 0.04);
          float core = 1.0 - smoothstep(0.0, 0.12 + width, q.y);
          glow = 0.27 * exp(-3.2 * q.y) + 1.32 * core;
        } else {
          float r = length(q);
          float star = min(q.x, q.y) * 9.0 + r;
          glow = 1.5 * exp(-6.0 * r * r) + 1.8 * (1.0 - smoothstep(0.0, 1.1, star));
        }
        gl_FragColor = vec4(vLight * glow, 1.0);
      }
    `
  });
  return new THREE.Mesh(fold, material);
}
