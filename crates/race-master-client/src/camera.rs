//! The views on the car. The chase camera hangs behind it, sees more to the sides the faster it goes
//! and turns over with it in a loop; the other sits on the bonnet.
//!
//! render-engine's camera always holds its up near the world's (render-engine#691).
//! Where the view has to roll, [`View::tilt`] turns the world about the eye instead: the same
//! picture. On level road, banks and walls the horizon stays level and nothing is turned.

use race_master_sim::TICKS;
use render_engine::glam::{Mat3, Mat4, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mount {
    #[default]
    Chase,
    Bonnet,
    /// Stands beside the track and turns after the car: for pictures.
    Beside,
}

impl Mount {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chase => "chase",
            Self::Bonnet => "bonnet",
            Self::Beside => "beside",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Chase, Self::Bonnet, Self::Beside]
            .into_iter()
            .find(|mount| mount.name() == name)
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Chase => Self::Bonnet,
            _ => Self::Chase,
        }
    }
}

/// What the camera has to know of the car.
#[derive(Clone, Copy, Debug)]
pub struct Subject {
    pub position: Vec3,
    pub ahead: Vec3,
    pub up: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    /// Shaken by the road, 0 to 1.
    pub rough: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub ahead: Vec3,
    pub up: Vec3,
    /// Vertical, in radians.
    pub fov: f32,
    /// How much of `up` counts: 0 keeps the horizon level.
    roll: f32,
}

impl View {
    /// Looks from `eye` to `target` with a level horizon.
    pub fn level(eye: Vec3, target: Vec3, fov: f32) -> Self {
        Self {
            eye,
            ahead: (target - eye).normalize_or(Vec3::NEG_Z),
            up: Vec3::Y,
            fov,
            roll: 0.0,
        }
    }

    /// How the world has to be turned so that a level camera sees this view, and that camera's
    /// direction.
    pub fn tilt(&self) -> (Mat4, Vec3) {
        if self.roll <= 0.0 {
            return (Mat4::IDENTITY, self.ahead);
        }
        let right = self.ahead.cross(Vec3::Y).normalize_or(self.right());
        let level = right.cross(self.ahead);
        let up = level.lerp(self.up, self.roll);
        let right = self.ahead.cross(up).normalize_or(self.right());
        let up = right.cross(self.ahead);
        if up.dot(level) > 0.999 && self.ahead.y.abs() < 0.9 {
            return (Mat4::IDENTITY, self.ahead);
        }
        let turn = Mat3::from_cols(right, up, -self.ahead).transpose();
        let about = Mat4::from_translation(self.eye)
            * Mat4::from_mat3(turn)
            * Mat4::from_translation(-self.eye);
        (about, Vec3::NEG_Z)
    }

    pub fn right(&self) -> Vec3 {
        self.ahead.cross(self.up).normalize_or(Vec3::X)
    }
}

pub struct Camera {
    pub mount: Mount,
    ahead: Vec3,
    up: Vec3,
    /// How far behind; it falls back when the car leaps ahead.
    back: f32,
    speed: f32,
    time: f32,
    /// How much the view opens with speed, 1 as made.
    pub rush: f32,
    /// Where [`Mount::Beside`] stands.
    pub post: Vec3,
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Camera {
    pub fn new() -> Self {
        Self {
            mount: Mount::default(),
            ahead: Vec3::NEG_Z,
            up: Vec3::Y,
            back: 6.0,
            speed: 0.0,
            time: 0.0,
            rush: 1.0,
            post: Vec3::ZERO,
        }
    }

    /// Behind the car at once, after it was put somewhere.
    pub fn snap(&mut self, car: &Subject) {
        self.ahead = car.ahead;
        self.up = car.up;
        self.speed = car.velocity.length();
        self.back = 6.0;
    }

    pub fn follow(&mut self, car: &Subject, seconds: f32) -> View {
        self.time += seconds;
        let speed = car.velocity.length();
        // The way the car goes counts more than where it points: a drift is seen from behind.
        let way = if speed > 4.0 && car.velocity.dot(car.ahead) > 0.0 {
            car.ahead.lerp(car.velocity / speed, 0.6).normalize()
        } else {
            car.ahead
        };
        let toward = |rate: f32| 1.0 - (-rate * seconds).exp();
        self.ahead = self
            .ahead
            .lerp(way, toward(if car.grounded { 11.0 } else { 6.0 }))
            .normalize_or(way);
        let to = if car.grounded { 9.0 } else { 3.0 };
        self.up = self.up.lerp(car.up, toward(to)).normalize_or(car.up);
        let gain = (speed - self.speed) / seconds.max(1.0 / TICKS as f32);
        self.speed = speed;
        let back = 5.9 + 0.012 * speed + (gain * 0.035).clamp(-0.5, 1.1);
        self.back += (back - self.back) * toward(4.0);

        let fast = (speed / 85.0).clamp(0.0, 1.0);
        let shake = (0.012 * fast * fast + 0.05 * car.rough * fast) * f32::from(car.grounded);
        let wobble = |rate: f32, phase: f32| (self.time * rate + phase).sin() * shake;
        let jolt = car.up * (wobble(61.0, 0.0) + wobble(97.0, 1.0));
        let (eye, ahead, up, fov) = match self.mount {
            Mount::Beside => {
                let distance = (car.position - self.post).length();
                let fov = 2.0 * (7.5 / distance.max(8.0)).atan();
                return View::level(self.post, car.position + car.up * 0.8, fov.clamp(0.16, 0.9));
            }
            Mount::Chase => {
                let eye = car.position + self.up * 2.35 - self.ahead * self.back + jolt;
                let target = car.position + car.up * 0.9 + self.ahead * 7.0;
                (eye, target - eye, self.up, 0.98 + 0.5 * fast * self.rush)
            }
            Mount::Bonnet => {
                let eye = car.position + car.up * 1.12 + car.ahead * 0.35 + jolt * 0.6;
                (
                    eye,
                    car.ahead - car.up * 0.05,
                    car.up,
                    1.12 + 0.46 * fast * self.rush,
                )
            }
        };
        let ahead = ahead.normalize_or(Vec3::NEG_Z);
        let roll = match self.mount {
            Mount::Bonnet => 1.0,
            _ => smooth(0.45, 0.75, ahead.y.abs()).max(smooth(-0.35, -0.05, -up.y)),
        };
        View {
            eye,
            ahead,
            up,
            fov,
            roll,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_world_shows_the_rolled_view() {
        for (ahead, up) in [
            (Vec3::Y, Vec3::Z),
            (Vec3::Z, Vec3::NEG_Y),
            (Vec3::new(0.6, 0.0, -0.8), Vec3::new(0.0, -1.0, 0.0)),
        ] {
            let view = View {
                eye: Vec3::new(3.0, 20.0, -7.0),
                ahead,
                up,
                fov: 1.0,
                roll: 1.0,
            };
            let (tilt, level) = view.tilt();
            assert!((tilt.transform_point3(view.eye) - view.eye).length() < 1e-4);
            assert!((tilt.transform_vector3(ahead) - level).length() < 1e-5);
            // What was up for the view is up on the picture.
            assert!((tilt.transform_vector3(up) - Vec3::Y).length() < 1e-5);
        }
    }

    #[test]
    fn the_horizon_stays_level_on_walls() {
        let mut camera = Camera::new();
        let car = Subject {
            position: Vec3::new(0.0, 30.0, 0.0),
            ahead: Vec3::NEG_Z,
            up: Vec3::X,
            velocity: Vec3::NEG_Z * 60.0,
            grounded: true,
            rough: 0.0,
        };
        camera.snap(&car);
        let view = camera.follow(&car, 0.01);
        assert_eq!(view.tilt().0, Mat4::IDENTITY);
    }
}
