import * as THREE from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";

const forward = new THREE.Vector3(0, 1, 0);
const normal = new THREE.Vector3(0, 0, 1);
const sun = new THREE.SphereGeometry(0.265, 32, 24);
const corona = new THREE.SphereGeometry(0.366, 36, 24);
const frostRing = new THREE.RingGeometry(0.29, 0.36, 6).rotateX(Math.PI / 2);
const lance = _cutLance();
const plume = new THREE.CylinderGeometry(1, 1, 1, 32, 24, true).translate(0, -0.5, 0);
const glyph = new THREE.PlaneGeometry(2, 2);

/**
 * Retain materials between volleys to keep the shader programs resident.
 * @param makeFxPool The scene's capped pool factory.
 * @param textures Shared particle maps used for atmospheric scattering.
 */
export function createProjectileEffects(makeFxPool, textures) {
  const shots = makeFxPool(12, () => _makeShot(textures), ({ obj }) => {
    for (const mesh of obj.children) mesh.material.dispose();
  });
  const seals = makeFxPool(12, _makeSeal, (mesh) => mesh.material.dispose());

  function createProjectile(kind, origin, direction, scale = 1) {
    const ice = kind === "iceBolt";
    const speed = ice ? 15.2 + Math.random() * 2.4 : 12.2 + Math.random() * 2;
    const slot = shots.acquire();
    const { obj, head, wake, uniforms, glow, glint, shell } = slot;
    obj.position.copy(origin);
    obj.quaternion.setFromUnitVectors(forward, direction);
    obj.scale.setScalar(scale);
    head.geometry = ice ? lance : sun;
    head.rotation.y = 0;
    shell.geometry = ice ? frostRing : corona;
    shell.rotation.y = 0;
    glow.material.map = ice ? textures.mist : textures.flame;
    glow.material.color.setHex(ice ? 0x56caff : 0xffbf6a);
    glint.visible = ice;
    uniforms.uIce.value = ice;
    uniforms.uTime.value = 0;
    uniforms.uFade.value = 1;
    return {
      kind, obj, head, wake, uniforms, glow, glint, shell, speed, dir: direction,
      recycle: () => shots.release(slot),
      vx: direction.x * speed, vy: direction.y * speed, vz: direction.z * speed,
      maxLife: ice ? 0.62 + Math.random() * 0.12 : 0.64 + Math.random() * 0.1,
      life: 0, trailAccum: 0
    };
  }

  function createSeal(kind, position, axis, radius, impact) {
    const obj = seals.acquire();
    const mat = obj.material;
    mat.uniforms.uIce.value = kind === "iceBolt";
    mat.uniforms.uImpact.value = impact;
    mat.uniforms.uProgress.value = 0;
    obj.position.copy(position);
    obj.quaternion.setFromUnitVectors(normal, axis);
    obj.scale.setScalar(radius * (impact ? 0.09 : 0.56));
    const drift = impact ? 0 : 0.8;
    return {
      kind: "seal", obj, mat, radius, impact,
      recycle: () => seals.release(obj),
      vx: axis.x * drift, vy: axis.y * drift, vz: axis.z * drift,
      life: 0, maxLife: impact ? 0.36 : 0.28
    };
  }

  return { createProjectile, createSeal };
}

// The head and wake share a clock along local +Y. The wake grows only as
// far behind the head as the shot has actually traveled from the muzzle.
function _makeShot(textures) {
  const obj = new THREE.Group();
  const uniforms = {
    uIce: { value: false },
    uTime: { value: 0 },
    uNoise: { value: textures.noise },
    uFade: { value: 1 }
  };
  const head = new THREE.Mesh(sun, new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    vertexShader: `
      varying vec3 vPoint;
      varying vec3 vNormalView;
      varying vec3 vEye;
      void main() {
        vPoint = position;
        vNormalView = normalMatrix * normal;
        vec4 mv = modelViewMatrix * vec4(position, 1.);
        vEye = -mv.xyz;
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform bool uIce;
      uniform float uTime, uFade;
      uniform sampler2D uNoise;
      varying vec3 vPoint;
      varying vec3 vNormalView;
      varying vec3 vEye;
      void main() {
        vec3 n = normalize(vNormalView);
        float edge = 1. - clamp(dot(n, normalize(vEye)), 0., 1.);
        vec3 col;
        if (uIce) {
          float facet = dot(n, vec3(-.44, .75, .48)) * .5 + .5;
          vec2 uv = vec2(vPoint.x + vPoint.z, vPoint.y) * vec2(.058, .026);
          float inclusions = texture2D(uNoise, uv + facet * .08).r;
          float vein = abs(fract(1.7 * vPoint.y + .7 * facet + 2. * uTime + inclusions * .32) - .5);
          float spine = exp(-24. * abs(vPoint.x - vPoint.z * .45));
          col = mix(vec3(.055,.18,.53), vec3(.25,.78,.96), facet);
          col += vec3(.8,1.,1.) * (smoothstep(.76,.84,facet) * .64
               + smoothstep(.57,.96,edge) + (1. - smoothstep(.015,.06,vein)) * .36);
          col *= .58 + .53 * inclusions;
          col += vec3(.28,.65,.95) * spine * .82;
          col = mix(col, vec3(.94,1.,1.), smoothstep(.61,1.26,vPoint.y));
        } else {
          vec3 q = vPoint * 13.;
          float folds = sin(q.x + sin(q.z + 8. * uTime)) * cos(q.y - 7. * uTime);
          float veins = sin(3. * (q.y + folds) - 13. * uTime + q.z);
          float ember = texture2D(uNoise, q.xy * .005 + vec2(.003 * folds, uTime * .018)).r;
          float surface = .47 - .47 * edge + .19 * folds + .33 * vPoint.y + .11 * veins + .23 * ember;
          col = mix(vec3(.94,.11,.015), vec3(1.,.61,.045), smoothstep(.12,.36,surface));
          col = mix(col, vec3(1.,1.,.85), smoothstep(.49,.65,surface));
          col += vec3(.75,.83,.43) * smoothstep(.66,.93,edge);
        }
        gl_FragColor = vec4(col, uFade * (uIce ? .89 : 1.));
      }
    `
  }));
  const shell = new THREE.Mesh(corona, new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      uniform bool uIce;
      uniform float uTime;
      varying vec3 vPoint;
      varying float vEdge;
      void main() {
        vPoint = position;
        vec3 p = position;
        if (!uIce) {
          float bend = sin(17. * p.y + uTime * 13. + sin(p.z * 15.));
          float tongue = sin(p.x * 21. + p.z * 13. + bend);
          p *= 1. + .065 * tongue;
          p.y -= max(-p.y, 0.) * (.6 + .5 * tongue);
        }
        vec4 mv = modelViewMatrix * vec4(p, 1.);
        vEdge = 1. - abs(dot(normalize(normalMatrix * normal), normalize(mv.xyz)));
        gl_Position = projectionMatrix * mv;
      }
    `,
    fragmentShader: `
      uniform bool uIce;
      uniform float uTime, uFade;
      varying vec3 vPoint;
      varying float vEdge;
      void main() {
        if (uIce) {
          float rim = smoothstep(.3,.35,length(vPoint.xz));
          gl_FragColor = vec4(mix(vec3(.08,.51,1.),vec3(.86,1.,1.),rim), .88 * uFade);
        } else {
          vec3 q = vPoint * 17.;
          float heat = .5 + .5 * sin(q.y + 13. * uTime + sin(q.x + cos(q.z * 2.)));
          vec3 col = mix(vec3(1.,.12,.025),vec3(1.,.76,.18),heat);
          gl_FragColor = vec4(col, (.045 + .23 * heat + .38 * vEdge) * uFade);
        }
      }
    `
  }));
  const glow = _halo(textures.mist, 0x56caff, 1.9);
  const glint = _halo(textures.frost, 0xd8f6ff, 1.68);
  const wake = new THREE.Mesh(plume, new THREE.ShaderMaterial({
    uniforms,
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      uniform bool uIce;
      uniform float uTime;
      varying vec2 vUv;
      void main() {
        vUv = uv;
        vec3 p = position;
        float d = -p.y;
        float a = uv.x * 6.2831853;
        float swell = sin(d * 3.141593);
        float ripple = sin(a * 3. + d * 13. - uTime * 22.);
        float radius = uIce ? .28 + .11 * swell : .325 + .14 * swell + .069 * ripple;
        p.xz *= radius * (1. - d * .86);
        gl_Position = projectionMatrix * modelViewMatrix * vec4(p,1.);
      }
    `,
    fragmentShader: `
      uniform bool uIce;
      uniform float uTime, uFade;
      uniform sampler2D uNoise;
      varying vec2 vUv;
      void main() {
        float a = vUv.x * 6.2831853;
        float d = 1. - vUv.y;
        float phase = d * 15. - uTime * 24.;
        vec2 flow = vec2(cos(a), sin(a)) * .012 + vec2(d * .041 - .076 * uTime, .02 * d);
        float noise = texture2D(uNoise, flow).r * .7 + texture2D(uNoise, flow * 2.65).r * .3;
        float curl = a * 3. + phase + 2.4 * (noise - .5);
        float band = .5 + .5 * cos(curl + .88 * sin(a * 5. - phase));
        float hot = smoothstep(.57,.95,band);
        vec3 col;
        float intensity;
        if (uIce) {
          float thread = smoothstep(-.28,.97,cos(a * 4. + d * 17. - 24. * uTime));
          float fog = smoothstep(.18,.67,noise);
          col = mix(vec3(.04,.46,.96), vec3(.69,.96,1.), thread * .6 + vUv.y * .4);
          intensity = .035 + .23 * thread + .19 * fog;
        } else {
          col = mix(vec3(1.,.16,.01), vec3(1.,.81,.26), hot * vUv.y);
          float burn = smoothstep(.11, .26, noise + .23 * hot - d * .72);
          intensity = (.12 + .49 * hot + .18 * band) * burn;
        }
        gl_FragColor = vec4(col, intensity * smoothstep(.0,.8,vUv.y) * uFade);
      }
    `
  }));
  obj.add(head, shell, wake, glow, glint);
  return { obj, head, wake, uniforms, glow, glint, shell };
}

function _halo(map, color, size) {
  const sprite = new THREE.Sprite(new THREE.SpriteMaterial({
    map, color, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending
  }));
  sprite.scale.set(size, size, 1);
  return sprite;
}

// At impact the markings from the muzzle seal rupture outwards into
// either a fluted sun or six branching crystal fractures.
function _makeSeal() {
  const mat = new THREE.ShaderMaterial({
    uniforms: {
      uIce: { value: false },
      uImpact: { value: false },
      uProgress: { value: 0 }
    },
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    forceSinglePass: true,
    blending: THREE.AdditiveBlending,
    vertexShader: `
      varying vec2 vPoint;
      void main() {
        vPoint = position.xy;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.);
      }
    `,
    fragmentShader: `
      varying vec2 vPoint;
      uniform bool uIce, uImpact;
      uniform float uProgress;
      float line(float d, float halfWidth, float aa) {
        return 1. - smoothstep(halfWidth, halfWidth + aa, abs(d));
      }
      void main() {
        float p = uProgress;
        float r = length(vPoint);
        float aa = max(fwidth(r), .001);
        float a = atan(vPoint.y, vPoint.x + .00001);
        float sector = uIce ? 1.04719755 : .52359878;
        float angle = mod(a + .5 * sector, sector) - .5 * sector;
        vec2 q = vec2(cos(angle), abs(sin(angle))) * r;
        float radius = uIce ? q.x : r;
        float hoop = line(radius - .68, .01, aa);
        float ticks = step(.35,cos(48. * a)) * line(radius - .74, .022, aa);
        float ray = line(q.y, max(0., (.96 - q.x) * .047), aa) * (1. - smoothstep(.91, .96, q.x));
        float branches = line(q.y - abs(q.x - .43) * .76, .009, aa)
          * smoothstep(.41,.47,q.x) * (1. - smoothstep(.6,.64,q.x));
        float flare = line(q.y + abs(q.x - .69) * .31, .052, aa);
        float pattern = uIce ? ray + branches : flare + ray * .65;
        float pulse = 1. - smoothstep(.03,.46,p);
        float energy;
        if (uImpact) {
          float wave = line(radius - .78, .008 + .04 * pulse, aa);
          energy = pattern * smoothstep(.48 * p, .48 * p + .08,r)
             + wave * (.4 + .25 * cos(a * 18.)) + pulse * exp(-4. * r) * 2.2;
        } else {
          energy = hoop + .75 * ticks + line(radius - .38, .009, aa)
             + pattern * smoothstep(.25,.36,r);
        }
        vec3 base = uIce ? vec3(.08,.58,1.) : vec3(1.,.26,.02);
        vec3 hot = uIce ? vec3(.78,1.,1.) : vec3(1.,.96,.52);
        vec3 color = mix(base, hot, clamp(energy - .25 + .22 * pulse, 0., 1.));
        gl_FragColor = vec4(color, energy * (1. - p) * (1. - smoothstep(.94,1.,r)));
      }
    `
  });
  return new THREE.Mesh(glyph, mat);
}

// A single faceted mesh keeps a five-lance volley to five head draws.
function _cutLance() {
  const crystal = new THREE.OctahedronGeometry(1);
  const parts = [crystal.clone().scale(0.19, 1.02, 0.19).translate(0, 0.31, 0)];
  for (let i = 0; i < 6; i++) {
    parts.push(crystal.clone().scale(0.068, 0.43, 0.068).rotateZ(0.39)
      .translate(0.145, -0.12, 0).rotateY(i * Math.PI / 3));
  }
  return mergeGeometries(parts);
}
