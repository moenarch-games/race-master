//! Vectors, turns and small curves. The types are physics-engine's: +X right, +Y up, −Z ahead.

pub use physics_engine::approximate::{Quaternion, Vector};

/// The turn by `angle` radians about the unit `axis`.
#[must_use]
pub fn about(axis: Vector, angle: f32) -> Quaternion {
    let (sin, cos) = libm::sincosf(angle / 2.0);
    Quaternion(axis.0 * sin, axis.1 * sin, axis.2 * sin, cos)
}

/// The orientation that takes −Z to `ahead` and +Y to `up`, two unit vectors at a right angle.
#[must_use]
pub fn facing(ahead: Vector, up: Vector) -> Quaternion {
    // The columns of the rotation: where X, Y and Z go.
    let (x, y, z) = (ahead.cross(up), up, -ahead);
    let trace = x.0 + y.1 + z.2;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quaternion((y.2 - z.1) / s, (z.0 - x.2) / s, (x.1 - y.0) / s, s / 4.0)
    } else if x.0 > y.1 && x.0 > z.2 {
        let s = (1.0 + x.0 - y.1 - z.2).sqrt() * 2.0;
        Quaternion(s / 4.0, (y.0 + x.1) / s, (z.0 + x.2) / s, (y.2 - z.1) / s)
    } else if y.1 > z.2 {
        let s = (1.0 + y.1 - x.0 - z.2).sqrt() * 2.0;
        Quaternion((y.0 + x.1) / s, s / 4.0, (z.1 + y.2) / s, (z.0 - x.2) / s)
    } else {
        let s = (1.0 + z.2 - x.0 - y.1).sqrt() * 2.0;
        Quaternion((z.0 + x.2) / s, (z.1 + y.2) / s, s / 4.0, (x.1 - y.0) / s)
    };
    q.normalized()
}

#[must_use]
pub fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

#[must_use]
pub fn between(a: Vector, b: Vector, share: f32) -> Vector {
    a + (b - a) * share
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_takes_the_axes_where_they_belong() {
        let looks = [
            (-Vector::Z, Vector::Y),
            (Vector::X, Vector::Y),
            (Vector::Z, -Vector::Y),
            (Vector::Y, Vector::Z),
            (Vector(0.6, 0.0, 0.8), Vector(0.8, 0.0, -0.6)),
            (Vector(0.0, 0.6, -0.8), Vector(0.0, 0.8, 0.6)),
        ];
        for (ahead, up) in looks {
            let q = facing(ahead, up);
            assert!((q.rotate(-Vector::Z) - ahead).length() < 1e-5, "{ahead:?}");
            assert!((q.rotate(Vector::Y) - up).length() < 1e-5, "{up:?}");
        }
    }
}
