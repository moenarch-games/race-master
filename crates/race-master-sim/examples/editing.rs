//! How long building takes: an edit with everything that is worked out after it, and the switch to
//! driving, on a track as long as one may be. `editing [PIECES]`.

use race_master_sim::edit::{Draft, Edit};
use race_master_sim::generate::{Stretch, TrackId};
use race_master_sim::medals::Trial;
use race_master_sim::run::Run;
use race_master_sim::track::{Builder, Placed, Track};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let most = std::env::args().nth(1).and_then(|arg| arg.parse().ok());
    let most = most.unwrap_or(200usize);
    let mut draft = Draft::new(Builder::new(6).with("start").with("straight-2").track);
    let mut seed = 0;
    let (from, mut stretches) = (Instant::now(), 0);
    while draft.track().parts.len() < most {
        let end = *draft.track().ends().last().expect("an end");
        let mut stretch = Stretch::new(draft.track(), end, TrackId { seed, level: 3 });
        seed += 1;
        let new = loop {
            if let Some(new) = stretch.step() {
                break new;
            }
        };
        let Some(give) = new else { break };
        stretches += 1;
        draft
            .apply(&Edit::Road {
                take: Vec::new(),
                give,
            })
            .expect("room");
    }
    let each = from.elapsed() / stretches.max(1);
    let last = draft.track().parts[draft.track().parts.len() - 1];
    let mut builder = Builder::new(0);
    builder.next = last.exit();
    let end = builder.with("straight").with("finish").track.parts;
    let track = Track {
        parts: [&draft.track().parts[..], &end].concat(),
        ..Track::default()
    };
    let count = track.parts.len();
    println!("{count} pieces; a stretch by the generator: {each:?}");

    let time = |what: &str, rounds: u32, work: &mut dyn FnMut()| {
        let from = Instant::now();
        (0..rounds).for_each(|_| work());
        println!("{what}: {:?}", from.elapsed() / rounds);
    };
    let mut draft = Draft::new(track.clone());
    let part = track.parts[count / 2];
    let up = Placed {
        at: part.at.step(0, 1, 0, 0),
        ..part
    };
    let edit = |give| Edit::Road {
        take: vec![count / 2],
        give: vec![give],
    };
    time("what a piece would do under the cursor", 200, &mut || {
        assert!(draft.faults(&[count / 2], &[up]).is_ok());
    });
    let mut high = false;
    time("an edit and the check after it", 200, &mut || {
        high = !high;
        let give = if high { up } else { part };
        assert_eq!(draft.apply(&edit(give)), Ok(true));
        assert_eq!(draft.track().check().is_err(), high);
    });
    let course = Arc::new(track.check().expect("a good track"));
    println!("{:.0} m", course.length);
    time("the car on the start line", 20, &mut || {
        drop(Run::new(Arc::clone(&course)));
    });
    let fresh = Run::new(course);
    let from = Instant::now();
    let trial = Trial::new(track, fresh, None).finish();
    let ticks: usize = (trial.drivers.iter())
        .filter_map(|run| Some(run.as_ref().ok()?.controls.len()))
        .sum();
    println!("the three drivers, {ticks} ticks: {:?}", from.elapsed());
    for run in trial.drivers.iter().flatten() {
        println!("{} ticks are {} bytes", run.time, run.to_bytes().len());
    }
}
