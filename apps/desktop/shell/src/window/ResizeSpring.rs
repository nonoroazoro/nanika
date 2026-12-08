/// Critically damped geometry motion. Values and velocities survive target changes.
#[derive(Default)]
pub(crate) struct ResizeSpring {
    pub values: [f64; 4],
    pub velocities: [f64; 4],
    pub target: [f64; 4]
}

impl ResizeSpring {
    pub fn reset(&mut self, values: [f64; 4]) {
        self.values = values;
        self.target = values;
        self.velocities = [0.0; 4];
    }

    pub fn edges(&self) -> [f64; 4] {
        [
            self.values[0],
            self.values[1],
            self.values[0] + self.values[2],
            self.values[1] + self.values[3]
        ]
    }

    pub fn advance(&mut self, seconds: f64) -> bool {
        // Critical damping has no oscillation. Exact integration is frame-rate independent.
        // At rest, 99% of a displacement is covered in approximately 280ms.
        let omega = 24.0;
        let decay = (-omega * seconds).exp();
        for axis in 0..4 {
            let displacement = self.values[axis] - self.target[axis];
            let coefficient = self.velocities[axis] + omega * displacement;
            self.values[axis] = self.target[axis] + (displacement + coefficient * seconds) * decay;
            self.velocities[axis] = (self.velocities[axis] - omega * coefficient * seconds) * decay;
        }
        // Finish when every edge already rounds to its destination pixel. Waiting for
        // subpixel velocity to decay prolongs native layout work without visible motion.
        let edges = self.edges();
        let destination = [
            self.target[0],
            self.target[1],
            self.target[0] + self.target[2],
            self.target[1] + self.target[3]
        ];
        let settled = (0..4).all(|axis| (edges[axis] - destination[axis]).abs() < 0.5);
        if settled {
            self.reset(self.target);
        }
        settled
    }
}

#[cfg(test)]
#[path = "../../tests/window/ResizeSpring.rs"]
mod tests;
