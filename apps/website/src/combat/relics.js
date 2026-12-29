import * as THREE from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";

const gold = 0xffc15c;
const ivory = 0xffefb4;
const bronze = 0x9c461d;
const ink = 0x192344;
const silver = 0xccedff;
const cyan = 0x45ddff;
const violet = 0xb392ff;

/**
 * A continuous gold lip traces the black ceramic cradle around a floating sun.
 * @param body The staff frame.
 */
export function mountSunburst(body) {
  const parts = [];
  const glow = [];
  for (const sign of [-1, 1]) {
    const arc = new THREE.Shape();
    arc.moveTo(0, -0.22);
    arc.bezierCurveTo(0.06, 0.21, 0.41, 0.13, 0.385, 0.84);
    arc.bezierCurveTo(0.26, 0.53, 0.308, 0.37, 0.135, 0.256);
    arc.lineTo(0, 0.163);
    arc.closePath();
    parts.push(_paint(_relief(arc, 0.078).rotateY(sign < 0 ? Math.PI : 0), ink));
    const rail = (points, width, z) => _curve(points.map(([x, y]) => [sign * x, y, z]), width);
    parts.push(_paint(rail([[0.023, -0.17], [0.085, 0.055], [0.293, 0.323],
      [0.369, 0.584], [0.385, 0.84]], 0.015, 0.033), gold));
    parts.push(_paint(rail([[0, 0.155], [0.17, 0.264], [0.263, 0.39],
      [0.326, 0.645]], 0.013, 0.04), ivory));
    glow.push(_paint(rail([[0.066, 0.061], [0.225, 0.251], [0.313, 0.422],
      [0.364, 0.69]], 0.01, 0.047), 0xff6a14));
    parts.push(_paint(_jewel(0.032, 0.118, 0.034).rotateZ(-sign * 0.32)
      .translate(sign * 0.317, 0.441, 0.054), gold));
  }
  for (const y of [-0.74, -0.39, -0.34, -0.12]) {
    parts.push(_paint(new THREE.CylinderGeometry(0.048, 0.041, 0.033, 12).translate(0, y, 0), gold));
  }
  parts.push(_paint(_jewel(0.095, 0.18, 0.068).translate(0, 0.064, 0), bronze));
  parts.push(_paint(_jewel(0.068, 0.157, 0.068).translate(0, -0.81, 0), gold));
  glow.push(_paint(_jewel(0.042, 0.114, 0.041).translate(0, 0.064, 0.055), 0xff952d));
  glow.push(_paint(_jewel(0.031, 0.091, 0.028).translate(0, -0.813, 0.048), 0xff6318));
  glow.push(_paint(_curve([[0,-0.73,0.033],[0,-0.3,0.04],[0,0.02,0.04]], 0.007), 0xff9338));
  _mount(body, parts);
  _mount(body, glow, luminous);
}

/**
 * The arrow heads rest in the cover sockets before the player fires.
 * @param hinge A cover's rotating frame.
 * @param side Direction from the spine.
 */
export function mountGlacier(hinge, side) {
  const rack = new THREE.Group();
  rack.position.set(side * 0.28, 0.08, -0.07);
  hinge.add(rack);
  const sockets = [];
  const prisms = [];
  const traces = [];
  for (let i = 0; i < 2; i++) {
    const angle = -side * (0.49 + 0.47 * i);
    const a = 0.52 - 0.102 * i;
    const set = (geo, y, z = 0) => geo.translate(0, y, z).rotateZ(angle);
    const crystal = new THREE.OctahedronGeometry(1);
    const p = crystal.attributes.position;
    for (let j = 0; j < p.count; j++) {
      p.setY(j, p.getY(j) > 0 ? a * 0.78 : p.getY(j) * a * 0.22);
    }
    crystal.computeVertexNormals();
    prisms.push(_paint(set(crystal.scale(0.06, 1, 0.055), 0.215), i % 2 ? 0x4abaff : 0x82eeff));
    sockets.push(_paint(set(_jewel(0.081, 0.133, 0.068), 0.131), ink));
    sockets.push(_paint(set(_jewel(0.049, 0.12, 0.026), 0.168, 0.043), silver));
    traces.push(_paint(set(_jewel(0.017, a * 0.36, 0.014), 0.212 + a * 0.34, 0.041), 0xbaffff));
    traces.push(_paint(set(_jewel(0.025, 0.047, 0.019), 0.174, 0.072), cyan));
  }
  _mount(rack, sockets);
  _mount(rack, prisms, iceGlass);
  _mount(rack, traces, luminous);
  return rack;
}

/**
 * Floating corner caps and recessed light guides surround a single dark lens.
 * @param body The rotating frame.
 */
export function mountVault(body) {
  const caps = [];
  const light = [];
  for (const x of [-1, 1]) {
    for (const y of [-1, 1]) {
      for (let axis = 0; axis < 3; axis++) {
        const place = (geo, offset) => {
          geo.translate(x * offset, y * offset, 0);
          if (axis === 1) geo.rotateY(Math.PI / 2);
          if (axis === 2) geo.rotateX(Math.PI / 2);
          return geo;
        };
        light.push(_paint(place(new THREE.BoxGeometry(0.012, 0.012, 0.445), 0.272), axis === 1 ? violet : cyan));
        for (const s of [-1, 1]) {
          caps.push(_paint(place(new THREE.BoxGeometry(0.044, 0.044, 0.136).translate(0, 0, s * 0.227), 0.29), silver));
          light.push(_paint(place(_jewel(0.021, 0.021, 0.05).translate(0, 0, s * 0.18), 0.313), violet));
        }
      }
    }
  }
  _mount(body, caps);
  _mount(body, light, luminous);
}

/**
 * Bend the sheets at the binding while keeping the entire illuminated page in UV space.
 * @param pivot One hinged cover.
 * @param side Direction from the spine.
 * @param pageMaterial The illuminated manuscript on this side.
 */
export function bindPages(pivot, side, pageMaterial) {
  const parts = [];
  for (let i = 0; i < 5; i++) {
    const leaf = new THREE.PlaneGeometry(0.428 - i * 0.006, 0.673 - i * 0.004, 16, 4);
    const pos = leaf.attributes.position;
    for (let j = 0; j < pos.count; j++) {
      const t = side * (leaf.attributes.uv.getX(j) - 0.5) + 0.5;
      const bow = Math.sin(Math.PI * Math.pow(t, 0.7));
      pos.setXYZ(j, pos.getX(j) + side * 0.21, pos.getY(j),
        0.033 + i * 0.012 + (0.014 + i * 0.008) * bow + t * t * i * 0.003);
    }
    leaf.computeVertexNormals();
    if (i === 4) pivot.add(new THREE.Mesh(leaf, pageMaterial));
    else parts.push(_paint(leaf, i % 2 ? silver : 0x557fb5));
  }
  for (const y of [-1, 1]) {
    const clasp = _inlay([[0, 0], [0.143, 0], [0.085, 0.04], [0.05, 0.05], [0, 0.143]], 0.056);
    clasp.rotateX(y > 0 ? Math.PI : 0).rotateY(side > 0 ? Math.PI : 0);
    parts.push(_paint(clasp.translate(side * 0.456, y * 0.36, 0.065), silver));
    parts.push(_paint(_jewel(0.031, 0.051, 0.025).translate(side * 0.432, y * 0.326, 0.107), cyan));
  }
  const bookmark = _inlay([[-0.029, 0], [0.029, 0], [0.029, -0.235], [0, -0.195], [-0.029, -0.235]], 0.006);
  parts.push(_paint(bookmark.translate(side * 0.28, side > 0 ? -0.23 : -0.196, 0.072), 0x295ab5));
  parts.push(_paint(_jewel(0.022, 0.045, 0.014).translate(side * 0.28, side > 0 ? -0.395 : -0.361, 0.084), silver));
  _mount(pivot, parts);
}

/**
 * Loft two mirrored crystal edges around a slit. Both edges terminate
 * at the same vertex on the grip axis. The slit sees a displaced sky ray.
 * @param skyUniforms The sky cloud map and clock.
 * @param skyShader The shared sky sampling function.
 */
export function createMoonblade(skyUniforms, skyShader) {
  const length = 1.84;
  const vertices = [];
  const uvs = [];
  const indices = [];
  const seam = [];
  const faces = [];
  const section = [[0, 0], [0.23, 0.63], [0.55, 1], [1, 0], [0.55, -1], [0.23, -0.63]];
  const rows = 64;
  const stride = section.length;
  for (let i = 0; i < rows; i++) {
    const t = i / rows;
    const taper = Math.max(0, (t - 0.54) / 0.46);
    const shoulder = Math.exp(-(((t - 0.165) / 0.08) ** 2));
    const width = (0.045 + 0.041 * shoulder + 0.024 * Math.sin(Math.PI * t)) * (1 - taper ** 2);
    const gap = width * (0.41 + 0.34 * shoulder) * Math.sin(Math.PI * t) ** 0.54;
    const depth = 0.017 * (1 - t ** 4);
    for (const side of [-1, 1]) {
      seam.push(side * gap, t * length, 0);
      for (const [x, z] of section) {
        vertices.push(side * (gap + x * (width - gap)), t * length, side * z * depth);
        uvs.push(x, t);
      }
    }
    const j = i * 2;
    if (i > 0) faces.push(j - 2, j - 1, j, j - 1, j + 1, j);
  }
  seam.push(0, length, 0);
  faces.push(rows * 2 - 2, rows * 2 - 1, rows * 2);
  const tip = vertices.length / 3;
  vertices.push(0, length, 0);
  uvs.push(1, 1);
  for (let i = 0; i < tip; i++) {
    const next = (i + 1) % stride === 0 ? i + 1 - stride : i + 1;
    const step = stride * 2;
    if (i + step < tip) indices.push(i, next, i + step, next, next + step, i + step);
    else indices.push(i, next, tip);
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.Float32BufferAttribute(vertices, 3));
  geometry.setAttribute("uv", new THREE.Float32BufferAttribute(uvs, 2));
  geometry.setIndex(indices);
  geometry.computeVertexNormals();

  const uniforms = { ...skyUniforms, uBoost: { value: 0 }, uWake: { value: new THREE.Vector3() } };
  const material = new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    vertexShader: `
      varying vec2 vBlade;
      varying vec3 vNormalView;
      varying vec3 vEye;
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.);
        vEye = -mv.xyz;
        vNormalView = normalMatrix * normal;
        vBlade = uv;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform float uTime, uBoost;
      varying vec2 vBlade;
      varying vec3 vNormalView;
      varying vec3 vEye;
      void main() {
        float x = vBlade.x;
        float y = vBlade.y;
        float px = clamp(fwidth(x), 0.015, 0.29);
        float rim = smoothstep(0.94 - px, 1.0, x);
        float inner = 1.0 - smoothstep(0.0, 0.058 + px, x);
        float tip = smoothstep(0.954, 1.0, y);
        float grazing = 1.0 - abs(dot(normalize(vEye), normalize(vNormalView)));
        float run = 0.5 + 0.5 * cos(y * 10.0 - uTime * 2.8);
        float thread = 0.35 + 0.39 * smoothstep(0.14, 0.75, y);
        float glint = exp(-48. * abs(y - 1.4 * fract(uTime * 0.24) + 0.2 + 0.066 * x));
        float tracer = 1.0 - smoothstep(0.0, 0.025 + px, abs(x - thread));
        vec3 glass = mix(vec3(0.32, 0.31, 1.0), vec3(0.11, 0.98, 0.83), run);
        vec3 light = glass * (0.08 + 0.31 * grazing + tracer * (0.16 + 0.34 * run) + 0.6 * glint);
        light += vec3(0.78, 0.96, 1.0) * (rim + tip + 0.14 * run * x);
        light += mix(vec3(0.46, 0.24, 0.93), glass, run) * inner * 0.91;
        gl_FragColor = vec4(light, min(1.0, 0.84 + uBoost * 0.25));
      }
    `
  });
  const blade = new THREE.Mesh(geometry, material);
  const slit = new THREE.BufferGeometry();
  slit.setAttribute("position", new THREE.Float32BufferAttribute(seam, 3));
  slit.setIndex(faces);
  const beyond = new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    vertexShader: `
      uniform float uBoost;
      varying vec3 vDir;
      varying vec2 vPoint;
      void main() {
        vec3 ray = (modelMatrix * vec4(position, 1.0)).xyz - cameraPosition;
        vec3 across = normalize(modelMatrix[0].xyz);
        vDir = normalize(ray) + across * (0.29 + 0.21 * uBoost + position.x * 2.4);
        vPoint = position.xy * vec2(1.42, 1. / ${length});
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      varying vec3 vDir;
      ${skyShader}
      void main() {
        vec2 p = (vPoint - vec2(0., 0.165)) * vec2(1., 1.4);
        float diamond = abs(p.x) + 0.36 * abs(p.y);
        float aa = max(fwidth(diamond), 0.001);
        float orbit = 1. - smoothstep(0., aa + 0.002, abs(diamond - 0.039));
        float light = exp(-67. * diamond) + 0.61 * orbit;
        light += 0.5 * exp(-95. * abs(p.x)) * smoothstep(0.14, 0.68, p.y);
        vec2 cell = (p + vec2(0., -0.053 * uTime)) * vec2(29., 19.);
        float hash = texture2D(uCloud, (floor(cell) + 0.5) / 256.).r;
        vec2 seed = vec2(hash, fract(hash * 37.41));
        vec2 star = (fract(cell) - 0.26 - seed * 0.48) * vec2(1., 1.35);
        float spark = 0.92 * smoothstep(0.68, 0.97, seed.x) * exp(-44. * dot(star,star));
        spark += 0.78 * exp(-112. * (abs(p.x) + 0.16 * abs(p.y - 0.73)));
        vec3 sky = skyColor(normalize(vDir));
        gl_FragColor = vec4(sky * vec3(1.25, 0.95, 1.6) + vec3(0.66, 0.91, 1.) * (light + spark), 0.79);
      }
    `
  });
  blade.add(new THREE.Mesh(slit, beyond));
  blade.add(_moonWake(uniforms, skyShader, length));
  const tipMarker = new THREE.Object3D();
  tipMarker.position.y = length;
  blade.add(tipMarker);
  return { blade, tipMarker };
}

/**
 * Sample a displaced sky through the rotating facets. In view space the
 * event horizon stays round while the tint follows each face normal.
 * @param skyUniforms Shared scene clock and noise.
 * @param skyShader Sky color function used by the main scene.
 */
export function createVaultGlass(skyUniforms, skyShader) {
  return new THREE.ShaderMaterial({
    uniforms: skyUniforms,
    vertexShader: `
      varying vec3 vNormalView;
      varying vec3 vEye;
      varying vec3 vRay;
      varying vec2 vPlane;
      void main() {
        vec4 mv = modelViewMatrix * vec4(position, 1.);
        vEye = -mv.xyz;
        vNormalView = normalMatrix * normal;
        vRay = (modelMatrix * vec4(position, 1.)).xyz - cameraPosition;
        vec3 center = modelViewMatrix[3].xyz;
        vPlane = (mv.xy - center.xy * mv.z / center.z) / length(modelViewMatrix[0].xyz);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying vec3 vNormalView;
      varying vec3 vEye;
      varying vec3 vRay;
      varying vec2 vPlane;
      ${skyShader}
      void main() {
        vec3 n = normalize(vNormalView);
        float fresnel = pow(1. - clamp(dot(normalize(vEye), n), 0., 1.), 2.);
        vec3 ray = normalize(vRay) + vec3(vPlane * 1.5 + n.xy * 0.21, 0.);
        float r = length(vPlane);
        vec3 tint = mix(vec3(0.06,0.43,0.91), vec3(0.69,0.27,1.), 0.5 + 0.5 * n.x);
        vec3 facet = skyColor(normalize(ray)) * tint + tint * (0.12 + fresnel * 0.86);
        float lens = exp(-24. * abs(r - 0.139));
        float horizon = exp(-165. * abs(r - 0.139));
        float side = 0.5 + 0.5 * sin(uTime * 1.4 + vPlane.x * 17. + vPlane.y * 8.);
        vec3 light = mix(vec3(0.18,0.89,1.),vec3(0.89,0.39,1.),side);
        gl_FragColor = vec4(facet * smoothstep(0.075,0.16,r) + light * (0.45 * lens + horizon), 1.);
      }
    `
  });
}

const fields = {
  solar: `
    // Sample several depths through the plume. Hot, dense filaments emit
    // yellow light while thin outer sheets fade through amber to transparent.
    vec2 p = vPoint + vec2(0., 0.21);
    float h = max(0., p.y);
    float r = length(p);
    float rise = uTime * 0.024;
    vec2 flow = p * vec2(0.018, 0.012) - vec2(0., rise);
    vec2 curl = vec2(turbulence(flow), turbulence(flow + vec2(0.33, 0.61))) - 0.5;
    float x = p.x + curl.x * (0.08 + 0.46 * h) + 0.05 * h * sin(7. * h - 4. * uTime);
    float height = h / (1. + uBoost * 0.2);
    float width = 0.238 * (1. - smoothstep(0.09, 1.12, height)) + 0.018;
    vec2 uv = vec2(x, p.y) * vec2(0.044, 0.014) - vec2(0., rise * 1.16);
    uv += curl * vec2(0.008, 0.006);
    float density = 0.;
    float hot = 0.;
    for (int i = 0; i < 3; i++) {
      float z = float(i) - 1.;
      vec2 sheet = uv + z * vec2(0.31, 0.23);
      float noise = turbulence(sheet) - 0.5;
      float strand = x + noise * (0.076 + height * 0.19) + z * width * 0.34;
      float dist = length(vec2(strand, min(p.y, 0.)));
      float envelope = width - dist - abs(z) * 0.046;
      float fuel = envelope + 0.29 * noise - height * (0.103 - 0.15 * curl.y);
      float layer = smoothstep(-0.066, 0.135, fuel);
      density += 0.58 * layer;
      hot += layer * smoothstep(0.018, 0.21, fuel);
    }
    float halo = exp(-7. * dot(p * vec2(1.,0.8), p * vec2(1.,0.8)));
    float limb = exp(-23. * abs(r - 0.225));
    vec3 light = vec3(1.,0.205,0.023) * (0.29 * halo + 0.58 * limb);
    light += vec3(1.23,0.25,0.025) * density + vec3(0.44,0.69,0.29) * hot;
    light *= smoothstep(0.18, 0.235, r);
  `,
  polar: `
    vec2 p = vPoint - vec2(0., 0.15);
    float drop = smoothstep(0.13, 0.94, -p.y);
    // Cold air spills over both covers, collecting in a slowly rolling
    // layer below the spine. Advect broad folds and fine ice fog separately.
    vec2 flow = vec2(p.x, p.y + uTime * 0.33);
    vec2 drift = vec2(turbulence(flow * 0.013), turbulence(flow * 0.015 + 0.41)) - 0.5;
    float curl = 7. * (p.y + 0.27 * uTime) + 4. * drift.y;
    vec2 roll = vec2(sin(curl + 4. * p.x), cos(curl - 3. * p.x));
    vec2 q = p + (drift * 0.36 + roll * 0.087) * (0.28 + 0.84 * drop);
    float side = abs(q.x) - 0.38 - 0.12 * drop;
    float fold = exp(-abs(side) * (13. - 6. * drop));
    float pool = exp(-6. * abs(q.y + 0.37 + 0.14 * cos(4. * q.x))) *
                 (1. - smoothstep(0.28, 0.84, abs(q.x)));
    vec2 steam = (flow + 0.11 * roll + 0.52 * drift) * vec2(0.026, 0.021);
    float ice = turbulence(steam);
    float filigree = turbulence(steam * 1.83 + vec2(0.34, -uTime * 0.004));
    float body = smoothstep(-0.27, 0.23, -p.y) * (1. - drop);
    float mist = (fold * body + 0.78 * pool) * smoothstep(0.11, 0.75, ice);
    float wisp = exp(-20. * abs(ice + 0.21 * filigree - 0.68)) * (body * fold + pool);
    float edge = length(max(abs(p) - vec2(0.337, 0.265), 0.));
    float glow = exp(-9. * edge) * smoothstep(0.24, 0.4, length(p));
    vec3 light = vec3(0.06, 0.51, 1.) * (0.67 * glow + 0.32 * mist);
    light += vec3(0.53, 0.89, 1.) * (0.69 * mist + 0.29 * wisp);
    light /= 1. + 0.48 * light;
  `,
  gate: `
    float r = length(vPoint);
    float a = atan(vPoint.y, vPoint.x + 0.00001);
    float whirl = a + 3.2 * r - uTime * 0.88;
    vec2 spiral = vec2(cos(whirl),sin(whirl)) * 0.022;
    float stream = turbulence(spiral + vec2(r * 0.023, r * 0.046));
    float warp = 0.009 * sin(3. * a + uTime * 1.6) + 0.031 * (stream - 0.5);
    float edge = r + warp - 0.54;
    float fringe = fract(edge * 4. - uTime * 0.68);
    float echo = exp(-42. * abs(fringe - 0.5)) * (1. - smoothstep(0.53, 0.96, r));
    float band = exp(-abs(edge) * 12.);
    vec3 color = mix(vec3(0.52,0.12,1.),vec3(0.07,0.84,1.),0.5 + 0.5 * sin(whirl * 2.));
    vec3 light = color * (band * (stream * 1.34 + 0.08) + echo * 0.85);
    light += vec3(0.97,0.72,1.) * exp(-abs(edge) * 116.);
    light *= smoothstep(0.28, 0.47, r);
  `
};

/**
 * Use view-space planes so a plume still has volume when aimed edge-on.
 * @param kind One of the three atmospheric effects.
 * @param skyUniforms Shared scene clock and periodic noise texture.
 * @param size Full extent in local units.
 */
export function createField(kind, skyUniforms, size) {
  const material = new THREE.ShaderMaterial({
    uniforms: { ...skyUniforms, uBoost: { value: 0 } },
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      varying vec2 vPoint;
      void main() {
        vPoint = uv * 2. - 1.;
        vec4 mv = modelViewMatrix[3];
        mv.xy += position.xy * length(modelViewMatrix[0].xyz);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      uniform float uTime, uBoost;
      uniform sampler2D uCloud;
      float turbulence(vec2 p) {
        return 0.54 * texture2D(uCloud, p).r + 0.29 * texture2D(uCloud, p * 2.12).r
          + 0.17 * texture2D(uCloud, p * 4.37).r;
      }
      void main() {
        float fade = 1. - smoothstep(0.65, 0.97, length(vPoint));
        ${fields[kind]}
        gl_FragColor = vec4(light * (1. + 0.45 * uBoost), fade);
      }
    `
  });
  const plane = new THREE.PlaneGeometry(size, size);
  // Keep the plume vertical around the projected orb as the staff tilts.
  if (kind === "solar") plane.translate(0, size * 0.105, 0);
  const field = new THREE.Mesh(plane, material);
  if (kind === "polar") field.add(_rime(material.uniforms));
  return field;
}

// Unfold six branches from a seed on the page edge, then let the crystal
// break free. One instanced draw keeps the snowfall independent of frame rate.
function _rime(uniforms) {
  const flakes = new THREE.InstancedBufferGeometry().copy(new THREE.PlaneGeometry(2, 2));
  flakes.instanceCount = 26;
  flakes.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 1.7);
  const material = new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      uniform float uTime, uBoost;
      varying vec2 vPoint;
      varying float vLife, vLight;
      void main() {
        float i = float(gl_InstanceID);
        float seed = fract(i * 0.61803 + 0.12);
        // Stagger the large crystals across both covers and the whole fall.
        bool crystal = i < 5.;
        float life = fract(0.25 * uTime + (crystal ? i * 0.2 : i * 0.41421));
        float side = mod(i, 2.) * 2. - 1.;
        float release = smoothstep(0.24, 1., life);
        float phase = i * 5.32 + life * 5.;
        float height = fract(i * 0.32472 + 0.23);
        vec3 p = vec3(side * 0.464, height * 0.62 - 0.095, 0.21);
        p.x += side * ((0.048 + seed * 0.145) * smoothstep(0.,0.27,life)
                    + release * (0.13 + 0.31 * sin(phase)) + 0.054 * sin(phase));
        p.y -= release * (0.91 + 0.4 * height);
        p.z += release * 0.34 * cos(phase);
        vec4 mv = modelViewMatrix * vec4(p,1.);
        float radius = crystal ? 0.086 + 0.029 * seed : 0.012 + 0.014 * seed;
        float angle = release * (i * 0.14 - 2.) + i;
        vec2 corner = mat2(cos(angle), sin(angle), -sin(angle), cos(angle)) * position.xy;
        corner.x *= 1. - 0.41 * abs(sin(phase));
        mv.xy += corner * radius * length(modelViewMatrix[0].xyz);
        vPoint = position.xy;
        vLife = life;
        vLight = (0.62 + 0.22 * sin(phase * 2.) + uBoost * 0.13) * smoothstep(0.,0.18,life)
               * (1. - smoothstep(0.64,1.,life));
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      varying float vLife, vLight;
      void main() {
        float r = length(vPoint);
        float a = mod(atan(vPoint.y,vPoint.x + 0.00001) + 0.523599, 1.047198) - 0.523599;
        vec2 p = vec2(cos(a),abs(sin(a))) * r;
        float branch = abs(p.y - (p.x - 0.45)) + max(0.,p.x - 0.68) * 2.;
        float d = min(p.y, branch);
        float aa = clamp(fwidth(r), 0.045, 0.55);
        float tip = smoothstep(0., 0.26, vLife) * 0.94;
        float ice = (1. - smoothstep(0.02, 0.045 + aa, d)) * (1. - smoothstep(tip - aa, tip, r));
        vec3 light = vec3(0.74,0.95,1.) * ice + vec3(0.08,0.36,0.72) * exp(-6. * r * r);
        gl_FragColor = vec4(light, vLight);
      }
    `
  });
  return new THREE.Mesh(flakes, material);
}

// The cut starts at the jewel and closes near the tip. Project the tangent
// before widening the strip so even an edge-on view keeps the hairline edge.
function _moonWake(uniforms, skyShader, length) {
  const strip = new THREE.PlaneGeometry(1, 1, 1, 144);
  strip.boundingSphere = new THREE.Sphere(new THREE.Vector3(0, length / 2, 0), length);
  const material = new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    premultipliedAlpha: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    vertexShader: `
      uniform float uTime, uBoost;
      uniform vec3 uWake; // charge, angular phase, sheath flash
      varying vec2 vRibbon;
      varying vec3 vRay;
      varying float vNear;

      vec3 path(float t) {
        float arc = 7.15 * t - 0.41 + 0.23 * sin(1.2 * uTime - t * 3.);
        arc += (t - 0.5) * 3.8 * uWake.x - uWake.y;
        float bow = sin(t * 3.141593);
        float radius = (0.63 + 0.055 * sin(2. * uTime - 6. * t)) * bow;
        radius *= (1. - 0.23 * uWake.x) * (1. - 0.86 * uWake.z);
        return vec3(-sin(arc) * radius, (0.11 + 0.84 * t) * ${length}, -cos(arc) * radius * (0.62 + 0.28 * uWake.x));
      }

      void main() {
        float t = uv.y;
        vec3 p = path(t);
        vec3 tangent = mat3(modelViewMatrix) * (path(t + 0.002) - path(t - 0.002));
        vec2 lateral = normalize(vec2(tangent.y, -tangent.x) + 1e-7);
        vec4 mv = modelViewMatrix * vec4(p, 1.);
        float x = 2. * uv.x - 1.;
        // Tight bends need a narrower strip to avoid folding its inside edge.
        float width = 0.11 + 0.06 * abs(cos(6.283185 * t));
        mv.xy += lateral * (width * x * length(modelViewMatrix[0].xyz));
        vNear = dot(normalize(vec3(modelViewMatrix[0].z,modelViewMatrix[1].z,modelViewMatrix[2].z)),vec3(p.x,0.,p.z));
        vRibbon = vec2(x, t);
        vec3 ray = (modelMatrix * vec4(p, 1.)).xyz - cameraPosition;
        vRay = normalize(ray) + normalize(modelMatrix[0].xyz) * (0.47 + x * 0.42 + 0.12 * uBoost);
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform float uBoost;
      uniform vec3 uWake;
      varying vec2 vRibbon;
      varying vec3 vRay;
      varying float vNear;
      ${skyShader}
      void main() {
        float x = vRibbon.x;
        float t = vRibbon.y;
        float sweep = 0.5 + 0.5 * cos(10. * t - 2.1 * uTime - 2. * uWake.y);
        float fade = smoothstep(0., 0.14, min(t,1. - t));
        float taper = abs(sin(6.283185 * t)) * fade;
        float front = smoothstep(-0.15, 0.16, vNear);
        float width = taper * (0.24 + 0.16 * sweep);
        float aa = clamp(fwidth(x), 0.018, 0.28);
        float d = abs(x + width * 0.58);
        float edge = 1. - smoothstep(0., aa + 0.031, d);
        float veil = 1. - smoothstep(width, width + aa, abs(x));
        float flow = texture2D(uCloud, vec2(x * 0.029, t * 0.058 - uTime * 0.022)).r;
        float split = abs(x - width * (1.34 + 0.38 * flow));
        float echo = (1. - smoothstep(0., aa + 0.022, split)) * taper * smoothstep(0.25, 0.67, flow);
        vec3 tint = mix(vec3(0.44,0.28,1.),vec3(0.05,0.97,0.93),front);
        float pulse = exp(-48. * abs(t - fract(uTime * 0.27)));
        // A short white crest and a longer cyan tail travel from guard to tip.
        float lead = fract(uWake.y / 6.283185) * 1.3 - 0.03 - t;
        float crest = exp(-abs(lead) * (lead > 0. ? 9. : 58.)) * uWake.x;
        float focus = exp(-45. * abs(t - 0.5));
        vec3 light = tint * (exp(-6. * d) * (0.22 + 0.46 * pulse) + 0.48 * echo);
        light += mix(tint,vec3(1.),0.48) * edge * (0.58 + 0.4 * sweep + 0.54 * pulse);
        light += vec3(0.68,0.93,1.) * (0.31 * focus + 0.58 * pulse) * exp(-6. * abs(x));
        light += (vec3(0.28, 0.89, 1.) * exp(-4. * d) + vec3(0.95, 1., 1.) * edge)
               * (1.45 * crest + 0.21 * uWake.x + 0.75 * uWake.z);
        float opacity = veil * taper * 0.29;
        vec3 slit = skyColor(normalize(vRay)) * vec3(0.62, 0.74, 1.44);
        float brightness = fade * (0.49 + 0.32 * front + 0.14 * uBoost);
        gl_FragColor = vec4(slit * opacity + light * brightness, opacity);
      }
    `
  });
  return new THREE.Mesh(strip, material);
}

function _inlay(points, depth) {
  return _relief(new THREE.Shape(points.map(([x, y]) => new THREE.Vector2(x, y))), depth);
}

function _relief(shape, depth) {
  const bevel = Math.min(0.005, depth / 4);
  return new THREE.ExtrudeGeometry(shape, {
    depth, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 2, curveSegments: 16
  }).translate(0, 0, -depth / 2);
}

function _curve(points, radius) {
  const path = new THREE.CatmullRomCurve3(points.map(([x, y, z]) => new THREE.Vector3(x, y, z)));
  return new THREE.TubeGeometry(path, 24, radius, 6);
}

function _jewel(x, y, z) {
  return new THREE.OctahedronGeometry(1).scale(x, y, z);
}

function _paint(geometry, hex) {
  const geo = geometry.index ? geometry.toNonIndexed() : geometry;
  const color = new THREE.Color(hex);
  const colors = new Float32Array(geo.attributes.position.count * 3);
  for (let i = 0; i < colors.length; i += 3) color.toArray(colors, i);
  geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  geo.deleteAttribute("uv");
  return geo;
}

// One draw per moving part. Vertex colors keep the enamel separate from the metal trim.
const enamel = new THREE.MeshStandardMaterial({
  vertexColors: true, metalness: 0.48, roughness: 0.27, envMapIntensity: 1.65, side: THREE.DoubleSide
});

const luminous = new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.DoubleSide });
const iceGlass = new THREE.MeshPhysicalMaterial({
  vertexColors: true, transparent: true, opacity: 0.86, roughness: 0.09, metalness: 0.16,
  emissive: 0x1465b7, emissiveIntensity: 0.7, clearcoat: 1, iridescence: 0.55, envMapIntensity: 2.2
});

function _mount(parent, parts, material = enamel) {
  parent.add(new THREE.Mesh(mergeGeometries(parts), material));
}
