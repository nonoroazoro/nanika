import * as THREE from "three";
import { tracks } from "./paths.js";

const UP = new THREE.Vector3(0, 1, 0);
const RATES = [1.035, -0.94, 0.78];
const RING_DELAY = 0.065;
const DRIVE_WINDOW = 1 - RING_DELAY * RATES.length;
const RAMP = 0.32;

/**
 * Play the authored center paths and rigid rotations in the same frame.
 * @param plates Original shaft dimensions in bank order.
 */
export function createFlight(plates) {
  const bodies = plates.map(_body);
  const frames = bodies.map(b => b.frame);
  const rates = bodies.map(b => b.rate);
  const wakeAxes = new Float32Array(bodies.length * 4);
  bodies.forEach(({ half, layer }, i) => {
    half.toArray(wakeAxes, i * 4);
    wakeAxes[i * 4 + 3] = layer;
  });
  const rotation = new THREE.Quaternion();
  const turn = new THREE.Quaternion();
  const angles = new THREE.Euler();
  const thrust = new THREE.Vector2(0, 1);
  const wake = new THREE.Vector3();
  const displacement = new THREE.Vector3();
  const elongation = new THREE.Vector3();

  function update(trackTime, time, spin, form, sweep, run, { exit, lead, acceleration }) {
    // All tracks share the same uniform cubic B-spline basis. Clamp the
    // endpoints so assembly eases into a fixed orbit with no velocity jump.
    const u = trackTime / 0.36;
    const k = Math.floor(u);
    const t = u - k;
    const w0 = (1 - t) ** 3 / 6;
    const w1 = (4 - 6 * t * t + 3 * t ** 3) / 6;
    const w2 = (1 + 3 * t + 3 * t * t - 3 * t ** 3) / 6;
    const w3 = t ** 3 / 6;
    // The leading end of the beam pulls forward while the base stays
    // anchored. The rings pick up the impulse a few frames apart.
    // Let the extension settle gradually so the beam tip keeps gaining speed.
    const pull = 0.18 * THREE.MathUtils.smoothstep(run, 0, 0.68);
    thrust.set(pull + (exit + 1.17) * run * run, 1 + pull);
    for (let layer = 0; layer < 3; layer++) {
      const start = RING_DELAY * (1 + layer);
      const travel = Math.max(0, run - start) / DRIVE_WINDOW;
      const gain = (exit + 0.85) * (1 + (2 - layer) * lead);
      // Blend quadratic and cubic travel to build acceleration through
      // contact. The analytic derivative drives the same exposure at any fps.
      const distance = gain * travel * travel * (1 - RAMP + RAMP * travel);
      const velocity = gain * travel * (2 * (1 - RAMP) + 3 * RAMP * travel) / (acceleration * DRIVE_WINDOW);
      displacement.setComponent(layer, distance);
      elongation.setComponent(layer, 1 + 0.22 * THREE.MathUtils.smoothstep(distance, 0.02, exit * 0.82));
      // A short virtual exposure in seconds, independent of frame rate
      // and playback direction when scrubbing through the launch.
      wake.setComponent(layer, Math.min(0.23, velocity * 0.018));
    }
    for (const b of bodies) {
      const { phase, range } = b.plate;
      const blend = THREE.MathUtils.smoothstep(form, b.delay, b.delay + 0.75);
      const beat = phase + 0.87 * time;
      const drift = (1 - blend) * range;
      const roll = 0.19 * drift * Math.sin(beat * 0.61);
      const yaw = 0.09 * drift * Math.sin(beat * 0.45);
      const pitch = 0.048 * drift * Math.sin(phase * 2.4 + time * 0.28);
      rotation.setFromEuler(angles.set(roll, yaw, pitch)).slerp(b.tilt, blend);
      const orbit = b.rate * spin;
      const advance = Math.sign(b.rate) * sweep;
      const angle = advance + blend * (b.angle + orbit + 0.009 * Math.sin(beat));
      rotation.premultiply(turn.setFromAxisAngle(UP, -angle));
      b.arm.copy(b.half).applyQuaternion(rotation);

      const points = b.points;
      const end = points.length - 1;
      b.center.copy(points[Math.min(end, Math.max(0, k - 1))]).multiplyScalar(w0)
        .addScaledVector(points[Math.min(end, k)], w1)
        .addScaledVector(points[Math.min(end, k + 1)], w2)
        .addScaledVector(points[Math.min(end, k + 2)], w3)
        .applyAxisAngle(UP, -(orbit + advance));
      const stretch = elongation.getComponent(b.layer);
      b.center.y = stretch * b.center.y + displacement.getComponent(b.layer);
      // Stretch the whole axial row about the moving center, including
      // the hinge offset. Reflections, clipping and trails share this pose.
      b.offset.subVectors(b.center, b.arm);
      b.offset.y = b.center.y - b.arm.y * stretch;
      const m = b.frame.makeRotationFromQuaternion(rotation).setPosition(b.offset).elements;
      m[1] *= stretch;
      m[5] *= stretch;
      m[9] *= stretch;
    }
  }

  return { frames, rates, thrust, wake, wakeAxes, update };
}

function _body(plate, i) {
  const { phase, side, length } = plate;
  const { layer, angle, points } = tracks[i];
  const rest = new THREE.Euler(0.24, side * 0.28, 0.024 * Math.sin(phase));
  const half = new THREE.Vector3(side * length / 2, 0, 0).applyEuler(rest);
  half.z *= 0.48;
  // Nearly tangent to the ring, with a different roll and slight cant per shaft.
  const axis = new THREE.Vector3(side * 0.045 * Math.cos(phase), 0.057 * Math.sin(phase * 2.8), side).normalize();
  const tilt = new THREE.Quaternion().setFromUnitVectors(half.clone().normalize(), axis);
  tilt.premultiply(new THREE.Quaternion().setFromAxisAngle(axis, Math.sin(phase * 2.73) * 1.31));
  return {
    plate, half, tilt, angle, layer, rate: RATES[layer], delay: 0.105 * (1 + Math.cos(phase)),
    points: Array.from({ length: points.length / 3 }, (_, j) =>
      new THREE.Vector3().fromArray(points, j * 3).multiplyScalar(0.001)),
    arm: new THREE.Vector3(), center: new THREE.Vector3(), offset: new THREE.Vector3(),
    frame: new THREE.Matrix4()
  };
}
