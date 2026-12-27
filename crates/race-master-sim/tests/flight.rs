//! What a jump asks of a driver, what the drivers make of it, and that every seed gives a track.

use race_master_sim::car::{Controls, Landing};
use race_master_sim::driver::{SKILLS, Skill};
use race_master_sim::generate::{Generator, LEVELS, TrackId};
use race_master_sim::replay::Attempt;
use race_master_sim::run::{Event, Run};
use race_master_sim::track::{Builder, Course};
use std::sync::Arc;

const GOLD: Skill = SKILLS[2];
const BLUNT: Skill = Skill {
    flies: false,
    ..GOLD
};

fn course(pieces: &[&str]) -> Arc<Course> {
    let mut builder = Builder::new(8);
    for piece in pieces {
        builder = builder.with(piece);
    }
    Arc::new(builder.track.check().expect("a track"))
}

const GAS: Controls = Controls {
    steer: 0,
    throttle: 255,
    brake: 0,
    respawn: false,
};
const BRAKE: Controls = Controls {
    throttle: 0,
    brake: 255,
    ..GAS
};
const OFF: Controls = Controls { throttle: 0, ..GAS };

/// Leaves a ramp at 234 km/h, does `first` in the air and from `at` seconds on `then`: how it came
/// down and where, and the ticks to a place 300 m behind the edge.
fn leap(first: Controls, at: f32, then: Controls) -> (Landing, f32, u32) {
    let road = [
        "start",
        "straight-2",
        "jump-1",
        "straight-2",
        "straight-2",
        "straight-2",
        "finish",
    ];
    let mut run = Run::new(course(&road));
    let edge = run.course.begins[2] + 32.0;
    run.put(edge - 40.0, 65.0);
    let mut down = None;
    for tick in 0.. {
        let flies = run.car.flying() && down.is_none();
        let controls = match flies {
            true if run.car.air < at => first,
            true => then,
            false => GAS,
        };
        for event in run.tick(controls) {
            if let Event::Landed(landing) = event {
                down.get_or_insert((landing, run.car.along - edge));
            }
        }
        if run.car.along > edge + 300.0 {
            let (landing, place) = down.expect("a landing");
            return (landing, place, tick);
        }
        assert!(tick < 2000, "it got stuck");
    }
    unreachable!()
}

#[test]
fn the_feet_decide_where_a_car_comes_down_and_what_that_costs() {
    let (gas, off, brake) = (
        leap(GAS, 9.0, GAS),
        leap(OFF, 9.0, OFF),
        leap(BRAKE, 9.0, BRAKE),
    );
    // The gas carries it farther and onto its tail, the brake brings it down soon and nose first.
    assert!(gas.1 > off.1 + 5.0 && off.1 > brake.1 + 10.0);
    assert!(gas.0.off > 0.15 && brake.0.off < -0.3, "{gas:?} {brake:?}");
    assert!(gas.0.lost > 5.0 && brake.0.lost > 5.0, "{gas:?} {brake:?}");
    // Down with the brake and the nose up in time costs nothing, and is faster than all of them.
    let best = (90..125)
        .map(|at| leap(BRAKE, at as f32 / 100.0, GAS))
        .min_by_key(|leap| leap.2)
        .expect("a leap");
    assert!(best.0.lost < 1.0, "{best:?}");
    for careless in [gas, off, brake] {
        assert!(best.2 + 15 <= careless.2, "{best:?} against {careless:?}");
    }
}

#[test]
fn the_fastest_driver_flies_and_it_pays() {
    let road = [
        "start",
        "straight-2",
        "straight-2",
        "straight-2",
        "jump-1",
        "straight-2",
        "straight-2",
        "straight-2",
        "finish",
    ];
    let course = course(&road);
    let drive = |skill| {
        let mut attempt = Attempt::new(Run::new(Arc::clone(&course)), skill);
        let mut lost = 0.0;
        while attempt.tick().is_none() {
            lost += attempt.run.car.landing.map_or(0.0, |landing| landing.lost);
        }
        (attempt.run.finished.expect("it finishes"), lost)
    };
    let (gold, blunt) = (drive(GOLD), drive(BLUNT));
    assert!(gold.1 < 1.0 && blunt.1 > 1.0, "{gold:?} {blunt:?}");
    assert!(gold.0 + 15 <= blunt.0, "{gold:?} against {blunt:?}");
}

#[test]
fn every_seed_gives_a_track() {
    std::thread::scope(|scope| {
        for level in 0..LEVELS {
            scope.spawn(move || {
                for seed in 100..110 {
                    let made = Generator::new(TrackId { seed, level }).finish().0;
                    assert!(made.is_some(), "seed {seed} of level {level}");
                }
            });
        }
    });
}
