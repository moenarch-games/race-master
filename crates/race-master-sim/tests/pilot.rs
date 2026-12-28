//! The account of the time between two runs, and the pilot who is to be under gold on every track.

use race_master_sim::account::{Cause, Loss, Trail, compare};
use race_master_sim::driver::{SKILLS, Skill};
use race_master_sim::generate::{Generator, TrackId};
use race_master_sim::pilot::{Plan, Search};
use race_master_sim::replay::{Attempt, Recording};
use race_master_sim::run::Run;
use race_master_sim::series::SERIES;
use race_master_sim::track::{Builder, Side, Track};
use std::sync::Arc;

const GOLD: Skill = SKILLS[2];

fn trail(fresh: &Run, recording: &Recording) -> Trail {
    let (mut run, mut trail) = (fresh.clone(), Trail::default());
    for &controls in &recording.controls {
        let events = run.tick(controls);
        trail.note(&run, controls, &events);
    }
    trail
}

/// What the first lost to the second, and the seconds between them.
fn between(track: &Track, skills: [Skill; 2]) -> (Vec<Loss>, f32) {
    let fresh = Run::new(Arc::new(track.check().expect("a track")));
    let runs = skills.map(|skill| {
        let run = Attempt::new(fresh.clone(), skill).finish(track);
        run.unwrap_or_else(|trouble| panic!("{} {trouble:?}", skill.name))
    });
    let trails = [0, 1].map(|i| trail(&fresh, &runs[i]));
    let losses = compare(
        &fresh.course,
        &trails[0],
        &trails[1],
        0.0,
        fresh.course.length,
    );
    (
        losses,
        (f64::from(runs[0].time) - f64::from(runs[1].time)) as f32 / 100.0,
    )
}

fn lost(losses: &[Loss], by: impl Fn(Cause) -> bool) -> f32 {
    let of = losses.iter().filter(|loss| by(loss.cause));
    of.map(|loss| loss.time).sum()
}

fn built(ids: &[&str]) -> Track {
    let start = Builder::new(6);
    ids.iter().fold(start, |track, id| track.with(id)).track
}

#[test]
fn the_account_comes_to_the_time_between_two_runs() {
    for entry in [&SERIES[2], &SERIES[7]] {
        for pair in [[SKILLS[0], SKILLS[1]], [SKILLS[1], GOLD], [GOLD, SKILLS[1]]] {
            let (losses, time) = between(&entry.track(), pair);
            let sum = lost(&losses, |_| true);
            // The road goes on for some metres behind the line.
            assert!((sum - time).abs() < 0.25, "{}: {sum} {time}", entry.name);
        }
    }
}

#[test]
fn a_pad_that_was_left_pays_for_the_whole_straight_behind_it() {
    let mut track = built(&["start", "straight-2", "boost", "straight-2", "finish"]);
    track.parts[2].pad = Side::Left;
    let meek = Skill {
        brave: false,
        ..GOLD
    };
    let (losses, time) = between(&track, [meek, GOLD]);
    let pads = lost(&losses, |cause| matches!(cause, Cause::Pad(_)));
    assert!(
        time > 0.1 && pads > 0.8 * time,
        "{pads} of {time}: {losses:?}"
    );
    assert_eq!(losses[0].part, 2);
}

#[test]
fn a_flight_on_the_gas_pays_for_its_landing() {
    let ids = [
        "start",
        "straight-2",
        "straight-2",
        "jump-1",
        "straight-2",
        "finish",
    ];
    let blunt = Skill {
        flies: false,
        ..GOLD
    };
    let (losses, time) = between(&built(&ids), [blunt, GOLD]);
    let flown = lost(&losses, |cause| {
        matches!(cause, Cause::High | Cause::Low | Cause::Air)
    });
    assert!(time > 0.1 && flown > 0.8 * time, "{flown} of {time}");
}

#[test]
fn going_back_pays_for_itself() {
    let entry = &SERIES[0];
    let track = entry.track();
    let fresh = Run::new(Arc::new(track.check().expect("a track")));
    let gold = Attempt::new(fresh.clone(), GOLD).finish(&track);
    let gold = gold.expect("it finishes");
    // The same driver, but two seconds behind the first checkpoint it goes back.
    let (mut attempt, mut mine) = (Attempt::new(fresh.clone(), GOLD), Trail::default());
    let due = gold.splits[0] + 200;
    while attempt.run.finished.is_none() {
        let motion = attempt.run.motion();
        let mut controls = attempt.driver.drive(&attempt.run.car, &motion);
        controls.respawn = attempt.run.ticks() == due;
        let events = attempt.run.tick(controls);
        mine.note(&attempt.run, controls, &events);
    }
    let length = fresh.course.length;
    let losses = compare(&fresh.course, &mine, &trail(&fresh, &gold), 0.0, length);
    let back = lost(&losses, |cause| cause == Cause::Back);
    let time = (attempt.run.ticks() - gold.time) as f32 / 100.0;
    assert!(time > 1.5 && back > 0.8 * time, "{back} of {time}");
}

#[test]
fn less_grip_is_lost_at_the_bend_and_not_elsewhere() {
    let ids = [
        "start",
        "straight-2",
        "straight-2",
        "bend-2-r",
        "straight-2",
        "finish",
    ];
    let timid = Skill { grip: 0.6, ..GOLD };
    let (losses, time) = between(&built(&ids), [timid, GOLD]);
    let at_bend: f32 = losses
        .iter()
        .filter(|loss| (2..=4).contains(&loss.part))
        .map(|loss| loss.time)
        .sum();
    assert!(time > 0.1 && at_bend > 0.8 * time, "{at_bend} of {time}");
    let first = losses[0].cause;
    assert!(matches!(first, Cause::Early | Cause::Slow), "{first:?}");
}

#[test]
fn the_pilot_is_under_gold_and_everybody_finds_the_same() {
    let made = Generator::new(TrackId { seed: 1, level: 0 }).finish().0;
    let made = made.expect("a track");
    let fresh = Run::new(Arc::clone(&made.course));
    let gold = made.runs[2].time;
    let search = Search::new(made.track.clone(), fresh.clone(), gold);
    let whole = search.clone().finish();
    // In slices of another size, as beside a game.
    let mut slices = search;
    while !slices.step(777) {}
    let (plan, run) = whole.pilot().expect("a pilot");
    assert_eq!(slices.pilot(), Some((plan, run)));
    assert!(run.time + 20 <= gold, "{} against {gold}", run.time);
    // The plan is all there is to know: its text gives the same run.
    let text = plan.to_text();
    let read = Plan::from_text(&text, &made.course).expect("a plan");
    assert_eq!(&read, plan);
    let known = Search::known(made.track.clone(), fresh, read).finish();
    assert_eq!(known.pilot(), Some((plan, run)));
    assert_eq!(Plan::from_text(&text[1..], &made.course), None);
    assert_eq!(Plan::from_text("nonsense", &made.course), None);
}
