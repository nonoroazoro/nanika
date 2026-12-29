// Look through the opening in the blade's local frame. Only the aperture
// foreshortens. The sky behind it has its own depth and never scales with it.
export const horizons = `
  uniform float uInstability, uDefocus, uTear;
  varying vec2 vEye;

  float hash(vec2 p) {
    vec3 a = fract(p.xyx * vec3(0.1031, 0.1030, 0.0973));
    a += dot(a, a.yzx + 33.33);
    return fract((a.x + a.y) * a.z);
  }

  float noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3. - 2. * f);
    return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x),
               mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y);
  }

  float dust(vec2 p) {
    float a = 0.;
    for (int i = 0; i < 5; i++) {
      a += noise2(p) * (0.51 / exp2(float(i)));
      p = mat2(1.7, 1.21, -1.21, 1.7) * p + 7.3;
    }
    return a;
  }

  float motes(vec2 p, float px) {
    vec2 cell = floor(p);
    float h = hash(cell);
    vec2 q = fract(p) - 0.18 - 0.64 * vec2(hash(cell + 1.), hash(cell - 1.));
    float size = max(0.026, px * 0.55);
    return smoothstep(0.68, 1., h) * exp(-dot(q,q) / (size * size)) * min(1., 0.05 / size);
  }

  // A low sun behind a giant's limb. Two rings of debris cross the
  // terminator at different depths and drift against the distant dust.
  vec3 ochre(vec2 p, vec2 eye, float px, float t) {
    vec2 sky = p + 0.04 * eye;
    float veil = dust(sky * vec2(2.4, 8.) + vec2(0.14, 0.05) * t);
    float sun = length(sky - vec2(0.22, 0.34));
    vec3 light = vec3(1., 0.74, 0.34);
    vec3 col = vec3(0.16, 0.076, 0.038) + light * (0.14 + 0.32 * veil + 0.54 * exp(-sun * 1.6));
    col *= 0.58 + 0.59 * smoothstep(0.13, 0.6, veil);
    col += vec3(1., 0.91, 0.68) * (1.36 * exp(-sun * 14.) + 0.36 * motes(sky * 16., px * 16.));
    vec2 q = p + 0.17 * eye - vec2(1.23, -0.55);
    float d = length(q) - 1.04;
    float noon = clamp(dot(normalize(q), vec2(-0.74, 0.67)), 0., 1.);
    float z = sqrt(max(0., 1.04 * 1.04 - dot(q, q)));
    vec3 n = vec3(q, z) / 1.04;
    float belts = dust(vec2(n.x * 5. - t * 0.26, (n.y + n.x * 0.26) * 55. + 2. * sin(n.x * 7.)));
    float day = max(0., dot(n, normalize(vec3(-0.61, 0.44, -1.1))));
    vec3 surface = vec3(0.056, 0.035, 0.029) + light * (0.06 + day * 1.42) * (0.12 + belts);
    col = mix(surface, col, smoothstep(-px, px, d));
    col += (light + 0.36) * (0.08 + noon * noon) * (0.65 * exp(-abs(d) * 71.) + 0.54 * exp(-abs(d) / px));
    // Mostly empty space. A dark transit silhouettes the luminous limb.
    vec2 moon = p - vec2(-0.29 + 0.16 * sin(t), 0.345 + 0.056 * cos(t)) + eye * 0.32;
    float limb = length(moon) - 0.079;
    col *= mix(0.12, 1., smoothstep(-px, px, limb));
    col += light * exp(-abs(limb) / px) * max(0., dot(normalize(moon), vec2(0.94, 0.33)));
    for (int i = 0; i < 2; i++) {
      float layer = float(i);
      vec2 ring = p + eye * (0.26 + 0.46 * layer);
      float y = ring.y - 0.174 + 0.094 * ring.x - 0.033 * ring.x * ring.x - 0.032 * layer;
      ring.x += t * (0.13 + 0.19 * layer);
      float grit = noise2(vec2(ring.x * 135., y * 245.));
      float ribbon = exp(-abs(y) * (52. - 19. * layer));
      col += light * (0.18 * ribbon + 0.23 * exp(-abs(y + 0.016) / px)) * (1. - layer);
      col *= 1. - ribbon * (0.12 + 0.5 * grit);
      // Broken, shadowed arcs of rock, with just the sunward face lit.
      float cell = ring.x * (22. - 14. * layer);
      float h = hash(vec2(floor(cell), layer));
      vec2 shard = vec2(fract(cell) - 0.5, (y + 0.062 * (h - 0.5)) * (65. - 42. * layer));
      shard.x += 0.5 * shard.y;
      float edge = max(abs(shard.x) + 0.39 * abs(shard.y), abs(shard.y)) - 0.26 * h * h;
      col = mix(vec3(0.062, 0.027, 0.014), col, smoothstep(-0.058, 0.058, edge));
      col += light * exp(-abs(edge) * 28.) * max(shard.y, 0.);
    }
    return col;
  }

  // Distort and filter only the distant image. The visible hull, its
  // silhouette at the plane and the local sky stay in focus.
  vec3 horizon(vec2 p, float px, float t, float peel, float opening, float drive) {
    vec2 eye = vEye + vec2(0.14 + 0.13 * sin(t * 0.82), 0.023 * cos(t));
    // Two drifting fields deform a coherent patch of the far sky.
    // Nearby rays move together, so features stretch without frame noise.
    vec2 flow = p * vec2(1.63, 2.36) + vec2(-0.49, 0.26) * t;
    vec2 drift = vec2(noise2(flow), noise2(1.32 * flow.yx + vec2(t, 6.3))) - 0.5;
    float strain = smoothstep(0.26, 0.89, noise2(flow * 1.54 - drift * 0.8 + 4.1));
    vec2 axis = normalize(vec2(1., 0.38 + drift.y));
    p += uInstability * drift * vec2(0.064, 0.042);

    // The opening front refracts the transit first. The passing core then
    // displaces a patch of the planet's limb. Neither event loops when held.
    float snap = smoothstep(0.59, 0.68, opening) * (1. - smoothstep(0.68, 0.94, opening));
    float fold = p.y - 0.31 + 0.22 * p.x + 0.09 * drift.y;
    float transit = p.x + 0.52 - 0.46 * (opening - 0.6);
    float limb = p.x - 0.42 - 0.54 * drive;
    float stress = snap * exp(-6. * transit * transit) - 0.44 * drive * exp(-4. * limb * limb);
    float shear = smoothstep(-0.02, 0.04, fold) * exp(-7. * abs(fold));
    p += uTear * stress * (shear * vec2(0.38, -0.14) - vec2(0.05, 0.));

    // The local focal plane drifts independently of the debris and sun.
    // The blur footprint breathes and elongates along the flow direction.
    if (uDefocus <= 0.) return ochre(p, eye, px, t);
    float focus = noise2(p * vec2(2.1, 3.8) - vec2(0.47, 0.63) * t + drift);
    float blur = uDefocus * (0.003 + 0.017 * smoothstep(0.18, 0.86, focus) + 0.007 * strain + 0.005 * peel);
    float width = max(px, blur * 1.21);
    vec2 across = vec2(-axis.y, axis.x);
    vec3 col = vec3(0.);
    for (int i = -2; i <= 2; i++) {
      float f = float(i);
      vec2 tap = axis * f * (0.51 + 0.68 * strain) + across * sin(f * 2.4) * 0.69;
      col += ochre(p + tap * blur, eye, width, t) * (3. - abs(f)) / 9.;
    }
    return mix(col, vec3(0.61, 0.41, 0.24), 3.3 * blur);
  }
`;

// Use the same optical surface for the near sky, stars and distant world.
// The chord stays fixed at y=0. Only the approaching drive can pull the lip.
export const cutProfile = `
  uniform vec4 uAperture;
  uniform vec3 uProfile; // taper, opening, drive travel

  float lipHeight(float along) {
    float x = clamp(along / max(0.001, uAperture.w), -1., 1.);
    float wing = x * x;
    float taper = 1. + uProfile.x * (0.15 * x * (1. - wing) - wing * (0.45 + 0.55 * wing));
    float height = sqrt(max(0., uAperture.z * uAperture.z - along * along)) - uAperture.y;
    // Let the two shoulders catch up to the optical front independently.
    float delay = abs(x) * (0.66 - 0.08 * x);
    float release = smoothstep(delay, delay + 0.25, uProfile.y);
    float draw = uProfile.z * exp(-x * x * 5.);
    return height * taper * (0.4 + 0.6 * release) + 0.032 * draw * (1. - wing);
  }

  float lipSlope(float x) {
    return (lipHeight(x + 0.003) - lipHeight(x - 0.003)) / 0.006;
  }
`;
