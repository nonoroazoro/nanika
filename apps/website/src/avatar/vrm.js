import { stepCriticallyDamped } from "../camera/motion.js";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { VRMLoaderPlugin, VRMUtils } from "@pixiv/three-vrm";
import {
  VRMAnimationLoaderPlugin,
  VRMLookAtQuaternionProxy,
  createVRMAnimationClip
} from "@pixiv/three-vrm-animation";

/**
 * Animate Nanika's VRM with retargeted clips, procedural gaze and spring bones.
 */
export function createNanikaVrm(THREE, { modelUrl, onLoaded, onError, reducedMotion = false } = {}) {
  const root = new THREE.Group();

  const hitMesh = new THREE.Mesh(
    new THREE.CapsuleGeometry(0.92, 2.3, 8, 16),
    new THREE.MeshBasicMaterial({ visible: false })
  );
  hitMesh.position.set(0, 0.05, 0);
  root.add(hitMesh);

  const reveal = { value: reducedMotion ? 1 : 0 };
  const dissolve = { value: 0 };
  const worldToRoot = { value: new THREE.Matrix4() };

  // Work in the avatar's frame after skinning, including MToon outlines.
  function bindReveal(scene) {
    const materials = new Set();
    scene.traverse((node) => {
      if (!node.isMesh) return;
      if (Array.isArray(node.material)) node.material.forEach((mat) => materials.add(mat));
      else materials.add(node.material);
    });
    for (const mat of materials) {
      const compile = mat.onBeforeCompile;
      mat.onBeforeCompile = function (shader, renderer) {
        compile.call(this, shader, renderer);
        shader.uniforms.uReveal = reveal;
        shader.uniforms.uDissolve = dissolve;
        shader.uniforms.uWorldToRoot = worldToRoot;
        shader.vertexShader = `uniform mat4 uWorldToRoot;
          varying vec3 vBody;
          ` + shader.vertexShader.replace("#include <project_vertex>", `
            #include <project_vertex>
            vBody = (uWorldToRoot * modelMatrix * vec4(transformed, 1.0)).xyz;
          `);
        shader.fragmentShader = `uniform float uReveal;
          uniform float uDissolve;
          varying vec3 vBody;
          ` + shader.fragmentShader.replace(/}\s*$/, `
            if (uReveal < 1.0) {
              float wave = 0.10 * sin(7.0 * vBody.x + 3.0 * uReveal)
                         + 0.045 * sin(17.0 * vBody.z - 12.0 * vBody.x);
              float depthInVeil = mix(-2.45, 2.95, uReveal) - vBody.y + wave;
              float silhouette = smoothstep(0.0, 0.20, uReveal);
              float coverage = max(silhouette, smoothstep(0.0, 0.56, depthInVeil));
              float grain = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.00584))));
              if (coverage <= grain) discard;
              vec3 light = mix(vec3(0.56, 0.86, 1.0), vec3(0.91, 0.76, 1.0), smoothstep(-0.5, 0.5, vBody.x));
              vec3 shade = vec3(0.085, 0.115, 0.26) + gl_FragColor.rgb * 0.24;
              vec3 veil = mix(shade, light * (0.74 + 0.26 * gl_FragColor.rgb), smoothstep(-0.74, 0.12, depthInVeil));
              gl_FragColor.rgb = mix(veil, gl_FragColor.rgb, smoothstep(0.12, 0.90, depthInVeil));
            }
            if (uDissolve > 0.0) {
              // Quantize in skinned body space so the glitter follows hair and fabric
              // across a camera move. All materials share the same moving boundary.
              vec3 cell = floor(vBody * vec3(32.0, 51.0, 32.0));
              vec3 h = fract(cell * vec3(0.1031, 0.11369, 0.13787));
              h += dot(h, h.yzx + 19.19);
              float seed = fract((h.x + h.y) * h.z);
              float swirl = sin(5.3 * vBody.x + 3.2 * vBody.z + 7.0 * uDissolve);
              float sweep = vBody.y + 0.145 * swirl + 0.06 * sin(13.0 * vBody.z - 8.0 * vBody.x);
              float rim = sweep - mix(-2.87, 2.85, uDissolve);
              if (rim + 0.55 * (seed - 0.5) < 0.0 || uDissolve >= 1.0) discard;
              vec3 aurora = mix(vec3(0.49, 0.23, 1.0), vec3(0.16, 0.91, 1.0), 0.5 + 0.5 * swirl);
              float core = 1.0 - smoothstep(0.0, 0.17, abs(rim - 0.12 + 0.09 * seed));
              vec3 luminous = aurora * (0.74 + 0.35 * seed) + vec3(0.58, 0.73, 1.0) * core;
              luminous += step(0.95, seed) * (1.0 - smoothstep(0.0, 0.52, rim)) * 0.75;
              gl_FragColor.rgb = mix(luminous, gl_FragColor.rgb, smoothstep(0.14, 0.61, rim));
            }
          }
        `);
      };
    }
  }

  let vrm = null;
  let mixer = null;
  let ready = false;

  const actions = {};
  let currentActionKey = null;

  const poseBones = [];
  let blendTime = 0;
  let blendDuration = 0;
  let eyeYaw = 0;
  let eyePitch = 0;

  const exprState = {
    mode: "idle", // "idle" | "blink" | "happy" | "flustered" | "battleSlash" | "spellCast" | "resting"
    happy: 0,
    blink: 0,
    surprised: 0,
    angry: 0,
    aa: 0,
    oh: 0
  };

  /* EyesAlive gaze controller: saccade deadzone, idle release, reflex blink & head-neck lag */
  const gaze = {
    elapsed: 0,
    priority: "cursor",
    lastCursorMoveAt: 0,
    rawTarget: new THREE.Vector3(0, 0.9, 6),
    fixationTarget: new THREE.Vector3(0, 0.9, 6),
    prevFixation: new THREE.Vector3(0, 0.9, 6),
    microOffset: new THREE.Vector3(),
    nextMicroAt: 1.4,
    idleOffset: new THREE.Vector3(),
    nextIdleAt: 2.6,
    gazeBlinkUntil: 0,
    lastGazeBlinkAt: -2,
    headYaw: 0,
    headYawVel: 0,
    headPitch: 0,
    headPitchVel: 0,
    headRoll: 0,
    headRollVel: 0,
    aimPitch: 0,
    aimPitchVel: 0
  };

  const _headWorldPos = new THREE.Vector3();
  const _localDir = new THREE.Vector3();
  const _rootQuat = new THREE.Quaternion();
  const _headPose = new THREE.Quaternion();
  const _qAdd = new THREE.Quaternion();
  const _eAdd = new THREE.Euler(0, 0, 0, "YXZ");
  const ADDITIVE_BONES = [
    "hips",
    "spine",
    "upperChest",
    "neck",
    "head",
    "leftUpperArm",
    "rightUpperArm",
    "leftLowerArm",
    "rightLowerArm",
    "leftHand",
    "rightHand",
    "leftUpperLeg",
    "rightUpperLeg",
    "leftLowerLeg",
    "rightLowerLeg",
    "leftFoot",
    "rightFoot"
  ];
  const _savedBoneQuats = Object.fromEntries(ADDITIVE_BONES.map((b) => [b, new THREE.Quaternion()]));
  let _hasSavedBones = false;
  const _desiredTarget = new THREE.Vector3();
  const _eyeAimTarget = new THREE.Vector3();
  const _prevRootPos = new THREE.Vector3();
  const _curRootPos = new THREE.Vector3();
  const _rootWorld = new THREE.Vector3();
  const _idleForward = new THREE.Vector3();
  let _hasPrevRootPos = false;

  /**
   * Keeps hips root translation horizontally centered while retaining gentle vertical bounce.
   */
  function normalizeClipHips(clip, restHipsPos) {
    for (const track of clip.tracks) {
      if (!track.name.endsWith(".position") || !restHipsPos) continue;
      const values = track.values;
      if (values.length < 3) continue;
      const baseY = values[1];
      for (let i = 0; i < values.length; i += 3) {
        values[i] = restHipsPos.x;
        values[i + 1] = restHipsPos.y + (values[i + 1] - baseY) * 0.35;
        values[i + 2] = restHipsPos.z;
      }
    }
    return clip;
  }

  function _sampleTrackAt(track, stride, tSec) {
    const times = track.times;
    const vals = track.values;
    const n = times.length;
    if (n === 0) return [];
    if (tSec <= times[0]) return Array.from(vals.slice(0, stride));
    if (tSec >= times[n - 1]) return Array.from(vals.slice((n - 1) * stride, n * stride));
    let hi = 1;
    while (hi < n && times[hi] < tSec) hi++;
    const lo = hi - 1;
    const span = Math.max(times[hi] - times[lo], 1e-6);
    const alpha = (tSec - times[lo]) / span;
    if (stride === 4) {
      const qa = new THREE.Quaternion(vals[lo * 4], vals[lo * 4 + 1], vals[lo * 4 + 2], vals[lo * 4 + 3]);
      const qb = new THREE.Quaternion(vals[hi * 4], vals[hi * 4 + 1], vals[hi * 4 + 2], vals[hi * 4 + 3]);
      qa.slerp(qb, alpha);
      return [qa.x, qa.y, qa.z, qa.w];
    }
    const out = [];
    for (let k = 0; k < stride; k++) {
      out.push(THREE.MathUtils.lerp(vals[lo * stride + k], vals[hi * stride + k], alpha));
    }
    return out;
  }

  /**
   * Slices a VRMA AnimationClip to [startSec, endSec] and rebases times to 0.
   */
  function sliceAnimationClip(clip, startSec, endSec, name) {
    const s = Math.max(0, startSec);
    const e = Math.max(s + 0.05, Math.min(clip.duration, endSec));
    const tracks = [];
    for (const track of clip.tracks) {
      const stride = track.getValueSize();
      const newTimes = [];
      const newVals = [];
      const times = track.times;
      const vals = track.values;

      newTimes.push(0);
      newVals.push(..._sampleTrackAt(track, stride, s));

      for (let i = 0; i < times.length; i++) {
        const t = times[i];
        if (t > s + 1e-4 && t < e - 1e-4) {
          newTimes.push(t - s);
          for (let k = 0; k < stride; k++) newVals.push(vals[i * stride + k]);
        }
      }

      newTimes.push(e - s);
      newVals.push(..._sampleTrackAt(track, stride, e));

      const TrackCtor = track.constructor;
      tracks.push(new TrackCtor(track.name, newTimes, newVals));
    }
    return new THREE.AnimationClip(name, e - s, tracks);
  }

  /* Organic variable-cadence spell scheduler + additive spine impulse */
  const combat = {
    torque: 0,
    torqueVel: 0,
    lunge: 0,
    lungeVel: 0
  };

  /* Sword Saint low-hover flight posture spring when gliding with Nocturne Edge */
  const glide = {
    mix: 0,
    mixVel: 0,
    speed: 0,
    speedVel: 0
  };

  /* Peaceful resting posture spring when mana is depleted */
  const rest = {
    mix: 0,
    mixVel: 0
  };
  const balance = { lift: 0, liftVel: 0 };
  const arms = ["left", "right"].map((side, i) => ({
    side: i === 0 ? 1 : -1,
    upper: side + "UpperArm",
    forearm: side + "LowerArm",
    hand: side + "Hand",
    reach: 0, speed: 0, elbow: 0, wrist: 0
  }));

  function bindMotionGltf(specKey, gltf, targetVrm, targetMixer, restHipsPos) {
    const vrmAnim = gltf?.userData?.vrmAnimations?.[0];
    if (!vrmAnim || !targetMixer || !targetVrm) return;
    const rawClip = normalizeClipHips(createVRMAnimationClip(vrmAnim, targetVrm), restHipsPos);
    if (specKey === "cast") {
      const castClip = sliceAnimationClip(rawClip, 0.0, 0.48, "castA");
      const actCast = targetMixer.clipAction(castClip);
      actCast.setLoop(THREE.LoopOnce, 1);
      actCast.clampWhenFinished = true;
      actions.castA = actCast;
    } else {
      const action = targetMixer.clipAction(rawClip);
      action.setLoop(THREE.LoopRepeat, Infinity);
      actions[specKey] = action;
    }
  }

  function transitionTo(nextKey, fadeSec = 0.28, timeScale = 1.0, forceRestart = false) {
    const next = actions[nextKey];
    if (!next) return false;
    if (!forceRestart && currentActionKey === nextKey) return false;
    // Snapshot the displayed base pose even when a cast interrupts its own blend.
    for (const bone of poseBones) {
      bone.from.copy(bone.node.quaternion);
      bone.fromPos.copy(bone.node.position);
    }
    blendTime = 0;
    blendDuration = fadeSec;
    actions[currentActionKey].stop();
    next.reset().setEffectiveTimeScale(timeScale).play();
    currentActionKey = nextKey;
    return true;
  }

  const vrmLoader = new GLTFLoader();
  vrmLoader.register((parser) => new VRMLoaderPlugin(parser));
  const vrmaLoader = new GLTFLoader();
  vrmaLoader.register((parser) => new VRMAnimationLoaderPlugin(parser));

  const castMotion = vrmaLoader.loadAsync("./assets/models/motions/spell-shoot.vrma")
    .catch((err) => {
      console.warn("Failed to load cast motion:", err);
      return null;
    });

  Promise.all([
    vrmLoader.loadAsync(modelUrl),
    vrmaLoader.loadAsync("./assets/models/motions/idle-loop.vrma")
  ])
    .then(([gltf, idleGltf]) => {
      const loadedVrm = gltf.userData.vrm;
      if (!loadedVrm) throw new Error("Missing VRM model");

      VRMUtils.removeUnnecessaryVertices(gltf.scene);
      if (typeof VRMUtils.combineSkeletons === "function") {
        VRMUtils.combineSkeletons(gltf.scene);
      }
      VRMUtils.rotateVRM0(loadedVrm);

      loadedVrm.scene.traverse((obj) => {
        obj.frustumCulled = false;
      });

      loadedVrm.scene.updateMatrixWorld(true);
      const box = new THREE.Box3().setFromObject(loadedVrm.scene);
      const size = new THREE.Vector3();
      const center = new THREE.Vector3();
      box.getSize(size);
      box.getCenter(center);

      const baseScaleFactor = 4.1 / Math.max(size.y, 0.5);
      const wrapper = new THREE.Group();
      wrapper.scale.setScalar(baseScaleFactor);
      loadedVrm.scene.position.set(-center.x, -center.y, -center.z);
      wrapper.add(loadedVrm.scene);
      root.add(wrapper);
      bindReveal(loadedVrm.scene);

      if (loadedVrm.lookAt) {
        loadedVrm.lookAt.autoUpdate = false;
        const lookAtProxy = new VRMLookAtQuaternionProxy(loadedVrm.lookAt);
        lookAtProxy.name = "VRMLookAtQuaternionProxy";
        loadedVrm.scene.add(lookAtProxy);
      }

      const hipsNode = loadedVrm.humanoid?.getNormalizedBoneNode("hips");
      const restHipsPos = hipsNode ? hipsNode.position.clone() : null;

      for (const { node } of Object.values(loadedVrm.humanoid.normalizedHumanBones)) {
        poseBones.push({
          node,
          from: node.quaternion.clone(),
          raw: node.quaternion.clone(),
          fromPos: node.position.clone(),
          rawPos: node.position.clone()
        });
      }
      mixer = new THREE.AnimationMixer(loadedVrm.scene);
      bindMotionGltf("idle", idleGltf, loadedVrm, mixer, restHipsPos);
      if (!actions.idle) throw new Error("Missing idle animation");
      actions.idle.play();
      currentActionKey = "idle";

      castMotion.then((motion) => {
        if (motion) bindMotionGltf("cast", motion, loadedVrm, mixer, restHipsPos);
      }).catch((error) => console.warn("Could not bind cast motion", error));

      /* Warm up one animated pose frame before any reveal frame renders (eliminates T-pose flash!) */
      mixer.update(0.016);
      loadedVrm.update(0.016);

      vrm = loadedVrm;
      ready = true;

      if (typeof onLoaded === "function") {
        onLoaded(loadedVrm);
      }
    })
    .catch((err) => {
      console.error("Failed to load VRM:", err);
      if (typeof onError === "function") {
        onError(err);
      }
    });

  function setLookTarget(worldVec3, opts = {}) {
    const priority = opts.priority || "cursor";
    if (priority === "cursor" && worldVec3.distanceToSquared(gaze.rawTarget) > 0.0025) {
      gaze.lastCursorMoveAt = gaze.elapsed;
    }
    gaze.rawTarget.copy(worldVec3);
    gaze.priority = priority;
  }

  // Level the authored pose in avatar space. Keep the counter-turn against
  // the shoulders, then layer the live gaze on top without damping it.
  function _balanceHead() {
    const head = vrm.humanoid.getNormalizedBoneNode("head");
    _headPose.copy(head.quaternion);
    for (let parent = head.parent; parent && parent !== vrm.scene; parent = parent.parent) {
      _headPose.premultiply(parent.quaternion);
    }
    _eAdd.setFromQuaternion(_headPose, "YXZ");
    _eAdd.x *= 0.6;
    _eAdd.z *= 0.45;
    _qAdd.setFromEuler(_eAdd);
    head.quaternion.multiply(_headPose.invert()).multiply(_qAdd);
  }

  function _applyAdditiveBoneEuler(humanoid, boneName, pitch, yaw, roll) {
    const bone = humanoid?.getNormalizedBoneNode(boneName);
    if (!bone) return;
    _eAdd.set(pitch, yaw, roll, "YXZ");
    _qAdd.setFromEuler(_eAdd);
    bone.quaternion.multiply(_qAdd);
  }

  function _applyParentAdditiveBoneEuler(humanoid, boneName, pitch, yaw, roll) {
    const bone = humanoid?.getNormalizedBoneNode(boneName);
    if (!bone) return;
    _eAdd.set(pitch, yaw, roll, "YXZ");
    _qAdd.setFromEuler(_eAdd);
    bone.quaternion.premultiply(_qAdd);
  }

  function _balanceArms(lateralSpeed, verticalSpeed, pitchSign, dt) {
    const bank = Math.tanh(lateralSpeed / 5);
    const rise = Math.tanh(verticalSpeed / 4);
    const lift = balance.lift;
    for (const arm of arms) {
      const side = arm.side;
      const lead = Math.max(0, side * bank);
      const sway = Math.sin(gaze.elapsed * 2.7 + side * 1.15);
      const reach = 0.09 + 0.045 * sway + 0.19 * lead + 0.12 * Math.max(0, -rise) - 0.05 * rise;
      // Limit extra shoulder lift when pickup, banking and descent coincide.
      const target = THREE.MathUtils.clamp(reach + 0.018 * Math.max(0, balance.liftVel), 0.045, 0.34);
      // Let the elbow and wrist follow the shoulder in sequence, including on reversals.
      [arm.reach, arm.speed] = stepCriticallyDamped(arm.reach, arm.speed, target, 21, dt);
      arm.elbow += (arm.reach - arm.elbow) * (1 - Math.exp(-13 * dt));
      arm.wrist += (arm.elbow - arm.wrist) * (1 - Math.exp(-10 * dt));
      const roll = -pitchSign * side * lift;
      const sweep = 0.11 + 0.16 * rise - 0.22 * lead;
      const flex = 0.10 + 0.23 * arm.elbow + 0.09 * sway;
      _applyParentAdditiveBoneEuler(vrm.humanoid, arm.upper, -pitchSign * sweep * lift, 0, roll * arm.reach);
      _applyAdditiveBoneEuler(vrm.humanoid, arm.forearm, 0, -side * flex * lift, roll * (arm.elbow - arm.reach) * 0.7);
      _applyAdditiveBoneEuler(vrm.humanoid, arm.hand, 0, 0, roll * (arm.wrist - arm.elbow - 0.12));
    }
  }

  function update({
    dt = 0.016,
    squash = 0,
    teleportDissolve = 0,
    dragging = false,
    lateralSpeed = 0,
    verticalSpeed = 0,
    activePropKey = null,
    stroke,
    weaponAimPitch = 0,
    glideSpeed = 0,
    resting = false,
    reducedMotion = false
  }) {
    if (!ready || !vrm) return;

    const safeDt = reducedMotion ? 0 : Math.max(dt, 0.001);
    gaze.elapsed += safeDt;

    const sy = 1 + squash * 0.035;
    const sxz = 1 - squash * 0.0175;
    root.scale.set(sxz, sy, sxz);

    dissolve.value = reducedMotion ? 0 : teleportDissolve;
    if (reveal.value < 1 || dissolve.value > 0) {
      root.updateWorldMatrix(true, false);
      worldToRoot.value.copy(root.matrixWorld).invert();
      reveal.value = reducedMotion ? 1 : Math.min(1, reveal.value + safeDt / 0.94);
    }

    /* Attention & idle cursor-lock release */
    root.getWorldPosition(_rootWorld);
    root.getWorldQuaternion(_rootQuat);
    _desiredTarget.copy(gaze.rawTarget);
    if (gaze.priority === "cursor" && gaze.elapsed - gaze.lastCursorMoveAt > 2.4) {
      if (gaze.elapsed >= gaze.nextIdleAt) {
        gaze.idleOffset.set((Math.random() - 0.5) * 0.9, (Math.random() - 0.5) * 0.45, 0);
        gaze.nextIdleAt = gaze.elapsed + 2.2 + Math.random() * 2.2;
      }
      _idleForward.set(0, 0, 1).applyQuaternion(_rootQuat);
      _desiredTarget.set(
        _rootWorld.x + _idleForward.x * 6.2 + gaze.idleOffset.x,
        _rootWorld.y + 1.05 + gaze.idleOffset.y,
        _rootWorld.z + _idleForward.z * 6.2
      );
    }

    /* Fixation hysteresis deadzone + reflex blink on large gaze shifts */
    const deadzone = gaze.priority === "cursor" ? 0.08 : 0;
    if (_desiredTarget.distanceTo(gaze.fixationTarget) > deadzone) {
      gaze.fixationTarget.copy(_desiredTarget);
    }

    const headNode = vrm.humanoid.getRawBoneNode("head");
    headNode.updateWorldMatrix(true, false);
    if (vrm.lookAt) vrm.lookAt.getLookAtWorldPosition(_headWorldPos);
    else headNode.getWorldPosition(_headWorldPos);

    // Keep near or rear props on a frontal focus plane while the torso catches up.
    _localDir.copy(gaze.fixationTarget).sub(_headWorldPos).applyQuaternion(_rootQuat.invert());
    _localDir.z = Math.max(_localDir.z, 2.2);
    if (reducedMotion) {
      gaze.gazeBlinkUntil = 0;
    } else {
      const jumpAngle = gaze.prevFixation.angleTo(_localDir);
      if (jumpAngle > 0.78 && gaze.elapsed - gaze.lastGazeBlinkAt > 1.6) {
        gaze.gazeBlinkUntil = gaze.elapsed + 0.085;
        gaze.lastGazeBlinkAt = gaze.elapsed;
      }
    }
    gaze.prevFixation.copy(_localDir);

    /* Subtle fixational micro-saccades when not locked onto combat */
    if (gaze.priority !== "cursor" || resting) {
      gaze.microOffset.set(0, 0, 0);
    } else if (gaze.elapsed >= gaze.nextMicroAt) {
      gaze.microOffset.set((Math.random() - 0.5) * 0.22, (Math.random() - 0.5) * 0.11, 0);
      gaze.nextMicroAt = gaze.elapsed + 1.1 + Math.random() * 1.5;
    }

    const localYaw = Math.atan2(_localDir.x, _localDir.z);
    const localPitch = Math.atan2(_localDir.y, Math.hypot(_localDir.x, _localDir.z));
    if (vrm.lookAt) {
      _eyeAimTarget.copy(_localDir).add(gaze.microOffset).applyQuaternion(_rootQuat.invert()).add(_headWorldPos);
      vrm.lookAt.lookAt(_eyeAimTarget);
      // VRM angles are in degrees before the model's own eye range mapping.
      const response = reducedMotion ? 1 : 1 - Math.exp(-19 * safeDt);
      eyeYaw += (42 * Math.tanh(vrm.lookAt.yaw / 42) - eyeYaw) * response;
      eyePitch += (22 * Math.tanh(vrm.lookAt.pitch / 22) - eyePitch) * response;
    }

    const effectivePropKey = resting ? null : activePropKey;
    const coordWeight = dragging
      ? 0.35
      : effectivePropKey === "perf" || effectivePropKey === "ai" || effectivePropKey === "clip"
        ? 0.65
        : resting
          ? 0.25
          : 1.0;

    const tHeadYaw = THREE.MathUtils.clamp(localYaw * 0.62, -0.46, 0.46) * coordWeight;
    const tHeadPitch = THREE.MathUtils.clamp(localPitch * 0.52, -0.24, 0.22) * coordWeight;
    const tHeadRoll = -tHeadYaw * 0.16;

    [gaze.headYaw, gaze.headYawVel] = stepCriticallyDamped(gaze.headYaw, gaze.headYawVel, tHeadYaw, 6.2, safeDt);
    [gaze.headPitch, gaze.headPitchVel] = stepCriticallyDamped(gaze.headPitch, gaze.headPitchVel, tHeadPitch, 6.2, safeDt);
    [gaze.headRoll, gaze.headRollVel] = stepCriticallyDamped(gaze.headRoll, gaze.headRollVel, tHeadRoll, 6.2, safeDt);
    [gaze.aimPitch, gaze.aimPitchVel] = stepCriticallyDamped(gaze.aimPitch, gaze.aimPitchVel, resting ? 0 : weaponAimPitch, 7.0, safeDt);

    if (_hasSavedBones) {
      for (const boneName of ADDITIVE_BONES) {
        const bone = vrm.humanoid.getNormalizedBoneNode(boneName);
        if (bone) bone.quaternion.copy(_savedBoneQuats[boneName]);
      }
    }
    if (!reducedMotion && !dragging && (effectivePropKey === "ai" || effectivePropKey === "clip")) {
      if (stroke && (stroke.started || currentActionKey !== "castA")) {
        const windup = currentActionKey === "castA" ? 0.13 : 0.21;
        transitionTo("castA", windup, stroke.speed, true);
      }
      if (stroke?.hit) {
        combat.torqueVel -= 1.7;
        combat.lungeVel += 1.1;
      }
    } else {
      transitionTo("idle", 0.32);
    }

    [combat.torque, combat.torqueVel] = stepCriticallyDamped(combat.torque, combat.torqueVel, 0, 10.5, safeDt);
    [combat.lunge, combat.lungeVel] = stepCriticallyDamped(combat.lunge, combat.lungeVel, 0, 10.5, safeDt);
    const targetGlideMix = effectivePropKey === "perf" && !dragging ? 1 : 0;
    const targetGlideSpeed =
      effectivePropKey === "perf" && !dragging ? THREE.MathUtils.clamp(glideSpeed / 5.5, 0, 1) : 0;
    const glideOmega = targetGlideMix > glide.mix ? 4.4 : 7.2;
    [glide.mix, glide.mixVel] = stepCriticallyDamped(glide.mix, glide.mixVel, targetGlideMix, glideOmega, safeDt);
    [glide.speed, glide.speedVel] = stepCriticallyDamped(glide.speed, glide.speedVel, targetGlideSpeed, 6.0, safeDt);
    [rest.mix, rest.mixVel] = stepCriticallyDamped(rest.mix, rest.mixVel, resting && !dragging ? 1 : 0, 4.2, safeDt);
    if (reducedMotion || (!dragging && balance.lift < 0.001)) {
      balance.lift = balance.liftVel = 0;
    } else {
      [balance.lift, balance.liftVel] = stepCriticallyDamped(balance.lift, balance.liftVel, dragging ? 1 : 0, dragging ? 19 : 14, safeDt);
    }

    /* Neutral-First Expressions (Zero lid distortion; single emotion + single viseme) */
    const em = vrm.expressionManager;
    if (em) {
      let tHappy = 0;
      let tBlink = 0;
      let tSurp = 0;
      let tAngry = 0;
      let tAa = 0;
      let tOh = 0;

      if (exprState.mode === "battleSlash") {
        tAngry = 0.22;
      } else if (exprState.mode === "spellCast") {
        tAngry = 0.30;
        if (stroke && stroke.phase >= 0.42 && stroke.phase <= 0.72) {
          tAa = 0.38;
        } else {
          tOh = 0.28;
        }
      } else if (exprState.mode === "flustered") {
        tSurp = 0.28;
        tOh = 0.12;
      } else if (exprState.mode === "resting") {
        tBlink = 0.88;
        tOh = 0.08 + Math.sin(gaze.elapsed * 2.5) * 0.06;
      } else if (exprState.mode === "happy") {
        tHappy = 0.34;
      } else if (exprState.mode === "blink") {
        tBlink = 1;
      }

      if (gaze.elapsed < gaze.gazeBlinkUntil) {
        tBlink = 1;
      } else if (tBlink === 0 && exprState.mode === "idle") {
        tBlink = THREE.MathUtils.clamp(-gaze.headPitch * 0.32, 0, 0.09);
      }

      const rate = reducedMotion ? 1 : 1 - Math.exp(-16 * safeDt);
      const fastRate = reducedMotion ? 1 : 1 - Math.exp(-26 * safeDt);

      exprState.happy = THREE.MathUtils.lerp(exprState.happy, tHappy, rate);
      exprState.blink = THREE.MathUtils.lerp(exprState.blink, tBlink, fastRate);
      exprState.surprised = THREE.MathUtils.lerp(exprState.surprised, tSurp, rate);
      exprState.angry = THREE.MathUtils.lerp(exprState.angry, tAngry, rate);
      exprState.aa = THREE.MathUtils.lerp(exprState.aa, tAa, fastRate);
      exprState.oh = THREE.MathUtils.lerp(exprState.oh, tOh, fastRate);

      em.setValue("happy", exprState.happy);
      em.setValue("blink", exprState.blink);
      if (em.getExpression("Surprised")) {
        em.setValue("Surprised", exprState.surprised);
      } else {
        em.setValue("surprised", exprState.surprised);
      }
      em.setValue("relaxed", 0);
      em.setValue("angry", exprState.angry);
      em.setValue("aa", exprState.aa);
      em.setValue("ee", 0);
      em.setValue("oh", exprState.oh);
      em.setValue("ou", 0);
    }

    // Three skips constant tracks. Restore the unmixed sample before advancing.
    if (blendTime > 0 && blendTime < blendDuration) {
      for (const bone of poseBones) {
        bone.node.quaternion.copy(bone.raw);
        bone.node.position.copy(bone.rawPos);
      }
    }
    mixer.update(safeDt);
    if (blendTime < blendDuration) {
      blendTime = reducedMotion ? blendDuration : Math.min(blendDuration, blendTime + safeDt);
      const remaining = 1 - THREE.MathUtils.smoothstep(blendTime, 0, blendDuration);
      for (const bone of poseBones) {
        bone.raw.copy(bone.node.quaternion);
        bone.rawPos.copy(bone.node.position);
        bone.node.quaternion.slerp(bone.from, remaining);
        bone.node.position.lerp(bone.fromPos, remaining);
      }
    }

    for (const boneName of ADDITIVE_BONES) {
      const bone = vrm.humanoid?.getNormalizedBoneNode(boneName);
      if (bone) _savedBoneQuats[boneName].copy(bone.quaternion);
    }
    _hasSavedBones = true;

    _balanceHead();

    /* Layer head-neck-chest gaze, Sword Saint glide, peaceful rest & combat spine impulse */
    const pitchSign = vrm.meta?.metaVersion === "0" ? 1 : -1;
    const gMix = glide.mix;
    const gBoost = 1 + glide.speed * 0.32;
    const rMix = rest.mix;
    const bow = 1 - THREE.MathUtils.smoothstep(reveal.value, 0.53, 1);
    const rBreath = Math.sin(gaze.elapsed * 2.4);
    // Keep the idle hand shape. The leading arm lifts into a turn while the legs trail.
    if (balance.lift > 0.001) {
      const lift = balance.lift;
      _balanceArms(lateralSpeed, verticalSpeed, pitchSign, safeDt);
      _applyParentAdditiveBoneEuler(vrm.humanoid, "leftUpperLeg", pitchSign * 0.15 * lift, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "leftLowerLeg", -pitchSign * 0.43 * lift, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "rightLowerLeg", -pitchSign * 0.17 * lift, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "leftFoot", -pitchSign * 0.26 * lift, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "rightFoot", -pitchSign * 0.31 * lift, 0, 0);
    }
    if (gMix > 0.002) {
      _applyParentAdditiveBoneEuler(vrm.humanoid, "hips", -pitchSign * 0.24 * gMix * gBoost, 0, 0);
      _applyParentAdditiveBoneEuler(vrm.humanoid, "leftUpperLeg", pitchSign * 0.1 * gMix, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "leftLowerLeg", -pitchSign * 0.56 * gMix * gBoost, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "leftFoot", -pitchSign * 0.36 * gMix, 0, 0);
      _applyParentAdditiveBoneEuler(vrm.humanoid, "rightUpperLeg", -pitchSign * 0.28 * gMix * gBoost, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "rightLowerLeg", -pitchSign * 0.3 * gMix * gBoost, 0, 0);
      _applyAdditiveBoneEuler(vrm.humanoid, "rightFoot", -pitchSign * 0.42 * gMix, 0, 0);
      _applyParentAdditiveBoneEuler(
        vrm.humanoid,
        "leftUpperArm",
        -pitchSign * 0.3 * gMix * gBoost,
        0,
        -pitchSign * 0.14 * gMix
      );
      _applyParentAdditiveBoneEuler(
        vrm.humanoid,
        "rightUpperArm",
        -pitchSign * 0.3 * gMix * gBoost,
        0,
        pitchSign * 0.14 * gMix
      );
    }
    if (rMix > 0.002) {
      _applyParentAdditiveBoneEuler(vrm.humanoid, "leftUpperArm", pitchSign * 0.05 * rMix, 0, 0);
      _applyParentAdditiveBoneEuler(vrm.humanoid, "rightUpperArm", pitchSign * 0.05 * rMix, 0, 0);
    }

    _applyAdditiveBoneEuler(
      vrm.humanoid,
      "spine",
      pitchSign * (0.08 * gMix * gBoost - (0.05 + 0.02 * rBreath) * rMix - combat.lunge * 0.45),
      combat.torque * 0.45,
      0
    );
    _applyAdditiveBoneEuler(
      vrm.humanoid,
      "upperChest",
      pitchSign *
        (gaze.headPitch * 0.12 + gaze.aimPitch * 0.72 + 0.09 * gMix * gBoost - (0.04 + 0.02 * rBreath) * rMix - combat.lunge * 0.55),
      gaze.headYaw * 0.18 + combat.torque * 0.55,
      0
    );
    _applyAdditiveBoneEuler(
      vrm.humanoid,
      "neck",
      pitchSign * (gaze.headPitch * 0.38 - bow * 0.045 + gaze.aimPitch * 0.28 + 0.07 * gMix * gBoost - 0.1 * rMix),
      gaze.headYaw * 0.36,
      gaze.headRoll * 0.35 + 0.04 * rMix
    );
    _applyAdditiveBoneEuler(
      vrm.humanoid,
      "head",
      pitchSign * (gaze.headPitch * 0.5 - bow * 0.075 + 0.05 * gMix * gBoost - 0.08 * rMix),
      gaze.headYaw * 0.46,
      gaze.headRoll * 0.65 + 0.08 * rMix
    );

    // Apply after VRMA sampling so clip look-at tracks cannot override fixation.
    if (vrm.lookAt) {
      vrm.lookAt.yaw = eyeYaw;
      vrm.lookAt.pitch = eyePitch;
    }
    root.getWorldPosition(_curRootPos);
    // Rebase spring tails on the first posed frame and after teleports.
    const jumped = !_hasPrevRootPos || _curRootPos.distanceToSquared(_prevRootPos) > 0.64;
    _prevRootPos.copy(_curRootPos);
    _hasPrevRootPos = true;
    if (jumped) {
      vrm.update(0);
      root.updateWorldMatrix(true, true);
      vrm.springBoneManager?.reset();
    } else {
      vrm.update(safeDt);
    }
  }

  return {
    root,
    hitMesh,
    update,
    setLookTarget,
    // Reuse the world-space gaze origin sampled during the pose update.
    getHeadPosition(out) {
      return ready ? out.copy(_headWorldPos) : null;
    },
    setExpression(mode) {
      exprState.mode = mode;
    }
  };
}
