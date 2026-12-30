//! The proving ground: what the car does, in numbers. The tests hold these numbers to the table in
//! `docs/handling.md`, so a change to the tuning or to physics-engine shows as a difference.
//!
//! Every test drives the real car in a real world by [`Controls`], as a player would.

use crate::car::{Car, Controls, Motion};
use crate::driver::{Driver, SKILLS, SPACING};
use crate::math::{Quaternion, Vector};
use crate::piece::{Join, PIECES, Piece, Role};
use crate::run::{Event, Run};
use crate::surface::Surface;
use crate::track::Builder;
use crate::{STEP, STEPS, TICK, physics};
use physics_engine::approximate::World;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const KMH: f32 = 1.0 / 3.6;

/// The car alone on endless level road.
pub struct Trial {
    pub world: World,
    pub car: Car,
    pub surface: Surface,
    pub time: f32,
}

impl Trial {
    /// # Panics
    ///
    /// If the physics does not take the car.
    #[must_use]
    pub fn new(surface: Surface, speed: f32) -> Self {
        let mut world = physics();
        let mut car =
            Car::new(&mut world, 1, Vector::ZERO, Quaternion::IDENTITY, 0.0).expect("a car");
        car.place(&mut world, Vector::ZERO, Quaternion::IDENTITY, speed, 0.0)
            .expect("a car");
        Self {
            world,
            car,
            surface,
            time: 0.0,
        }
    }

    pub fn tick(&mut self, controls: Controls) {
        for _ in 0..STEPS {
            self.car
                .drive(&mut self.world, &self.surface, controls, STEP);
            self.world.step(f64::from(STEP)).expect("a step");
        }
        self.time += TICK;
    }

    #[must_use]
    pub fn motion(&self) -> Motion {
        self.car.motion(&self.world)
    }

    /// Throttle and brake that hold `speed`.
    #[must_use]
    pub fn pedals(&self, speed: f32) -> (f32, f32) {
        let off = speed - self.motion().speed();
        (
            (off * 0.6 + 0.3).clamp(0.0, 1.0),
            (-off * 0.2 - 0.1).clamp(0.0, 1.0),
        )
    }
}

/// The car on one surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct Handling {
    /// km/h.
    pub top_speed: f32,
    /// Seconds from rest to 100 and to 200 km/h.
    pub to_hundred: f32,
    pub to_two_hundred: f32,
    /// Metres from 200 km/h to rest.
    pub braking: f32,
    /// The bend a held key gives at 80, 160 and 240 km/h (radius in metres).
    pub bends: [f32; 3],
    /// Seconds from a key going down at 160 km/h until the car turns at nine tenths of that.
    pub answer: f32,
    /// The steepest slide after a dab of the brake in a bend at 140 km/h (degrees), and the seconds
    /// from letting go until the car is straight again.
    pub slide: f32,
    pub caught: f32,
}

impl Handling {
    /// The columns of the table in `docs/handling.md`: name, unit, and how far a later build may be
    /// off before the tests say so.
    pub const COLUMNS: [(&str, &str, f32); 10] = [
        ("Top speed", "km/h", 5.0),
        ("0 to 100", "s", 0.1),
        ("0 to 200", "s", 0.2),
        ("200 to 0", "m", 4.0),
        ("Bend at 80", "m", 2.0),
        ("at 160", "m", 4.0),
        ("at 240", "m", 8.0),
        ("Answer", "s", 0.04),
        ("Slide", "°", 5.0),
        ("Caught in", "s", 0.2),
    ];

    #[must_use]
    pub fn row(&self) -> [f32; 10] {
        [
            self.top_speed,
            self.to_hundred,
            self.to_two_hundred,
            self.braking,
            self.bends[0],
            self.bends[1],
            self.bends[2],
            self.answer,
            self.slide,
            self.caught,
        ]
    }

    #[must_use]
    pub fn measure(surface: Surface) -> Self {
        let mut handling = Self::default();
        let mut trial = Trial::new(surface, 0.0);
        while trial.time < 60.0 {
            let speed = trial.motion().forwards() / KMH;
            for (mark, time) in [
                (100.0, &mut handling.to_hundred),
                (200.0, &mut handling.to_two_hundred),
            ] {
                if speed >= mark && *time == 0.0 {
                    *time = trial.time;
                }
            }
            trial.tick(Controls::new(0.0, 1.0, 0.0));
        }
        handling.top_speed = trial.motion().forwards() / KMH;

        let mut trial = Trial::new(surface, 200.0 * KMH);
        while trial.motion().forwards() > 0.5 && trial.time < 60.0 {
            trial.tick(Controls::new(0.0, 0.0, 1.0));
        }
        handling.braking = trial.motion().position.length();

        for (i, speed) in [80.0, 160.0, 240.0].into_iter().enumerate() {
            let speed = speed * KMH;
            let mut trial = Trial::new(surface, speed);
            let (mut rates, mut yaws) = (Vec::new(), Vec::new());
            for _ in 0..250 {
                let before = trial.motion().velocity;
                let (throttle, brake) = trial.pedals(speed);
                trial.tick(Controls::new(1.0, throttle, brake));
                let motion = trial.motion();
                let turn = before.cross(motion.velocity).1 / before.dot(motion.velocity);
                rates.push((motion.speed(), -turn / TICK));
                yaws.push(motion.yaw_rate());
            }
            let last = &rates[150..];
            let mean = |f: &dyn Fn(&(f32, f32)) -> f32| {
                last.iter().map(f).sum::<f32>() / last.len() as f32
            };
            let (pace, rate) = (mean(&|r| r.0), mean(&|r| r.1));
            handling.bends[i] = pace / rate;
            if i == 1 {
                let there = yaws.iter().position(|&yaw| yaw >= 0.9 * rate);
                handling.answer = there.map_or(9.0, |tick| tick as f32 * TICK);
            }
        }

        let mut trial = Trial::new(surface, 140.0 * KMH);
        for tick in 0..400 {
            let controls = match tick {
                0..40 => Controls::new(1.0, 0.6, 0.0),
                40..70 => Controls::new(1.0, 0.0, 1.0),
                70..110 => Controls::new(1.0, 1.0, 0.0),
                _ => Controls::new(0.0, 1.0, 0.0),
            };
            trial.tick(controls);
            let drift = trial.motion().drift().abs().to_degrees();
            if tick < 110 {
                handling.slide = handling.slide.max(drift);
            } else if drift > 4.0 {
                handling.caught = (tick - 109) as f32 * TICK;
            }
        }
        handling
    }
}

/// What a pair of pieces does to a car that drives over them.
#[derive(Clone, Debug)]
pub struct Crossing {
    pub pieces: [String; 2],
    pub surface: Surface,
    /// Which skill's speed and line, and the speed at the join (m/s).
    pub skill: usize,
    pub speed: f32,
    /// Whether the plan says that it can be done at all: no car comes out of a tight bend fast enough
    /// for a jump. The generator does not lay such a pair.
    pub possible: bool,
    /// It came to the end of the second piece.
    pub through: bool,
    /// The hardest knock of the body on the road (m/s), off jumps and drops.
    pub knock: f32,
    /// The greatest jump of the wheels' load within the metre around the join, as a share of the
    /// weight.
    pub jolt: f32,
}

/// The pieces that lead from level road to what `join` asks for, and back.
fn leading(join: Join) -> &'static str {
    match join {
        Join::Flat => "straight",
        Join::Up => "climb-in",
        Join::Down => "fall-in",
    }
}

fn trailing(join: Join) -> &'static str {
    match join {
        Join::Flat => "straight",
        Join::Up => "climb-out",
        Join::Down => "fall-out",
    }
}

/// Drives over every pair of pieces that can adjoin, on `surface`, as fast as each skill would.
///
/// # Panics
///
/// If a pair cannot be laid.
#[must_use]
pub fn crossings(surface: Surface) -> Vec<Crossing> {
    let inner = |i: &usize| matches!(PIECES[*i].role, Role::Road | Role::Gate);
    let all = (0..PIECES.len()).filter(inner);
    let pairs: Vec<(usize, usize)> = all
        .flat_map(|a| (0..PIECES.len()).filter(inner).map(move |b| (a, b)))
        .filter(|&(a, b)| PIECES[a].leaves == PIECES[b].enters)
        // Two bowls lead back over themselves.
        .filter(|&(a, b)| !overlap(a, b))
        .filter(|&(a, b)| surface == Surface::Tarmac || PIECES[a].dirt || PIECES[b].dirt)
        .collect();
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(&pair) = pairs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let crossings = pair_crossings(pair, surface);
                    done.lock().expect("a list").push((pair, crossings));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("a list");
    done.sort_unstable_by_key(|(pair, _)| *pair);
    done.into_iter()
        .flat_map(|(_, crossings)| crossings)
        .collect()
}

/// Whether the second of two pieces would stand in the first or in the way to it.
fn overlap(a: usize, b: usize) -> bool {
    let mut builder = Builder::new(12);
    let way = builder.push(Piece::number(leading(PIECES[a].enters)).expect("a piece"));
    let first = builder.push(a as u8);
    let second = builder.push(b as u8);
    let mut before = way.cells().chain(first.cells());
    before.any(|(cell, low, high)| {
        let mut others = second.cells();
        others.any(|(other, from, to)| cell == other && from < high && low < to)
    })
}

fn pair_crossings((a, b): (usize, usize), surface: Surface) -> Vec<Crossing> {
    let (first, second) = (&PIECES[a], &PIECES[b]);
    let mut builder = Builder::new(HIGH).with("start").with("straight-2");
    builder = builder.with("straight-2").with("boost").with("straight-2");
    builder = builder.with(leading(first.enters));
    builder.surface = surface;
    builder.push(a as u8);
    builder.push(b as u8);
    builder.surface = Surface::Tarmac;
    let builder = builder.with(trailing(second.leaves)).with("straight-2");
    let track = builder.with("straight-2").with("finish").track;
    // Two pieces cannot cross each other but one may cross the way in: no matter here.
    let course = Arc::new(track.way().expect("a way"));
    let pieces = || [first.id.clone(), second.id.clone()];
    let skills = SKILLS.iter().enumerate();
    skills
        .map(|(skill, level)| cross(&course, skill, level, pieces(), surface))
        .collect()
}

/// The level a crossing's track begins on: two half loops down lead sixteen lower, and the sea must
/// not end the drive.
const HIGH: i32 = 24;

/// The parts of a crossing's track: the pair is the seventh and eighth.
const PAIR: usize = 6;

fn cross(
    course: &Arc<crate::track::Course>,
    skill: usize,
    level: &crate::driver::Skill,
    pieces: [String; 2],
    surface: Surface,
) -> Crossing {
    let from = course.begins[PAIR] - 60.0;
    let join = course.begins[PAIR + 1];
    let end = course.begins[PAIR + 2];
    let mut run = Run::new(Arc::clone(course));
    let driver = Driver::new(course, *level);
    let place = (from / SPACING) as usize;
    run.put(from, driver.line.places[place].expected);
    let mut crossing = Crossing {
        pieces,
        surface,
        skill,
        speed: 0.0,
        possible: driver.line.too_slow().is_none_or(|along| along > end),
        through: false,
        knock: 0.0,
        jolt: 0.0,
    };
    let flies = [PAIR, PAIR + 1, PAIR + 2]
        .iter()
        .any(|&i| course.parts[i].piece().deck.len() > 1);
    let mut before: Option<f32> = None;
    let mut flew = 0;
    for _ in 0..2500 {
        let motion = run.motion();
        let controls = driver.drive(&run.car, &motion);
        let events = run.tick(controls);
        if events.contains(&Event::PutBack) {
            break;
        }
        let along = run.car.along;
        if !flies && !run.car.scraping {
            crossing.knock = crossing.knock.max(run.car.blow);
        }
        flew = if run.car.flying() {
            30
        } else {
            (flew - 1).max(0)
        };
        if along < join {
            crossing.speed = motion.speed();
        }
        let load: f32 = run.car.wheels.iter().map(|wheel| wheel.load).sum::<f32>()
            / (crate::car::build::MASS * crate::GRAVITY);
        // Where a car may come down on the join, the landing is what one feels.
        if !flies && (along - join).abs() < 2.0 {
            // Coming down after a crest is not the join's doing.
            if let Some(before) = before.filter(|_| flew == 0) {
                crossing.jolt = crossing.jolt.max((load - before).abs());
            }
            before = Some(load);
        }
        if along > end + 8.0 {
            crossing.through = true;
            break;
        }
    }
    crossing
}
