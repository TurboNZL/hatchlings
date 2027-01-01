//! Springs never block input: retargeting mid-flight keeps the velocity.

/// (damping ratio, stiffness)
pub type SpringSpec = (f32, f32);
pub const FAST_SPATIAL: SpringSpec = (0.6, 800.0);
pub const DEFAULT_SPATIAL: SpringSpec = (0.8, 380.0);
pub const FAST_EFFECTS: SpringSpec = (1.0, 3800.0);

#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub value: f32,
    velocity: f32,
}

impl Spring {
    pub fn at(value: f32) -> Self {
        Self { value, velocity: 0.0 }
    }

    pub fn step(&mut self, target: f32, (damping, stiffness): SpringSpec, dt: f32) -> f32 {
        // Small fixed steps keep it stable after a long frame.
        let mut left = dt.clamp(0.0, 0.1);
        let c = 2.0 * damping * stiffness.sqrt();
        while left > 0.0 {
            let h = left.min(1.0 / 480.0);
            self.velocity += (stiffness * (target - self.value) - c * self.velocity) * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.settled(target) {
            *self = Self::at(target);
        }
        self.value
    }

    pub fn settled(&self, target: f32) -> bool {
        (target - self.value).abs() < 0.001 && self.velocity.abs() < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_target() {
        let mut s = Spring::at(0.0);
        for _ in 0..600 {
            s.step(1.0, DEFAULT_SPATIAL, 1.0 / 320.0);
        }
        assert!(s.settled(1.0), "{s:?}");
    }

    #[test]
    fn survives_a_stalled_frame() {
        let mut s = Spring::at(0.0);
        assert!(s.step(1.0, FAST_EFFECTS, 5.0).is_finite());
    }
}
