//! Prints state hashes for `scripts/cross-build-hashes.sh`, one a line:
//! `run SEED LEVEL` has the gold driver drive a generated track, a hash every tick, and
//! `tracks COUNT` makes that many tracks and prints their texts and the drivers' times.

use race_master_sim::driver::SKILLS;
use race_master_sim::generate::{Generator, LEVELS, TrackId};
use race_master_sim::replay::Attempt;
use race_master_sim::run::Run;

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
    let made = make(number(1), number(2) as u8).expect("a seed that gives a track");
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
