//! Tracks laid by the editor's own edits, a piece at a time at the open end, that need the pieces the
//! kit has no model of; one or two for each. Prints what `examples/built-tracks.json` holds: each with
//! its text, the three drivers' times and the pilot's. `tests/own_pieces.rs` drives that file again.
//!
//! `cargo run --release -p race-master-sim --example built [NAME]`

use race_master_sim::driver::SKILLS;
use race_master_sim::edit::{Draft, Edit};
use race_master_sim::medals::Trial;
use race_master_sim::piece::Piece;
use race_master_sim::pilot::Search;
use race_master_sim::replay::clock;
use race_master_sim::run::Run;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Fault, Placed, Side, Spot, Track};
use std::sync::Arc;

/// A name, what there is to do, the level it begins on, and its pieces: `~` before one makes it of
/// dirt and `=` of ice, `|` gives it no rails, and `<` or `>` behind a boost lays its pad to a side.
type Plan = (&'static str, &'static str, i32, &'static str);

const PLANS: &[Plan] = &[
    (
        "Stepping Stones",
        "One level up, one level down: the small steps between the big climbs",
        6,
        "start straight-2 boost> rise straight bend-3-r sink straight gate rise rise bank-3-r straight sink sink \
         boost< straight bend-2-l rise straight-2 finish",
    ),
    (
        "Spiral Stair",
        "Round in a circle and up over itself, and down again on the other side",
        4,
        "start straight-2 boost straight-2 bend-up-3-r bend-up-3-r bend-up-3-r bend-up-3-r gate straight boost< \
         straight-2 bend-down-3-l bend-down-3-l bend-3-r sink straight-2 finish",
    ),
    (
        "Goat Path",
        "Tight bends up a hillside of loose road, and tight bends down",
        6,
        "start straight-2 boost straight ~bend-up-2-r ~straight ~bend-up-2-l ~straight ~bend-up-2-l gate straight-2 \
         bend-down-2-r straight boost> bend-down-2-r bend-down-2-l straight-2 finish",
    ),
    (
        "Upper Deck",
        "Over your own head onto the road above, and over your head down again",
        6,
        "start straight-2 boost straight-2 straight-2 half-loop-up-l straight gate bend-3-r boost> straight-2 \
         half-loop-down-r straight-2 bend-3-l straight finish",
    ),
    (
        "Barrel Road",
        "Once around the road's own middle, to the left and to the right",
        8,
        "start straight-2 boost straight-2 roll-l straight gate bend-3-r boost< straight-2 roll-r bank-3-r straight-2 \
         finish",
    ),
    (
        "From Wall to Wall",
        "Off one wall and straight up the other",
        8,
        "start straight-2 boost straight-2 wall-over-l straight gate bend-3-r boost< straight wall-over-r bend-3-r \
         straight-2 finish",
    ),
    (
        "High Shelf",
        "Leaps that land higher than they left",
        6,
        "start straight-2 boost straight-2 jump-up straight gate bend-down-3-r boost> straight-2 jump-up bend-3-l \
         sink straight-2 finish",
    ),
];

fn lay(draft: &mut Draft, level: i32, word: &str) {
    let (surface, id) = match (word.strip_prefix('~'), word.strip_prefix('=')) {
        (Some(id), _) => (Surface::Dirt, id),
        (_, Some(id)) => (Surface::Ice, id),
        _ => (Surface::Tarmac, word),
    };
    let (rails, id) = id.strip_prefix('|').map_or((true, id), |id| (false, id));
    let (pad, id) = match (id.strip_suffix('<'), id.strip_suffix('>')) {
        (Some(id), _) => (Side::Left, id),
        (_, Some(id)) => (Side::Right, id),
        _ => (Side::Middle, id),
    };
    let track = draft.track();
    let start = Spot {
        level,
        ..Spot::default()
    };
    let end = track.ends().last().copied();
    let part = Placed {
        piece: Piece::number(id).unwrap_or_else(|| panic!("no piece {id}")),
        at: end.map_or(start, |end| track.parts[end].exit()),
        surface,
        rails,
        pad,
    };
    // As the editor: what goes through another piece is refused.
    let faults = draft.faults(&[], &[part]).expect("room on the grid");
    let faults: Vec<Fault> = faults
        .into_iter()
        .filter(|fault| !matches!(fault, Fault::Start))
        .collect();
    assert!(faults.is_empty(), "{word}: {faults:?}");
    let edit = Edit::Road {
        take: Vec::new(),
        give: vec![part],
    };
    draft.apply(&edit).expect("room on the grid");
}

fn made(&(name, note, level, pieces): &Plan) -> serde_json::Value {
    let mut draft = Draft::new(Track::default());
    for word in pieces.split_whitespace() {
        lay(&mut draft, level, word);
    }
    let track = draft.track().clone();
    let course = track
        .check()
        .unwrap_or_else(|faults| panic!("{name}: {faults:?}"));
    let fresh = Run::new(Arc::new(course));
    let trial = Trial::new(track.clone(), fresh.clone(), None).finish();
    let mut times = Vec::new();
    for (skill, run) in SKILLS.iter().zip(&trial.drivers) {
        match run {
            Ok(run) => times.push(run.time),
            Err(trouble) => {
                let (part, inside) = fresh.course.find(trouble.along());
                let piece = &fresh.course.parts[part].piece().id;
                eprintln!(
                    "{name}: {} {trouble:?}, {inside:.0} m into {piece} ({part})",
                    skill.name
                );
            }
        }
    }
    if times.len() == SKILLS.len() {
        let search = Search::new(track.clone(), fresh, times[2]).finish();
        if let Some((_, run)) = search.pilot() {
            times.push(run.time);
        }
    }
    let told: Vec<String> = times.iter().map(|&time| clock(time)).collect();
    eprintln!("{name}: {}", told.join(" "));
    serde_json::json!({ "name": name, "note": note, "text": track.to_text(), "times": times })
}

fn main() {
    let only = std::env::args().nth(1);
    let plans = PLANS
        .iter()
        .filter(|plan| only.as_deref().is_none_or(|only| plan.0 == only));
    let entries: Vec<serde_json::Value> = std::thread::scope(|scope| {
        let made: Vec<_> = plans.map(|plan| scope.spawn(move || made(plan))).collect();
        made.into_iter()
            .map(|made| made.join().expect("a track"))
            .collect()
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&entries).expect("plain data")
    );
}
