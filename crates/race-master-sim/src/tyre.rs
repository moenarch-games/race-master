//! The tyre: how much force a contact patch gives for how far it slips.
//!
//! The patch is a bristle: it is bent by the difference between the wheel's rim and the ground, and
//! straightens as the wheel rolls on. Rolling, its bend settles at slip × [`RELAXATION`], which is
//! the usual slip curve with the lag a real tyre has; standing, it is a spring, so that a car rests
//! on a slope instead of creeping down. Both come from one formula, without a special case at rest.

use crate::surface::Grip;

/// How far a tyre rolls until its force has built up (metres).
pub const RELAXATION: f32 = 0.28;
/// Slip beyond this many times the peak changes nothing any more.
const MOST: f32 = 4.0;

/// The bend of the bristle: along and across the wheel, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tyre {
    pub along: f32,
    pub across: f32,
}

/// The slip curve: force as a share of the peak at `s` times the peak's slip.
fn curve(s: f32, slide: f32) -> f32 {
    if s < 1.0 {
        s * (2.0 - s)
    } else {
        let past = (s - 1.0) * 0.8;
        slide + (1.0 - slide) / (1.0 + past * past)
    }
}

/// What a tyre does in one step, before the wheel's new speed is known.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    /// Greatest force (N).
    pub most: f32,
    grip: Grip,
    /// How much the bristle keeps of its bend over the step.
    keep: f32,
    /// Force along the wheel per metre of bend, at the slip of the step before.
    pub stiffness: f32,
}

impl Tyre {
    /// `load` in N, `speed` how fast the patch is passed through (m/s), `factor` this tyre's grip
    /// beside a reference one.
    #[must_use]
    pub fn patch(&self, grip: Grip, load: f32, factor: f32, speed: f32, dt: f32) -> Patch {
        let most = grip.mu * factor * load;
        let s = self.slip(&grip);
        let secant = if s < 1e-3 {
            2.0
        } else {
            curve(s, grip.slide) / s
        };
        Patch {
            most,
            grip,
            keep: 1.0 / (1.0 + dt * speed / RELAXATION),
            stiffness: most * secant / (grip.peak_ratio * RELAXATION),
        }
    }

    /// Slip over the peak's slip, both directions together.
    #[must_use]
    pub fn slip(&self, grip: &Grip) -> f32 {
        let along = self.along / (RELAXATION * grip.peak_ratio);
        let across = self.across / (RELAXATION * grip.peak_angle);
        (along * along + across * across).sqrt()
    }

    /// Bends the bristle by the rim running ahead of the ground at `along` and `across` (m/s), and
    /// returns the force on the car along and across the wheel.
    pub fn roll(&mut self, patch: &Patch, along: f32, across: f32, dt: f32) -> [f32; 2] {
        self.along = (self.along + dt * along) * patch.keep;
        self.across = (self.across + dt * across) * patch.keep;
        let s = self.slip(&patch.grip);
        if s < 1e-6 {
            return [0.0; 2];
        }
        if s > MOST {
            self.along *= MOST / s;
            self.across *= MOST / s;
        }
        let force = patch.most * curve(s.min(MOST), patch.grip.slide) / s.min(MOST);
        [
            force * self.along / (RELAXATION * patch.grip.peak_ratio),
            force * self.across / (RELAXATION * patch.grip.peak_angle),
        ]
    }
}

impl Patch {
    /// The bristle's bend along the wheel after the step is `keep × (bend + dt × slip speed)`.
    #[must_use]
    pub fn keep(&self) -> f32 {
        self.keep
    }

    /// The force left along the wheel while the tyre also holds the car sideways.
    #[must_use]
    pub fn left_along(&self, tyre: &Tyre) -> f32 {
        let across = (tyre.across / (RELAXATION * self.grip.peak_angle)).abs();
        let used = across.min(0.8);
        self.most * (1.0 - used * used).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Surface;

    #[test]
    fn the_curve_peaks_once_and_never_jumps() {
        let mut before = 0.0;
        for i in 0..400 {
            let s = i as f32 * 0.01;
            let force = curve(s, 0.8);
            assert!((0.0..=1.0).contains(&force));
            assert!((force - before).abs() < 0.021, "jump at {s}");
            before = force;
        }
        assert!((curve(1.0, 0.8) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_rolling_tyre_settles_at_its_slip_angle() {
        const LOAD: f32 = 2500.0;
        let grip = Surface::Tarmac.grip();
        let mut tyre = Tyre::default();
        let (speed, dt) = (20.0, 1.0 / 120.0);
        let mut force = [0.0; 2];
        for _ in 0..240 {
            let patch = tyre.patch(grip, LOAD, 1.0, speed, dt);
            // Sideways at the peak's slip angle.
            force = tyre.roll(&patch, 0.0, speed * grip.peak_angle, dt);
        }
        assert!(
            (force[1] / (grip.mu * LOAD) - 1.0).abs() < 0.01,
            "{force:?}"
        );
        assert!(force[0].abs() < 1.0);
    }
}
