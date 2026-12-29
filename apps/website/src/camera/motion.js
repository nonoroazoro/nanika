/**
 * Advances a critically damped second-order spring (Game Programming Gems 4).
 * Produces smooth organic acceleration and settling without overshoot.
 */
export function stepCriticallyDamped(val, vel, target, omega, dt) {
  const f = 1 + 2 * dt * omega;
  const oo = omega * omega;
  const hoo = dt * oo;
  const hhoo = dt * hoo;
  const detInv = 1 / (f + hhoo);
  const nextVal = (f * val + dt * vel + hhoo * target) * detInv;
  const nextVel = (vel + hoo * (target - val)) * detInv;
  return [nextVal, nextVel];
}

/**
 * Frame the turning hull at the middle stop and both tips at the far stop.
 * The tilted aperture sits about 410 units closer than the orbit pivot.
 * @param aspect Viewport width divided by height.
 */
export function zoomStops(aspect) {
  return {
    detail: Math.max(1120, 800 / aspect),
    far: Math.max(2170, 410 + 1995 / aspect)
  };
}

/**
 * Keep a single wheel gesture on its side of the detail view. The camera
 * continues easing toward the returned target independently of event rate.
 * @param detail Distance at which to catch an approaching zoom.
 */
export function createWheelZoom(detail) {
  let direction = 0;
  let lastAt = -Infinity;
  let peak = 0;
  let floor = Infinity;
  let quietSamples = 0;
  return (from, far, delta, at) => {
    if (!delta) return from;
    const sign = Math.sign(delta);
    const speed = Math.abs(delta);
    const held = from === detail && sign === direction && at - lastAt < 110;
    lastAt = at;
    if (held) {
      // Momentum may last for seconds. A new stroke can interrupt it, but
      // only after a real decay. Sustained input alone never skips the stop.
      peak = Math.max(peak, speed);
      if (speed <= Math.min(24, peak * 0.35)) {
        floor = Math.min(floor, speed);
        quietSamples++;
      }
      if (quietSamples < 3 || speed < Math.max(6, floor * 2.5)) return detail;
    }

    const next = Math.max(9.5, Math.min(far, from * Math.exp(delta * 0.00165)));
    // Capture symmetrically in log space, matching the camera's zoom easing.
    if (sign * (detail - from) > 0 && sign * Math.log(detail / next) <= 0.06) {
      direction = sign;
      peak = speed;
      floor = Infinity;
      quietSamples = 0;
      return detail;
    }
    return next;
  };
}
