//! A run: a car on a track, from the start line to the finish.
//!
//! The clock stands until the driver first accelerates and counts ticks, so a time is exact. Every
//! checkpoint has to be passed, in order. Going back to the last one costs only the time it takes.
//! A run is its track and the [`Controls`] of every tick, and goes the same way each time.

use crate::car::{Car, Controls, Motion, Pad, build};
use crate::ground::{Road, build as lay};
use crate::hash::Hasher;
use crate::math::{Quaternion, Vector, facing};
use crate::piece::{Frame, GATE, Role};
use crate::track::Course;
use crate::{STEP, STEPS, TICK, physics};
use physics_engine::approximate::World;
use std::sync::Arc;

/// A car below this height is in the sea.
pub const DROWNED: f32 = 0.6;

/// What happened in a tick, for whoever shows and sounds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Go,
    /// Passed a checkpoint: which, and the ticks.
    Split(usize, u32),
    /// Crossed the line with this many checkpoints missing.
    Missing(usize),
    Finished(u32),
    PutBack,
    /// Hit something, at this change of speed (m/s).
    Hit(f32),
    /// Came down after this many seconds in the air.
    Landed(f32),
    Boost,
    /// Left a pad that did not push, and why it did not.
    Missed(Pad),
}

/// Where a car goes back to.
#[derive(Clone, Copy, Debug)]
struct Back {
    frame: Frame,
    speed: f32,
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Run {
    pub course: Arc<Course>,
    road: Road,
    pub world: World,
    pub car: Car,
    started: bool,
    ticks: u32,
    /// Ticks at which each checkpoint was passed.
    pub splits: Vec<u32>,
    pub finished: Option<u32>,
    /// How far along the course the car has come (metres).
    farthest: f32,
    back: Back,
    airborne: f32,
    /// The best the car made of the pad it is on.
    pad: Pad,
    /// Whether it began at the start line; only then its time counts.
    whole: bool,
}

fn standing(frame: &Frame) -> (Vector, Quaternion) {
    (frame.at + frame.up * 0.01, facing(frame.ahead, frame.up))
}

impl Run {
    /// Puts a car on the start line. A new run is best cloned from one that is ready: the road is
    /// shared, so that takes no time.
    ///
    /// # Panics
    ///
    /// If the physics does not take the track, which it does for every piece.
    #[must_use]
    pub fn new(course: Arc<Course>) -> Self {
        let whole = course.parts[0].piece().role == Role::Start;
        let mut run = Self::from(Arc::clone(&course), course.spawn(), 0.0);
        run.whole = whole;
        run
    }

    /// Puts a car down at `along`, to try a place: when it accelerates it has `speed` at once. The
    /// checkpoints before that place count as passed, and the run is none that a time comes from.
    ///
    /// # Panics
    ///
    /// If the physics does not take the track, which it does for every piece.
    #[must_use]
    pub fn from(course: Arc<Course>, along: f32, speed: f32) -> Self {
        let mut world = physics();
        lay(&mut world, &course).expect("pieces the physics takes");
        let frame = course.at(along);
        let (at, turned) = standing(&frame);
        let car = Car::new(&mut world, 1, at, turned, frame.along).expect("a car");
        let passed = course.gates[..course.checkpoints()].iter();
        let passed = passed.take_while(|gate| gate.along <= along).count();
        let mut run = Self {
            road: Road(Arc::clone(&course)),
            course,
            world,
            car,
            started: false,
            ticks: 0,
            splits: vec![0; passed],
            finished: None,
            farthest: 0.0,
            back: Back { frame, speed },
            airborne: 0.0,
            pad: Pad::None,
            whole: false,
        };
        // Down on its springs.
        for _ in 0..STEPS * 100 {
            run.step(Controls::default());
        }
        run
    }

    /// Ticks on the clock.
    #[must_use]
    pub fn ticks(&self) -> u32 {
        self.finished.unwrap_or(self.ticks)
    }

    /// Ticks since the clock started, also after the finish.
    #[must_use]
    pub fn ticks_driven(&self) -> u32 {
        self.ticks
    }

    /// Whether it began at the start line.
    #[must_use]
    pub fn whole(&self) -> bool {
        self.whole
    }

    #[must_use]
    pub fn started(&self) -> bool {
        self.started
    }

    #[must_use]
    pub fn motion(&self) -> Motion {
        self.car.motion(&self.world)
    }

    /// Puts the car down at `along` with `speed`, for tests.
    ///
    /// # Panics
    ///
    /// If the physics does not take the car.
    pub fn put(&mut self, along: f32, speed: f32) {
        let frame = self.course.at(along);
        self.started = true;
        self.set(Back { frame, speed });
    }

    /// Puts the car down `off` metres to the right of the road's middle at `along`, rolling at `speed`
    /// `askew` radians to the right of the way the road goes, for tests.
    ///
    /// # Panics
    ///
    /// If the physics does not take the car.
    pub fn put_beside(&mut self, along: f32, off: f32, askew: f32, speed: f32) {
        let mut frame = self.course.at(along);
        let (ahead, right) = (frame.ahead, frame.right());
        frame.at += right * off;
        frame.ahead = ahead * libm::cosf(askew) + right * libm::sinf(askew);
        self.started = true;
        self.set(Back { frame, speed });
    }

    fn set(&mut self, back: Back) {
        let (at, turned) = standing(&back.frame);
        self.car
            .place(&mut self.world, at, turned, back.speed, back.frame.along)
            .expect("a finite place");
        self.airborne = 0.0;
        self.pad = Pad::None;
    }

    fn step(&mut self, controls: Controls) -> f32 {
        self.car.drive(&mut self.world, &self.road, controls, STEP);
        let mut hit = self.car.blow;
        let report = self.world.step(f64::from(STEP)).expect("a finite world");
        for contact in &report.contact_impulses {
            if [contact.a, contact.b].contains(&self.car.body()) {
                hit = hit.max(contact.normal_impulse / build::MASS);
            }
        }
        hit
    }

    /// One tick, and what happened in it.
    pub fn tick(&mut self, mut controls: Controls) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.started {
            if controls.throttle == 0 {
                return events;
            }
            self.started = true;
            events.push(Event::Go);
            if self.back.speed > 0.0 {
                self.set(self.back);
            }
        }
        self.ticks += 1;
        if self.finished.is_some() {
            // Over the line the car stops by itself.
            controls = Controls::default();
            if self.motion().forwards() > 2.0 {
                controls.brake = 255;
            }
        }
        let (before, boost) = (self.motion().position, self.car.boost);
        let mut hit = 0.0f32;
        for _ in 0..STEPS {
            hit = hit.max(self.step(controls));
            self.pad = self.pad.max(self.car.pad);
        }
        if self.car.pad == Pad::None {
            match std::mem::take(&mut self.pad) {
                Pad::None | Pad::Caught => {}
                missed => events.push(Event::Missed(missed)),
            }
        }
        if hit > 1.0 {
            events.push(Event::Hit(hit));
        }
        if self.car.boost > boost && boost == 0.0 {
            events.push(Event::Boost);
        }
        if self.car.flying() {
            self.airborne += TICK;
        } else {
            if self.airborne > 0.25 {
                events.push(Event::Landed(self.airborne));
            }
            self.airborne = 0.0;
        }
        self.farthest = self.farthest.max(self.car.along);
        let motion = self.motion();
        if self.finished.is_none() {
            self.gates(before, &motion, &mut events);
        }
        let drowned = motion.position.1 < DROWNED;
        if self.finished.is_none() && (controls.respawn || drowned) {
            self.set(self.back);
            events.push(Event::PutBack);
        }
        events
    }

    fn gates(&mut self, before: Vector, motion: &Motion, events: &mut Vec<Event>) {
        let checkpoints = self.course.checkpoints();
        let next = self.splits.len();
        let crosses = |frame: &Frame| {
            let (from, to) = (before - frame.at, motion.position - frame.at);
            let (side, over) = (to.dot(frame.right()), to.dot(frame.up));
            from.dot(frame.ahead) < 0.0
                && to.dot(frame.ahead) >= 0.0
                && side.abs() < frame.half + 0.5
                && (-1.0..GATE).contains(&over)
        };
        if next < checkpoints && crosses(&self.course.gates[next].frame) {
            let gate = self.course.gates[next];
            self.splits.push(self.ticks);
            self.back = Back {
                frame: Frame {
                    along: gate.along,
                    ..gate.frame
                },
                speed: motion.forwards().max(0.0),
            };
            events.push(Event::Split(next, self.ticks));
        }
        if self
            .course
            .finish()
            .is_some_and(|gate| crosses(&gate.frame))
        {
            let missing = checkpoints - self.splits.len();
            if missing == 0 {
                self.finished = Some(self.ticks);
                events.push(Event::Finished(self.ticks));
            } else {
                events.push(Event::Missing(missing));
            }
        }
    }

    /// How far along the course the car has come (metres).
    #[must_use]
    pub fn farthest(&self) -> f32 {
        self.farthest
    }

    /// The hash of everything that decides how the run goes on.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = Hasher::default();
        hasher.word(u64::from(self.ticks));
        hasher.word(self.splits.len() as u64);
        self.car.hash(&self.world, &mut hasher);
        hasher.finish()
    }
}
