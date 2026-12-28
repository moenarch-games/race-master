//! Prints state hashes for `scripts/cross-build-hashes.sh`, one a line:
//! `run SEED LEVEL` has the gold driver drive a generated track, a hash every tick, and
//! `pilot SEED LEVEL` looks for the pilot's way and prints its plan and its run's end, and
//! `tracks COUNT` makes that many tracks and prints their texts and the drivers' times, and `built`
//! builds one as somebody in the editor would, a stretch by the generator included, and has the
//! drivers try it.

use race_master_sim::driver::SKILLS;
use race_master_sim::edit::{Draft, Edit, swapped};
use race_master_sim::generate::{Generator, LEVELS, Stretch, TrackId};
use race_master_sim::medals::{Medals, Trial};
use race_master_sim::piece::Piece;
use race_master_sim::pilot::Search;
use race_master_sim::replay::Attempt;
use race_master_sim::run::Run;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Placed, Side, Spot, Track};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u32>().ok()).unwrap_or(1);
    let make = |seed, level| Generator::new(TrackId { seed, level }).finish().0;
    if args.first().is_some_and(|arg| arg == "tracks") {
        for seed in 0..number(1) {
            match make(seed, (seed % u32::from(LEVELS)) as u8) {
                Some(made) => {
                    let times: Vec<u32> = made.runs.iter().map(|run| run.time).collect();
                    println!("{seed} {} {times:?}", made.track.to_text());
                }
                None => println!("{seed} gave up"),
            }
        }
        return;
    }
    if args.first().is_some_and(|arg| arg == "built") {
        return built();
    }
    let made = make(number(1), number(2) as u8).expect("a seed that gives a track");
    if args.first().is_some_and(|arg| arg == "pilot") {
        let fresh = Run::new(made.course);
        let search = Search::new(made.track, fresh.clone(), made.runs[2].time).finish();
        let (plan, run) = search.pilot().expect("a pilot");
        let end = run.replay(fresh).expect("the same run").state_hash();
        println!("{} {} {} {end:016x}", search.work, plan.to_text(), run.time);
        return;
    }
    let mut attempt = Attempt::new(Run::new(made.course), SKILLS[2]);
    loop {
        let result = attempt.tick();
        println!(
            "{} {:016x}",
            attempt.run.ticks_driven(),
            attempt.run.state_hash()
        );
        if let Some(result) = result {
            println!("{result:?} {:?}", attempt.run.finished);
            break;
        }
    }
}

/// Lays the piece at the open end.
fn lay(draft: &mut Draft, id: &str, rails: bool) {
    let track = draft.track();
    let start = Spot {
        level: 8,
        ..Spot::default()
    };
    let part = Placed {
        piece: Piece::number(id).expect("a piece"),
        at: track
            .ends()
            .last()
            .map_or(start, |&end| track.parts[end].exit()),
        surface: Surface::Tarmac,
        rails,
        pad: Side::Middle,
    };
    let edit = Edit::Road {
        take: Vec::new(),
        give: vec![part],
    };
    draft.apply(&edit).expect("room");
    println!("{:016x}", draft.track().fingerprint());
}

fn built() {
    let mut draft = Draft::new(Track::default());
    for id in [
        "start",
        "boost",
        "straight-2",
        "loop-r",
        "straight",
        "bend-3-l",
        "straight-2",
        "jump-1",
    ] {
        lay(&mut draft, id, true);
    }
    let edit = swapped(
        draft.track(),
        5,
        Piece::number("bank-3-l").expect("a piece"),
    );
    draft.apply(&edit).expect("room");
    let end = draft.track().ends()[0];
    let mut stretch = Stretch::new(draft.track(), end, TrackId { seed: 9, level: 3 });
    let give = loop {
        if let Some(new) = stretch.step() {
            break new.expect("room");
        }
    };
    draft
        .apply(&Edit::Road {
            take: Vec::new(),
            give,
        })
        .expect("room");
    lay(&mut draft, "gate", false);
    lay(&mut draft, "finish", false);
    let track = draft.track().clone();
    println!("{} {:016x}", track.to_text(), track.fingerprint());
    let fresh = Run::new(Arc::new(track.check().expect("a good track")));
    let trial = Trial::new(track, fresh.clone(), None).finish();
    for run in &trial.drivers {
        match run {
            Ok(run) => {
                let hash = run
                    .replay(fresh.clone())
                    .expect("the same run")
                    .state_hash();
                println!("{} {:?} {hash:016x}", run.time, run.splits);
            }
            Err(trouble) => println!("{trouble:?}"),
        }
    }
    println!("{:?}", Medals::of(&trial.drivers, None));
}
