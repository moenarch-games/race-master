//! The pieces that the kit has no model of: a car knows where it is on each, and what they are for can
//! be driven.

use race_master_sim::ground::{self, Ground, Road};
use race_master_sim::medals::Trial;
use race_master_sim::physics;
use race_master_sim::piece::{Join, KIT_PIECES, PIECES};
use race_master_sim::run::Run;
use race_master_sim::track::{Builder, Track};
use std::sync::Arc;

/// A wheel finds its metre on the road from the triangle under it, and walks from there no farther
/// than some steps (`Piece::beside`): on a long piece with few frames it would stand still.
#[test]
fn a_wheel_finds_its_metre_everywhere_on_them() {
    for piece in &PIECES[KIT_PIECES..] {
        let mut builder = Builder::new(14).with("start").with(match piece.enters {
            Join::Flat => "straight",
            Join::Up => "climb-in",
            Join::Down => "fall-in",
        });
        builder = builder.with(&piece.id).with(match piece.leaves {
            Join::Flat => "straight",
            Join::Up => "climb-out",
            Join::Down => "fall-out",
        });
        let course = Arc::new(builder.with("finish").track.way().expect("a way"));
        let mut world = physics();
        ground::build(&mut world, &course).expect("the physics takes it");
        world.step(0.001).expect("a step");
        let road = Road(Arc::clone(&course));
        for step in 0..(piece.length * 2.0) as usize {
            let inside = step as f32 / 2.0 + 0.2;
            let near = [-1.0, 1.0].map(|off| (inside + off).clamp(0.0, piece.length));
            if near.iter().any(|&along| !piece.paved(along)) {
                continue;
            }
            let along = course.begins[2] + inside;
            let frame = course.at(along);
            for side in [-5.0, 0.0, 5.0] {
                let from = frame.at + frame.right() * side + frame.up * 0.6;
                let touch = road.cast(&world, from, frame.up * -1.2);
                let touch = touch.unwrap_or_else(|| panic!("no road on {} {inside}", piece.id));
                assert!(
                    (touch.along - along).abs() < 0.5 && touch.normal.dot(frame.up) > 0.999,
                    "{} at {inside}: {} and {along}",
                    piece.id,
                    touch.along
                );
            }
        }
    }
}

/// `cargo run --release -p race-master-sim --example built > crates/race-master-sim/examples/built-tracks.json`
/// writes them anew after a change of the physics or the drivers.
#[test]
fn the_drivers_come_over_the_tracks_built_of_them() {
    let entries: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../examples/built-tracks.json")).expect("a list");
    let mut used = Vec::new();
    std::thread::scope(|scope| {
        for entry in &entries {
            let text = entry["text"].as_str().expect("a text");
            let track = Track::from_text(text).expect("a track of this version");
            used.extend(track.parts.iter().map(|part| usize::from(part.piece)));
            scope.spawn(move || {
                let name = &entry["name"];
                let course = track.check().expect("a whole road");
                let trial = Trial::new(track, Run::new(Arc::new(course)), None).finish();
                let times: Vec<u64> = trial
                    .drivers
                    .iter()
                    .map(|run| u64::from(run.as_ref().expect("a driver comes through").time))
                    .collect();
                let told = entry["times"].as_array().expect("times");
                let told: Vec<u64> = told.iter().filter_map(|time| time.as_u64()).collect();
                assert_eq!(times, told[..3], "{name}");
                assert!(told[3] < told[2], "{name}: the pilot is not under gold");
            });
        }
    });
    for (number, piece) in PIECES.iter().enumerate().skip(KIT_PIECES) {
        let twin = piece.id.strip_suffix("-l").map(|stem| format!("{stem}-r"));
        let twin = twin.or(piece.id.strip_suffix("-r").map(|stem| format!("{stem}-l")));
        let twin = twin.and_then(|id| PIECES.iter().position(|piece| piece.id == id));
        let there = used.contains(&number) || twin.is_some_and(|twin| used.contains(&twin));
        assert!(there, "no track has {}", piece.id);
    }
}
