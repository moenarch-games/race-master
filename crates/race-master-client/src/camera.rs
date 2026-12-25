//! The views on the car. The chase camera hangs behind it, sees more to the sides the faster it goes
//! and turns over with it in a loop; the other sits on the bonnet.
//!
//! render-engine's camera always holds its up near the world's (render-engine#691).
//! Where the view has to roll, [`View::tilt`] turns the world about the eye instead: the same
//! picture. On level road, banks and walls the horizon stays level and nothing is turned.

use race_master_sim::TICKS;
use render_engine::glam::{Mat3, Mat4, Vec2, Vec3};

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

    /// Where a point of the world is in a picture of `size`, if it is before the eye. For a level
    /// horizon.
    pub fn project(&self, point: Vec3, size: Vec2) -> Option<Vec2> {
        let (right, way) = (self.right(), point - self.eye);
        let up = right.cross(self.ahead);
        let far = way.dot(self.ahead);
        let scale = size.y / 2.0 / (self.fov / 2.0).tan();
        let flat = Vec2::new(way.dot(right), -way.dot(up)) * scale / far;
        (far > 0.5).then(|| size / 2.0 + flat)
    }

    /// The way from the eye through a point of the picture.
    pub fn ray(&self, at: Vec2, size: Vec2) -> Vec3 {
        let right = self.right();
        let up = right.cross(self.ahead);
        let flat = (at - size / 2.0) * (self.fov / 2.0).tan() / (size.y / 2.0);
        (self.ahead + right * flat.x - up * flat.y).normalize()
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
            _ => smooth(0.45, 0.75, ahead.y.abs()).max(smooth(0.1, 0.4, -up.y)),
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

/// The view for building: it looks at a place and turns about it.
#[derive(Clone, Copy, Debug)]
pub struct Crane {
    now: Aim,
    to: Aim,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    at: Vec3,
    /// Right from north, and down from the horizon.
    turn: f32,
    down: f32,
    far: f32,
}

/// Almost straight down: a camera cannot look along its own up.
const ABOVE: f32 = 1.5;
const SIDE: f32 = 0.10;

impl Crane {
    pub fn new(at: Vec3, turn: f32) -> Self {
        let aim = Aim {
            at,
            turn,
            down: 0.62,
            far: 190.0,
        };
        Self { now: aim, to: aim }
    }

    /// Turns by a drag of so many layout pixels.
    pub fn turn(&mut self, by: Vec2) {
        self.to.turn += by.x * 0.006;
        self.to.down = (self.to.down + by.y * 0.006).clamp(SIDE, ABOVE);
    }

    /// Slides over the sea, to the right and ahead as it is seen, in shares of the distance.
    pub fn slide(&mut self, by: Vec2) {
        let (sin, cos) = self.to.turn.sin_cos();
        let by = by * self.to.far;
        let at = self.to.at + Vec3::new(cos * by.x + sin * by.y, 0.0, sin * by.x - cos * by.y);
        self.to.at = at.clamp(Vec3::splat(-4200.0), Vec3::splat(4200.0));
    }

    /// Nearer by so many steps of the wheel.
    pub fn zoom(&mut self, steps: f32) {
        self.to.far = (self.to.far * (-0.14 * steps).exp()).clamp(24.0, 2400.0);
    }

    pub fn look_at(&mut self, at: Vec3) {
        self.to.at = at;
    }

    /// Shows a ball of this size.
    pub fn show(&mut self, at: Vec3, radius: f32) {
        self.to.at = at;
        self.to.far = (radius * 2.3).clamp(120.0, 2400.0);
    }

    /// From above, or back.
    pub fn above(&mut self) {
        self.to.down = if self.to.down > 1.3 { 0.62 } else { ABOVE };
    }

    /// From the side, or back.
    pub fn side(&mut self) {
        self.to.down = if self.to.down < 0.2 { 0.62 } else { SIDE };
    }

    /// Right from north, in radians.
    pub fn turned(&self) -> f32 {
        self.now.turn
    }

    pub fn follow(&mut self, seconds: f32) -> View {
        let share = 1.0 - (-12.0 * seconds).exp();
        let mix = |a: f32, b: f32| a + (b - a) * share;
        let (now, to) = (self.now, self.to);
        self.now = Aim {
            at: now.at.lerp(to.at, share),
            turn: mix(now.turn, to.turn),
            down: mix(now.down, to.down),
            far: mix(now.far, to.far),
        };
        self.view()
    }

    pub fn view(&self) -> View {
        let Aim {
            at,
            turn,
            down,
            far,
        } = self.now;
        let ahead = Vec3::new(
            turn.sin() * down.cos(),
            -down.sin(),
            -turn.cos() * down.cos(),
        );
        // It stays out of the water.
        let eye = (at - ahead * far).max(Vec3::new(f32::MIN, 3.0, f32::MIN));
        View::level(eye, eye + ahead, 0.85)
    }

    /// Is where it goes, at once.
    pub fn arrive(&mut self) {
        self.now = self.to;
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
    fn a_ray_goes_through_the_point_that_is_seen_there() {
        let mut crane = Crane::new(Vec3::new(100.0, 24.0, -50.0), 0.7);
        crane.turn(Vec2::new(30.0, 40.0));
        crane.zoom(2.0);
        let view = crane.follow(0.1);
        let size = Vec2::new(1280.0, 720.0);
        for at in [Vec2::new(200.0, 100.0), Vec2::new(900.0, 700.0)] {
            let seen = view.project(view.eye + view.ray(at, size) * 70.0, size);
            assert!(
                seen.is_some_and(|seen| seen.distance(at) < 0.05),
                "{seen:?}"
            );
        }
        assert!(view.project(view.eye - view.ahead, size).is_none());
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
