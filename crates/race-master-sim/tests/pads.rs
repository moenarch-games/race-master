//! What a pad asks of a car, what a driver makes of it, and that every generated track has one worth
//! leaving one's way for.

use race_master_sim::car::{Controls, Pad};
use race_master_sim::driver::{Aim, Line, SKILLS, Skill};
use race_master_sim::generate::{Generator, LEVELS, TrackId};
use race_master_sim::replay::Attempt;
use race_master_sim::run::{Event, Run};
use race_master_sim::track::{Builder, Course, Side, Track};
use std::sync::Arc;

const GOLD: Skill = SKILLS[2];
const MEEK: Skill = Skill {
    brave: false,
    ..GOLD
};

fn course(pad: Side, pieces: &[&str]) -> Arc<Course> {
    let mut builder = Builder::new(6);
    builder.pad = pad;
    for piece in pieces {
        builder = builder.with(piece);
    }
    Arc::new(builder.track.check().expect("a track"))
}

/// Rolls over a straight with a pad at 40 m/s, `off` metres beside the middle and `askew` radians
/// from straight ahead, and says what came of the pad and how fast the car then is.
fn roll(pad: Side, off: f32, askew: f32) -> (Vec<Event>, f32) {
    let road = ["start", "straight-2", "boost", "straight-2", "finish"];
    let course = course(pad, &road);
    let mut run = Run::new(Arc::clone(&course));
    // So that it is `off` beside the middle where the pad begins.
    let before = 24.0;
    run.put_beside(
        128.0 + 8.0 - before,
        off - before * libm::tanf(askew),
        askew,
        40.0,
    );
    let mut events = Vec::new();
    for _ in 0..120 {
        events.extend(run.tick(Controls::new(0.0, 0.3, 0.0)));
    }
    (events, run.motion().speed())
}

#[test]
fn a_pad_pushes_only_a_car_that_is_on_it_and_goes_straight() {
    let right = 4.2;
    for (pad, middle) in [
        (Side::Middle, 0.0),
        (Side::Right, right),
        (Side::Left, -right),
    ] {
        for off in [-1.5, 0.0, 1.5] {
            let (events, speed) = roll(pad, middle + off, 0.0);
            assert!(events.contains(&Event::Boost), "{pad:?} {off}: {events:?}");
            assert!(speed > 48.0, "{pad:?} {off}: {speed}");
        }
    }
    let cases = [
        // Half beside it, askew over it, and past it.
        (Side::Middle, 2.6, 0.0, Some(Pad::Beside)),
        (Side::Middle, -1.2, 0.2, Some(Pad::Askew)),
        (Side::Right, 0.0, 0.0, None),
    ];
    for (pad, off, askew, missed) in cases {
        let (events, speed) = roll(pad, off, askew);
        assert!(!events.contains(&Event::Boost), "{pad:?} {off}: {events:?}");
        assert!(speed < 42.0, "{pad:?} {off}: {speed}");
        let told = events.iter().find_map(|event| match event {
            Event::Missed(why) => Some(*why),
            _ => None,
        });
        assert_eq!(told, missed, "{pad:?} {off}");
    }
}

#[test]
fn only_the_fastest_driver_leaves_its_way_for_a_pad_and_it_pays() {
    let road = [
        "start",
        "straight-2",
        "straight",
        "boost",
        "straight-2",
        "straight-2",
    ];
    let road = [&road[..], &["straight-2", "finish"]].concat();
    let course = course(Side::Left, &road);
    let aims = SKILLS.map(|skill| Line::new(&course, &skill, 0.0).aims);
    assert_eq!(aims, [[Aim::Pass], [Aim::Pass], [Aim::Take]]);
    let time = |skill| {
        let mut attempt = Attempt::new(Run::new(Arc::clone(&course)), skill);
        while attempt.tick().is_none() {}
        attempt.run.finished.expect("it finishes")
    };
    assert!(time(GOLD) + 30 < time(MEEK));
}

/// Gold asks for something that bronze and silver do not, on every track that is handed out.
#[test]
fn every_generated_track_rewards_the_brave() {
    let time = |track: &Track, skill| {
        let course = Arc::new(track.check().expect("a track"));
        let mut attempt = Attempt::new(Run::new(course), skill);
        while attempt.tick().is_none() {}
        attempt.run.finished
    };
    for level in 0..LEVELS {
        let id = TrackId { seed: 3, level };
        let made = Generator::new(id).finish().0.expect("a track");
        let gold = made.runs[2].time;
        if let Some(meek) = time(&made.track, MEEK) {
            assert!(gold + 15 <= meek, "level {level}: {gold} against {meek}");
        }
    }
}
