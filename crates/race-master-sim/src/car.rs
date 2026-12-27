//! The car: one rigid body of physics-engine on four wheels that are rays.
//!
//! Each step every wheel casts a ray down its strut, a spring and a damper push the body off the
//! road there, and a tyre ([`crate::tyre`]) pushes it along and across. The faster the car, the
//! harder the air presses it onto whatever road it is on, a wall or a loop as well as a level one.
//! All of it reaches the body as impulses at the contact points, so that weight, roll, flight and
//! landings are physics-engine's doing.
//!
//! Wheels as bodies on revolute joints were not taken: a loaded hinge off the world axes comes apart
//! (physics-engine#660), a joint has no suspension travel, and eight more bodies cost several times
//! the rays. The body's corners meet the road and its rails by impulses of their own, because boxes
//! that slide over a triangle mesh catch on its inner edges.
//!
//! Everybody drives the same car with the same help, so a time is what the driver made of it. That
//! is why the hands' speed and the help are here and not where the input is read.

use crate::ground::{Ground, SOLID};
use crate::hash::Hasher;
use crate::math::{Quaternion, Vector, about};
use crate::surface::{Grip, Surface};
use crate::tyre::Tyre;
use crate::{GRAVITY, STEP};
use physics_engine::BodyId;
use physics_engine::approximate::{Body, CompoundChild, Error, PreparedCompound, Shape, World};

/// What a driver does at one tick. A run is made of nothing else, so it is whole numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Controls {
    /// Full left (−127) to full right (127).
    pub steer: i8,
    pub throttle: u8,
    /// Backwards, once the car stands.
    pub brake: u8,
    /// Back to the last checkpoint.
    pub respawn: bool,
}

impl Controls {
    #[must_use]
    pub fn new(steer: f32, throttle: f32, brake: f32) -> Self {
        Self {
            steer: (steer.clamp(-1.0, 1.0) * 127.0).round() as i8,
            throttle: (throttle.clamp(0.0, 1.0) * 255.0).round() as u8,
            brake: (brake.clamp(0.0, 1.0) * 255.0).round() as u8,
            respawn: false,
        }
    }
}

/// The car in numbers. Lengths are metres in its own frame: the origin lies on the road under its
/// middle when it stands, −Z is ahead, +X right, +Y up.
pub mod build {
    use crate::math::Vector;

    pub const MASS: f32 = 1000.0;
    /// The two boxes of the body: middle, half extents, share of the mass.
    pub const BLOCKS: [(Vector, Vector, f32); 2] = [
        (Vector(0.0, 0.44, 0.0), Vector(0.94, 0.18, 2.12), 0.86),
        (Vector(0.0, 0.74, 0.30), Vector(0.58, 0.20, 0.95), 0.14),
    ];
    pub const WHEEL_RADIUS: f32 = 0.34;
    pub const WHEEL_WIDTH: f32 = 0.30;
    /// Half the wheelbase and half the track.
    pub const AXLE: f32 = 1.32;
    pub const TRACK: f32 = 0.84;
    /// The front wheels' greatest angle (radians).
    pub const LOCK: f32 = 0.60;
    /// Greatest push (m/s²), and power by mass (W/kg): together they are the acceleration.
    pub const PUSH: f32 = 15.0;
    pub const POWER: f32 = 390.0;
    /// Backwards no faster than this (m/s).
    pub const BACKWARDS: f32 = 9.0;
    /// Brakes (m/s²), as far as the tyres hold.
    pub const BRAKES: f32 = 24.0;
    /// By the square of the speed (1/m): drag, and what presses the car onto the road.
    pub const DRAG: f32 = 0.000_66;
    pub const DOWNFORCE: f32 = 0.0033;
    /// A pad's push (m/s²) and how long it lasts after the car left it (seconds). It catches a car
    /// with both wheels of an axle on it that goes and points along the road, to within an angle
    /// (its cosine).
    pub const BOOST: f32 = 24.0;
    pub const BOOST_TIME: f32 = 0.35;
    pub const STRAIGHT: f32 = 0.990;
    /// In the air the gas holds the nose this far above the way the car flies, the brake this far
    /// under it (radians), and it goes there at this rate (1/s). Hands off, it follows its flight.
    pub const NOSE_UP: f32 = 0.38;
    pub const NOSE_DOWN: f32 = 0.45;
    pub const NOSE_RATE: f32 = 3.5;
    /// A nose above its flight carries the car, one under it presses it down (1/m, by the square of
    /// the speed and the sine of the angle).
    pub const GLIDE: f32 = 0.0022;
    /// A flight that ends in a landing, in seconds: less is a hop.
    pub const FLIGHT: f32 = 0.25;
    /// The nose may be this far off the road's own angle when the wheels touch it (radians). Beyond,
    /// the car loses of its speed what it came down with, all of it when it is off by as much again
    /// as the second.
    pub const SQUARE: f32 = 0.07;
    pub const SLAP: f32 = 0.25;

    /// The share of the speed it came down with that a landing `off` the road's angle costs.
    #[must_use]
    pub fn slap(off: f32) -> f32 {
        ((off.abs() - SQUARE) / SLAP).clamp(0.0, 1.0)
    }

    /// Where a wheel stands: 0 front left, 1 front right, 2 rear left, 3 rear right.
    #[must_use]
    pub fn hub(wheel: usize) -> Vector {
        let x = if wheel.is_multiple_of(2) {
            -TRACK
        } else {
            TRACK
        };
        Vector(x, WHEEL_RADIUS, if wheel < 2 { -AXLE } else { AXLE })
    }
}
use build::{
    AXLE, BACKWARDS, BLOCKS, BOOST, BOOST_TIME, BRAKES, DOWNFORCE, DRAG, FLIGHT, GLIDE, LOCK, MASS,
    NOSE_DOWN, NOSE_RATE, NOSE_UP, POWER, PUSH, STRAIGHT, WHEEL_RADIUS, hub, slap,
};

/// The wheel's way up from rest and down from it. The spring carries the car by the second.
const BUMP: f32 = 0.16;
const DROOP: f32 = 0.07;
/// The last of the way up is a bump stop: as many times as stiff as the spring where it begins, and
/// by that much more at its end.
const STOP: f32 = 0.08;
const STOP_STIFFNESS: [f32; 2] = [5.0, 30.0];
/// Share of critical damping, wheel going up and down.
const DAMPING: [f32; 2] = [0.55, 0.75];
/// The anti-roll bars' stiffness beside the springs', front and rear.
const BARS: [f32; 2] = [0.55, 0.40];
/// The ray starts this far above the wheel's highest place: a hard landing still finds the road.
const REACH_UP: f32 = 0.45;
/// Greatest change of speed that a strut gives in a step beside stopping what comes (m/s).
const OFF: f32 = 1.2;
/// Of a wheel, with its share of the engine (kg·m²).
const WHEEL_INERTIA: f32 = 2.4;
/// The tyres push the body this far above the road, near its centre of mass: it leans and dives a
/// little, and never rolls over by steering alone.
const PUSHED_AT: f32 = 0.34;
/// Grip of front and rear tyres beside each other: the front lets go first.
const TYRES: [f32; 2] = [1.0, 1.16];

/// How fast a swinging tail comes to rest (1/s). It counts against the way the car really goes, so
/// that it takes nothing from a steady bend or a held slide.
const CALM: f32 = 5.0;

/// How fast the hands turn the wheel, there and back (from the middle to full, a second).
const THERE: f32 = 6.0;
const BACK: f32 = 9.0;

/// The slip angle a held key asks for: a little past the peak, where the tyre still holds and says
/// so, and more at walking pace. Where a loop or a wall presses the car down, as much as would throw
/// it off the road at a touch: there it is no more than on level road. `press` is what the road
/// carries (m/s²).
fn full(grip: Grip, speed: f32, press: f32) -> f32 {
    let level = GRAVITY + DOWNFORCE * speed * speed;
    let share = (1.25 * level / press.max(1.0)).min(1.0);
    let peak = grip.peak_angle * 1.15 + 1.2 / speed.max(3.0);
    (peak * slip_for(share)).min(LOCK)
}

/// The share of the peak's slip that gives `share` of the peak's force.
fn slip_for(share: f32) -> f32 {
    share.signum() * (1.0 - (1.0 - share.abs().min(1.0)).sqrt())
}

/// What a wheel does, for the next step and for whoever draws and hears it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// How far the hub is above where it stands at rest (metres).
    pub lift: f32,
    /// Radians a second, forwards positive, and the angle turned so far.
    pub spin: f32,
    pub turned: f32,
    /// N; 0 in the air.
    pub load: f32,
    pub surface: Surface,
    /// Slip over the slip at which the tyre holds most: above 1 it slides.
    pub slip: f32,
    /// How fast the rim scrubs over the road (m/s).
    pub scrub: f32,
    pub contact: Vector,
    pub normal: Vector,
    tyre: Tyre,
}

impl Wheel {
    #[must_use]
    pub fn grounded(&self) -> bool {
        self.load > 0.0
    }
}

/// Where a car is and how it moves.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub position: Vector,
    pub orientation: Quaternion,
    /// Of the centre of mass.
    pub velocity: Vector,
    pub spin: Vector,
}

impl Motion {
    #[must_use]
    pub fn ahead(&self) -> Vector {
        self.orientation.rotate(-Vector::Z)
    }

    #[must_use]
    pub fn up(&self) -> Vector {
        self.orientation.rotate(Vector::Y)
    }

    #[must_use]
    pub fn right(&self) -> Vector {
        self.orientation.rotate(Vector::X)
    }

    #[must_use]
    pub fn speed(&self) -> f32 {
        self.velocity.length()
    }

    /// Speed the way the car points (m/s).
    #[must_use]
    pub fn forwards(&self) -> f32 {
        self.velocity.dot(self.ahead())
    }

    /// The angle from where the car points to where it goes, right positive (radians).
    #[must_use]
    pub fn drift(&self) -> f32 {
        let (along, across) = (self.forwards(), self.velocity.dot(self.right()));
        if along.abs() + across.abs() < 1.5 {
            return 0.0;
        }
        libm::atan2f(across, along)
    }

    /// How fast the car turns to the right (radians a second).
    #[must_use]
    pub fn yaw_rate(&self) -> f32 {
        -self.spin.dot(self.up())
    }

    /// How far the nose is above the way the car goes (the angle's sine).
    #[must_use]
    pub fn nose(&self) -> f32 {
        if self.speed() < 8.0 {
            return 0.0;
        }
        -self.velocity.unit().dot(self.up())
    }

    /// The way the front axle goes, seen from the car (radians, right positive): wheels at this
    /// angle roll freely.
    #[must_use]
    pub fn going(&self) -> f32 {
        self.drift() + AXLE * self.yaw_rate() / self.speed().max(4.0)
    }
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Car {
    body: BodyId,
    prepared: PreparedCompound,
    /// About its own axes, which are the principal ones but for a hair's breadth.
    inertia: Vector,
    pub wheels: [Wheel; 4],
    /// Where the hands hold the wheel, −1 to 1.
    hand: f32,
    /// The front wheels' angle (radians, right positive).
    pub steer: f32,
    /// Seconds a pad still pushes.
    pub boost: f32,
    /// What the pad under the car makes of it.
    pub pad: Pad,
    pub throttle: f32,
    pub braking: bool,
    /// Metres along the course where a wheel last stood.
    pub along: f32,
    /// The hardest blow of the last step: change of speed (m/s).
    pub blow: f32,
    /// Whether the body scraped along something.
    pub scraping: bool,
    /// Seconds since the last wheel left the road.
    pub air: f32,
    /// How it came down, in the step in which it did.
    pub landing: Option<Landing>,
}

/// How a car came down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// Seconds it was in the air.
    pub air: f32,
    /// The nose above the road's own angle (radians); negative is nose first.
    pub off: f32,
    /// What it cost (m/s).
    pub lost: f32,
}

/// How a car stands to a pad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pad {
    /// There is none under any wheel.
    #[default]
    None,
    /// Only the wheels of one side are on it.
    Beside,
    /// It is on it, but does not go straight.
    Askew,
    /// It pushes.
    Caught,
}

/// A wheel's place on the road in one step.
#[derive(Clone, Copy, Debug, Default)]
struct Strut {
    touches: bool,
    boost: bool,
    lift: f32,
    load: f32,
    surface: Surface,
    contact: Vector,
    normal: Vector,
    road: Vector,
    forward: Vector,
    sideways: Vector,
    /// The body's speed over the road along and across the wheel.
    along: f32,
    across: f32,
    part_along: f32,
}

impl Car {
    /// Puts a car at `position` with `speed` (m/s) ahead.
    ///
    /// # Errors
    ///
    /// If the world does not take the body.
    pub fn new(
        world: &mut World,
        key: u64,
        position: Vector,
        orientation: Quaternion,
        along: f32,
    ) -> Result<Self, Error> {
        let children = BLOCKS.map(|(middle, half, share)| {
            CompoundChild::new(Shape::Box(half), middle, share * MASS)
        });
        let prepared = PreparedCompound::new(&children)?;
        let body = add_body(world, &prepared, key, position, orientation, 0.0)?;
        Ok(Self {
            body,
            prepared,
            inertia: inertia(),
            wheels: [Wheel::default(); 4],
            hand: 0.0,
            steer: 0.0,
            boost: 0.0,
            pad: Pad::None,
            throttle: 0.0,
            braking: false,
            along,
            blow: 0.0,
            scraping: false,
            air: 0.0,
            landing: None,
        })
    }

    #[must_use]
    pub fn body(&self) -> BodyId {
        self.body
    }

    /// Puts the car somewhere else, rolling ahead at `speed`.
    ///
    /// # Errors
    ///
    /// If the world does not take the body.
    pub fn place(
        &mut self,
        world: &mut World,
        position: Vector,
        orientation: Quaternion,
        speed: f32,
        along: f32,
    ) -> Result<(), Error> {
        let key = world.body(self.body).and_then(|body| body.key).unwrap_or(0);
        // Not `remove_body`: physics-engine#659.
        world.remove_bodies(&[self.body])?;
        let body = add_body(world, &self.prepared, key, position, orientation, speed)?;
        *self = Self {
            body,
            prepared: self.prepared.clone(),
            inertia: self.inertia,
            wheels: [Wheel {
                spin: speed / WHEEL_RADIUS,
                ..Wheel::default()
            }; 4],
            hand: 0.0,
            steer: 0.0,
            boost: 0.0,
            pad: Pad::None,
            throttle: 0.0,
            braking: false,
            along,
            blow: 0.0,
            scraping: false,
            air: 0.0,
            landing: None,
        };
        Ok(())
    }

    /// Where the car is.
    ///
    /// # Panics
    ///
    /// If `world` is not the one the car was put into.
    #[must_use]
    pub fn motion(&self, world: &World) -> Motion {
        let body = world.body(self.body).expect("the car's own world");
        let (position, orientation) = self.prepared.origin_pose(body.position, body.orientation);
        Motion {
            position,
            orientation,
            velocity: body.velocity,
            spin: body.angular_velocity,
        }
    }

    /// Everything that decides how the car goes on, for the state hash.
    pub fn hash(&self, world: &World, hasher: &mut Hasher) {
        if let Some(body) = world.body(self.body) {
            hasher.vector(body.position);
            hasher.vector(body.velocity);
            hasher.vector(body.angular_velocity);
            let q = body.orientation;
            [q.0, q.1, q.2, q.3].iter().for_each(|&x| hasher.real(x));
        }
        for wheel in &self.wheels {
            for x in [wheel.lift, wheel.spin, wheel.tyre.along, wheel.tyre.across] {
                hasher.real(x);
            }
        }
        for x in [self.hand, self.steer, self.boost, self.along, self.air] {
            hasher.real(x);
        }
    }

    #[must_use]
    pub fn flying(&self) -> bool {
        !self.wheels.iter().any(Wheel::grounded)
    }

    /// The forces of `dt` seconds, for the world's next step of as many.
    ///
    /// # Panics
    ///
    /// If the car's state is no longer finite, which the physics refuses.
    pub fn drive(&mut self, world: &mut World, ground: &dyn Ground, controls: Controls, dt: f32) {
        let motion = self.motion(world);
        let middle = world.body(self.body).expect("the car's own world").position;
        let (up, forwards) = (motion.up(), motion.forwards());
        self.throttle = f32::from(controls.throttle) / 255.0;
        let brake = f32::from(controls.brake) / 255.0;
        self.braking = brake > 0.05;
        (self.blow, self.scraping) = (0.0, false);

        let mut struts = [Strut::default(); 4];
        for (i, strut) in struts.iter_mut().enumerate() {
            *strut = self.strut(world, ground, &motion, middle, i);
        }
        let rest = MASS * GRAVITY / 4.0;
        for (axle, bar) in BARS.into_iter().enumerate() {
            let (left, right) = (axle * 2, axle * 2 + 1);
            let push = bar * rest / DROOP * (struts[left].lift - struts[right].lift);
            for (i, push) in [(left, push), (right, -push)] {
                if struts[i].touches {
                    struts[i].load = (struts[i].load + push).max(0.0);
                }
            }
        }
        let grounded = struts.iter().filter(|strut| strut.touches).count();
        if let Some(strut) = struts.iter().find(|strut| strut.touches) {
            self.along = strut.part_along;
        }
        self.landing = None;
        if let Some(strut) = struts.iter().find(|strut| strut.touches) {
            if self.air > FLIGHT {
                self.land(world, &motion, middle, strut.normal);
            }
            self.air = 0.0;
        } else {
            self.air += dt;
        }
        self.hold(&motion, controls, &struts, dt);

        self.pad = meets(&struts, &motion);
        self.boost = if self.pad == Pad::Caught {
            BOOST_TIME
        } else {
            (self.boost - dt).max(0.0)
        };
        // What the engine gives each wheel, and the brakes.
        let mut push = self.throttle * PUSH.min(POWER / forwards.abs().max(1.0));
        let mut stop = brake * BRAKES;
        if forwards < 1.0 && brake > 0.0 && self.throttle == 0.0 {
            // Standing: the brake drives backwards.
            push = if forwards > -BACKWARDS {
                -brake * PUSH * 0.6
            } else {
                0.0
            };
            stop = 0.0;
        }
        let share = MASS * WHEEL_RADIUS / 4.0;
        for (i, strut) in struts.iter().enumerate() {
            if grounded == 0 {
                self.freewheel(i, strut, forwards, dt);
            } else {
                self.turn_wheel(i, strut, push * share, stop * share, dt);
            }
        }
        let mut across = Vector::ZERO;
        for (i, strut) in struts.iter().enumerate() {
            if let Some(force) = self.tyre_force(i, strut, dt) {
                across += force;
                self.push(world, strut.normal * (strut.load * dt), strut.contact);
                let at = strut.contact + strut.normal * PUSHED_AT;
                self.push(world, force * dt, at);
            }
        }

        let speed = motion.speed();
        let mut air = motion.velocity * (-DRAG * speed);
        if grounded > 0 {
            let boosted = if self.boost > 0.0 { BOOST } else { 0.0 };
            air = air - up * (DOWNFORCE * forwards * forwards) + motion.ahead() * boosted;
        } else {
            air += up * (GLIDE * speed * speed * motion.nose());
        }
        self.push(world, air * (MASS * dt), middle);
        // How fast its way bends to the right (radians a second).
        let aside = motion.right().dot(across) / MASS - GRAVITY * motion.right().1;
        let bends = aside / speed.max(6.0);
        self.steady(world, &motion, middle, grounded, controls, bends, dt);
        self.scrape(world, ground, &motion, middle);
    }

    /// Comes down on a road that faces along `normal`: at the road's own angle for nothing, nose first
    /// or flat on its tail for some of its speed, the more the harder it falls.
    fn land(&mut self, world: &mut World, motion: &Motion, middle: Vector, normal: Vector) {
        let off = libm::asinf(motion.ahead().dot(normal).clamp(-1.0, 1.0));
        let falls = -motion.velocity.dot(normal);
        let along = motion.velocity + normal * falls;
        let lost = (falls.max(0.0) * slap(off)).min(along.length() * 0.5);
        self.push(world, along.unit() * (-lost * MASS), middle);
        self.landing = Some(Landing {
            air: self.air,
            off,
            lost,
        });
    }

    fn push(&self, world: &mut World, impulse: Vector, at: Vector) {
        world
            .apply_impulse(self.body, impulse, at)
            .expect("a finite car");
    }

    /// The steering: what the driver asks for becomes an angle of the front wheels.
    ///
    /// A key is on or off. A held one asks for a slip angle of the front tyres, not for an angle of
    /// the wheels: they follow the way the car really goes, and full on the key is the angle at which
    /// they hold most. Let go, they roll free, so that a car whose rear stepped out catches itself.
    fn hold(&mut self, motion: &Motion, controls: Controls, struts: &[Strut; 4], dt: f32) {
        let to = f32::from(controls.steer) / 127.0;
        let away = to != 0.0 && to * self.hand >= 0.0 && to.abs() >= self.hand.abs();
        let rate = if away { THERE } else { BACK } * dt;
        self.hand += (to - self.hand).clamp(-rate, rate);
        let speed = motion.speed();
        let help = ((speed - 3.0) / 8.0).clamp(0.0, 1.0);
        let help = if motion.forwards() < 0.0 { 0.0 } else { help };
        let grip = struts[0].surface.grip();
        // On a banked road the car would slide down: the wheels hold against it by themselves.
        let press = struts.iter().map(|strut| strut.load).sum::<f32>() / MASS;
        let down = GRAVITY * -motion.right().1;
        let need = (-down / (grip.mu * press.max(3.0))).clamp(-0.9, 0.9);
        let hang = slip_for(need) * grip.peak_angle;
        let free = (motion.going() + hang) * help;
        let most = full(grip, speed, press);
        let angle = free + self.hand * (LOCK + (most - LOCK) * help);
        self.steer = angle.clamp(-LOCK, LOCK);
    }

    /// The steering that bends the car's way by `bend` (1/m, right positive).
    #[must_use]
    pub fn asks(&self, motion: &Motion, bend: f32) -> f32 {
        let speed = motion.speed();
        let grip = self.wheels[0].surface.grip();
        if speed < 6.0 {
            return (bend * 2.0 * AXLE / LOCK).clamp(-1.0, 1.0);
        }
        let press: f32 = self.wheels.iter().map(|wheel| wheel.load).sum::<f32>() / MASS;
        let share = (speed * speed * bend / (grip.mu * press.max(3.0))).clamp(-0.99, 0.99);
        // Back along the tyre's curve from the force to the slip.
        let slip = slip_for(share) * grip.peak_angle;
        (slip / full(grip, speed, press)).clamp(-1.0, 1.0)
    }

    fn strut(
        &self,
        world: &World,
        ground: &dyn Ground,
        motion: &Motion,
        middle: Vector,
        wheel: usize,
    ) -> Strut {
        let up = motion.up();
        let top = motion.position + motion.orientation.rotate(hub(wheel)) + up * (BUMP + REACH_UP);
        let length = REACH_UP + BUMP + DROOP + WHEEL_RADIUS;
        let away = Strut {
            lift: -DROOP,
            surface: self.wheels[wheel].surface,
            ..Strut::default()
        };
        let Some(touch) = ground.cast(world, top, up * -length) else {
            return away;
        };
        if touch.normal.dot(up) < 0.25 {
            return away;
        }
        let lift = length - touch.distance - DROOP;
        let speed = motion.velocity + motion.spin.cross(touch.point - middle);
        let rest = MASS * GRAVITY / 4.0;
        let stiffness = rest / DROOP;
        let critical = 2.0 * (stiffness * rest / GRAVITY).sqrt();
        let closing = -speed.dot(touch.normal);
        let damping = critical * DAMPING[usize::from(closing < 0.0)];
        let mut load = stiffness * (lift + DROOP) + damping * closing;
        let into = lift - (BUMP - STOP);
        if into > 0.0 {
            let [soft, hard] = STOP_STIFFNESS;
            let share = into / STOP;
            load += stiffness * (soft + hard * share * share) * into + critical * closing.max(0.0);
        }
        // However it meets the road, a strut stops the body there and lets it off gently: no more,
        // or a wheel that comes down across an edge would throw the car away.
        let arm = touch.point - middle;
        let turned = self.turned_by(motion, arm.cross(touch.normal)).cross(arm);
        let light = 1.0 / MASS + turned.dot(touch.normal);
        load = load.min((closing.max(0.0) + OFF) / (light * STEP));
        let angle = if wheel < 2 { self.steer } else { 0.0 };
        let ahead = (motion.orientation * about(Vector::Y, -angle)).rotate(-Vector::Z);
        let forward = (ahead - touch.normal * ahead.dot(touch.normal)).unit();
        let sideways = forward.cross(touch.normal);
        Strut {
            touches: load > 0.0,
            boost: touch.boost,
            lift: lift.min(BUMP + 0.03),
            load: load.max(0.0),
            surface: touch.surface,
            contact: touch.point,
            normal: touch.normal,
            road: touch.ahead,
            forward,
            sideways,
            along: speed.dot(forward),
            across: speed.dot(sideways),
            part_along: touch.along,
        }
    }

    /// The wheel's speed after the step, with the tyre's answer to it: the force grows with the slip,
    /// which would swing out of hand if it were taken from the speed before.
    fn turn_wheel(&mut self, i: usize, strut: &Strut, turning: f32, stopping: f32, dt: f32) {
        let sideways = self.hand.abs() > 0.3;
        let wheel = &mut self.wheels[i];
        wheel.lift = strut.lift;
        wheel.load = strut.load;
        wheel.surface = strut.surface;
        let r = WHEEL_RADIUS;
        let grip = strut.surface.grip();
        let rim = wheel.spin * r;
        let pace = strut.along.abs().max(rim.abs());
        let patch = wheel.tyre.patch(grip, strut.load, TYRES[i / 2], pace, dt);
        let holds = patch.left_along(&wheel.tyre) * r;
        let (mut turning, mut stopping) = (turning, stopping);
        if strut.touches {
            // The tyres are driven a little past the slip at which they hold most, and braked just up
            // to it; only who brakes and steers at once gets the rear loose.
            let share = (1.0 + 0.6 * (1.3 - wheel.slip)).clamp(0.2, 1.5);
            let most = holds * share + 20.0;
            turning = turning.clamp(-most, most);
            if i < 2 || !sideways {
                stopping = stopping.min(holds * 0.98);
            }
        }
        let answer = patch.stiffness * patch.keep();
        let heavy = WHEEL_INERTIA + dt * dt * r * r * answer;
        let bent = wheel.tyre.along - dt * strut.along;
        let mut spin = (WHEEL_INERTIA * wheel.spin + dt * (turning - r * answer * bent)) / heavy;
        let most = dt * stopping / heavy;
        spin -= spin.clamp(-most, most);
        // In the air a wheel does not run away.
        wheel.spin = spin.clamp(-130.0 / r, 130.0 / r);
        wheel.turned += wheel.spin * dt;
    }

    /// In flight neither engine nor brakes turn a wheel: both move the nose, and a wheel comes down
    /// as fast as the road under it, so that a landing costs what its angle costs and no more.
    fn freewheel(&mut self, i: usize, strut: &Strut, forwards: f32, dt: f32) {
        let wheel = &mut self.wheels[i];
        (wheel.lift, wheel.load, wheel.surface) = (strut.lift, 0.0, strut.surface);
        wheel.spin += (forwards / WHEEL_RADIUS - wheel.spin) * (12.0 * dt);
        wheel.turned += wheel.spin * dt;
    }

    /// What the tyre does to the body (N).
    fn tyre_force(&mut self, i: usize, strut: &Strut, dt: f32) -> Option<Vector> {
        let wheel = &mut self.wheels[i];
        if !strut.touches {
            wheel.tyre = Tyre::default();
            (wheel.slip, wheel.scrub) = (0.0, 0.0);
            return None;
        }
        (wheel.contact, wheel.normal) = (strut.contact, strut.normal);
        let grip = strut.surface.grip();
        let rim = wheel.spin * WHEEL_RADIUS;
        let pace = strut.along.abs().max(rim.abs());
        let patch = wheel.tyre.patch(grip, strut.load, TYRES[i / 2], pace, dt);
        let [mut along, mut across] = wheel
            .tyre
            .roll(&patch, rim - strut.along, -strut.across, dt);
        // A standing tyre is a spring; its own damping keeps the car from rocking on it.
        let still = (1.0 - strut.along.abs().max(strut.across.abs()) / 2.0).max(0.0);
        let damping = 6.0 * still * strut.load.min(MASS * GRAVITY) / GRAVITY;
        across -= damping * strut.across;
        if wheel.spin.abs() < 0.05 {
            along -= damping * strut.along;
        }
        let much = (along * along + across * across).sqrt();
        if much > patch.most {
            along *= patch.most / much;
            across *= patch.most / much;
        }
        wheel.slip = wheel.tyre.slip(&grip);
        let (dx, dy) = (rim - strut.along, strut.across);
        let scrub = (dx * dx + dy * dy).sqrt();
        wheel.scrub = if wheel.slip > 0.6 { scrub } else { 0.0 };
        // The normal load of a loop is no reason to roll harder.
        let rolling = grip.rolling * MASS * GRAVITY / 4.0;
        along -= rolling * (strut.along / 0.5).clamp(-1.0, 1.0);
        Some(strut.forward * along + strut.sideways * across)
    }

    /// Turns the body by an angular impulse: a pair of opposite impulses.
    fn twist(&self, world: &mut World, middle: Vector, angular: Vector) {
        let size = angular.length();
        if size < 1e-6 {
            return;
        }
        let axis = angular * (1.0 / size);
        let other = if axis.1.abs() < 0.9 {
            Vector::Y
        } else {
            Vector::X
        };
        let arm = axis.cross(other).unit();
        let push = axis.cross(arm) * (size / 2.0);
        self.push(world, push, middle + arm);
        self.push(world, -push, middle - arm);
    }

    #[expect(clippy::too_many_arguments, reason = "one step's state")]
    /// On the road a car that spins is slowed in it. In the air the driver has a little say: the
    /// nose turns with the wheel, rises under the gas and sinks under the brake.
    fn steady(
        &self,
        world: &mut World,
        motion: &Motion,
        middle: Vector,
        grounded: usize,
        controls: Controls,
        bends: f32,
        dt: f32,
    ) {
        if grounded == 0 {
            let steer = f32::from(controls.steer) / 127.0;
            let gas = f32::from(controls.throttle) / 255.0;
            let brake = f32::from(controls.brake) / 255.0;
            // The rates it is brought to, about its own axes: nose up, nose left, left side up.
            // Left alone it follows its flight like an arrow.
            let to = if brake > 0.05 {
                -NOSE_DOWN * brake
            } else {
                NOSE_UP * gas
            };
            let pitch = if motion.speed() > 8.0 {
                NOSE_RATE * (to - motion.nose())
            } else {
                0.0
            };
            let right = motion.right();
            // It also comes level sideways by itself while it is not upside down.
            let lean = right.1;
            let level = if motion.up().1 > 0.2 {
                motion.ahead() * (1.5 * lean)
            } else {
                Vector::ZERO
            };
            let rest = motion.spin - right * motion.spin.dot(right);
            let turn = (motion.up() * (-0.7 * steer) + level - rest) * (4.0 * MASS * dt);
            // The nose answers at once: it is what one lands with.
            let nose = right * ((pitch - motion.spin.dot(right)) * (14.0 * self.inertia.0 * dt));
            self.twist(world, middle, turn + nose);
            return;
        }
        let (drift, yaw) = (motion.drift(), motion.yaw_rate());
        if motion.speed() < 6.0 || drift.abs() > 2.0 {
            return;
        }
        let past = ((drift.abs() - 0.35) / 0.4).clamp(0.0, 1.0);
        let mut slowed = CALM * self.inertia.1 * (yaw - bends);
        if yaw * drift < 0.0 {
            slowed += past * 4.0 * MASS * yaw;
        }
        self.twist(world, middle, motion.up() * (slowed * dt));
    }

    /// The body's corners on the road and along the rails: each that is in takes the impulse that
    /// stops it, with a little friction.
    fn scrape(&mut self, world: &mut World, ground: &dyn Ground, motion: &Motion, middle: Vector) {
        const FRICTION: f32 = 0.12;
        let mut velocity = motion.velocity;
        let mut spin = motion.spin;
        for corner in 0..8u8 {
            let side = |bit: u8| if corner & bit == 0 { -1.0 } else { 1.0 };
            let low = corner & 4 == 0;
            let (at, half, _) = BLOCKS[usize::from(!low)];
            let own = at
                + Vector(
                    side(1) * half.0,
                    if low { -half.1 } else { half.1 },
                    side(2) * half.2,
                );
            let from = motion.position + motion.orientation.rotate(Vector(0.0, 0.5, own.2));
            let point = motion.position + motion.orientation.rotate(own);
            let reach = point - from;
            let road = ground.cast(world, from, reach);
            let road = road.map(|touch| {
                let deep =
                    (reach.length() - touch.distance).max(0.0) * -reach.unit().dot(touch.normal);
                (deep, touch.normal)
            });
            let rail = if low {
                ground.rail(point, self.along)
            } else {
                None
            };
            for (deep, normal) in road.into_iter().chain(rail) {
                let arm = point - middle;
                let speed = velocity + spin.cross(arm);
                let closing = -speed.dot(normal);
                // Out again at most this fast, whatever the depth.
                let wanted = closing + (deep * 8.0).min(1.5);
                if wanted <= 0.0 {
                    continue;
                }
                let sliding = speed + normal * closing;
                let much = sliding.length();
                // Mostly against the push, a little against the sliding.
                let drag = if much > 0.1 {
                    sliding * (-FRICTION.min(much / wanted) / much)
                } else {
                    Vector::ZERO
                };
                let way = normal + drag;
                let light = 1.0 / MASS
                    + self
                        .turned_by(motion, arm.cross(way))
                        .cross(arm)
                        .dot(normal);
                let impulse = way * (wanted / light.max(1e-5));
                self.push(world, impulse, point);
                velocity += impulse * (1.0 / MASS);
                spin += self.turned_by(motion, arm.cross(impulse));
                self.blow = self.blow.max(closing);
                self.scraping |= much > 3.0;
            }
        }
    }

    /// The change of spin by an angular impulse.
    fn turned_by(&self, motion: &Motion, angular: Vector) -> Vector {
        let own = motion.orientation.inverse_rotate(angular);
        let inertia = self.inertia;
        motion.orientation.rotate(Vector(
            own.0 / inertia.0,
            own.1 / inertia.1,
            own.2 / inertia.2,
        ))
    }
}

/// How a car on these struts meets the pad under it.
fn meets(struts: &[Strut; 4], motion: &Motion) -> Pad {
    if !struts.iter().any(|strut| strut.boost) {
        return Pad::None;
    }
    let axle = struts.chunks(2).find(|axle| axle.iter().all(|s| s.boost));
    let Some(axle) = axle else {
        return Pad::Beside;
    };
    let road = axle[0].road;
    let straight = |way: Vector| way.dot(road) >= STRAIGHT;
    if straight(motion.velocity.unit()) && straight(motion.ahead()) {
        Pad::Caught
    } else {
        Pad::Askew
    }
}

/// Of the two boxes together, about the centre of mass (kg·m²).
fn inertia() -> Vector {
    let middle = BLOCKS
        .iter()
        .fold(Vector::ZERO, |sum, &(at, _, share)| sum + at * share);
    BLOCKS.iter().fold(Vector::ZERO, |sum, &(at, half, share)| {
        let [x, y, z] = [half.0 * half.0, half.1 * half.1, half.2 * half.2].map(|s| s / 3.0);
        let off = at - middle;
        let [a, b, c] = [off.0 * off.0, off.1 * off.1, off.2 * off.2];
        sum + Vector(y + z + b + c, x + z + a + c, x + y + a + b) * (share * MASS)
    })
}

fn add_body(
    world: &mut World,
    prepared: &PreparedCompound,
    key: u64,
    position: Vector,
    orientation: Quaternion,
    speed: f32,
) -> Result<BodyId, Error> {
    let (at, turned) = prepared.body_pose(position, orientation);
    let mut body = Body::keyed(key, Shape::Sphere(1.0), at, 1.0);
    body.orientation = turned;
    body.velocity = orientation.rotate(-Vector::Z) * speed;
    body.friction = 0.15;
    body.restitution = 0.1;
    body.angular_damping = 0.05;
    body.sleep_allowed = false;
    body.layers = SOLID;
    world.add_compound(prepared, body)
}
