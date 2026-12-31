//! Tracks on the command line.
//!
//! - `sweep COUNT [LEVEL] [FIRST] [wide]`: makes that many seeds of a level (or of all) and reports how
//!   they came out; with `wide` also out of the pieces that the generator does not use.
//! - `show SEED LEVEL`: one track's pieces, times and text.
//! - `list COUNT LEVEL [FIRST]`: a line for each seed, to pick from. `~` is dirt, `=` ice, `<` and
//!   `>` a pad at a side.
//! - `drive SEED LEVEL SKILL`: how the machine driver goes, a line every tenth of a second.
//! - `series`: makes the picked seeds and prints what `src/series.json` holds. The game takes the
//!   file, not the seeds: a later generator changes no track of the series.

use race_master_sim::driver::{Driver, SKILLS, Skill};
use race_master_sim::generate::{Cut, Generator, LEVELS, Made, TrackId};
use race_master_sim::piece::KIT_PIECES;
use race_master_sim::pilot::Search;
use race_master_sim::replay::clock;
use race_master_sim::run::{Event, Run};
use race_master_sim::surface::Surface;
use race_master_sim::track::{Course, Side};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u32>().ok());
    match args.first().map(String::as_str) {
        Some("sweep") => {
            let first = number(3).unwrap_or(1);
            let wide = args.last().is_some_and(|last| last == "wide");
            for level in 0..LEVELS {
                if number(2).is_none_or(|only| only == u32::from(level)) {
                    sweep(first, number(1).unwrap_or(20), level, wide);
                }
            }
        }
        Some("show") => {
            let id = TrackId {
                seed: number(1).unwrap_or(1),
                level: number(2).unwrap_or(0) as u8,
            };
            let (made, cuts) = Generator::new(id).finish();
            println!("cuts {cuts:?}");
            if let Some(made) = made {
                show(&made);
            }
        }
        Some("list") => {
            let (count, level) = (number(1).unwrap_or(20), number(2).unwrap_or(0) as u8);
            let first = number(3).unwrap_or(1);
            for seed in first..first + count {
                if let Some(made) = Generator::new(TrackId { seed, level }).finish().0 {
                    let [slow, _, fast] = [0, 1, 2].map(|i| clock(made.runs[i].time));
                    println!("{seed} {fast} {slow} {}", names(&made).join(" "));
                }
            }
        }
        Some("drive") => {
            let id = TrackId {
                seed: number(1).unwrap_or(1),
                level: number(2).unwrap_or(0) as u8,
            };
            let skill = SKILLS[number(3).unwrap_or(2).min(2) as usize];
            if let Some(made) = Generator::new(id).finish().0 {
                drive(&made.course, skill);
            }
        }
        Some("series") => series(),
        _ => println!(
            "tracks sweep COUNT [LEVEL] [FIRST] [wide] | list COUNT LEVEL [FIRST] | show SEED LEVEL | drive SEED LEVEL SKILL | series"
        ),
    }
}

/// Level, seed, name and what the track is about.
const PICKS: &[(u8, u32, &str, &str)] = &[
    (0, 13, "Low Tide", "Long bends, and pads beside the way"),
    (
        0,
        11,
        "Lighthouse Road",
        "Over the hill, and pads where the bends do not lead",
    ),
    (
        1,
        9,
        "Sandbar",
        "Dips and humps, a chicane, a pad on the wrong side",
    ),
    (1, 3, "Dune Run", "The first dirt: brake into the bend"),
    (
        2,
        5,
        "First Flight",
        "Two jumps: brake to come down, gas to land",
    ),
    (2, 9, "First Frost", "The first ice: be slow before it"),
    (
        3,
        12,
        "Harbour Wall",
        "A wall, and a leap onto the road's far side",
    ),
    (
        3,
        18,
        "Cold Reach",
        "Leaps into a bend and uphill, and an icy bank",
    ),
    (4, 8, "Riptide", "Out of a loop and into the air"),
    (
        4,
        20,
        "Storm Surge",
        "Two loops on one pad, and a leap out of the third",
    ),
];

fn series() {
    let entry = |&(level, seed, name, note): &(u8, u32, &str, &str)| {
        let made = Generator::new(TrackId { seed, level })
            .finish()
            .0
            .expect("a track");
        let mut times: Vec<u32> = made.runs.iter().map(|run| run.time).collect();
        let fresh = Run::new(made.course);
        let search = Search::new(made.track.clone(), fresh, times[2]).finish();
        let (plan, run) = search.pilot().expect("a pilot");
        times.push(run.time);
        serde_json::json!({
            "name": name,
            "note": note,
            "text": made.track.to_text(),
            "times": times,
            "pilot": plan.to_text(),
        })
    };
    let entries: Vec<serde_json::Value> = std::thread::scope(|scope| {
        let made: Vec<_> = PICKS
            .iter()
            .map(|pick| scope.spawn(move || entry(pick)))
            .collect();
        let made = made.into_iter().map(|made| made.join().expect("an entry"));
        made.collect()
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&entries).expect("plain data")
    );
}

fn drive(course: &Arc<Course>, skill: Skill) {
    let mut run = Run::new(Arc::clone(course));
    let driver = Driver::new(course, skill);
    for tick in 0..30_000 {
        let motion = run.motion();
        let controls = driver.drive(&run.car, &motion);
        let events = run.tick(controls);
        let along = run.car.along;
        if tick % 10 == 0 || !events.is_empty() {
            let frame = course.at(along);
            let off = motion.position - frame.at;
            let (part, inside) = course.find(along);
            println!(
                "{:7.2} {:>12} {inside:4.0} m  side {:5.1}  over {:5.2}  {:3.0} km/h of {:3.0}  steer {:4} gas {:3} brake {:3}  slide {:4.0}° {events:?}",
                f64::from(tick) / 100.0,
                course.parts[part].piece().id,
                off.dot(frame.right()),
                off.dot(frame.up),
                motion.speed() * 3.6,
                driver.line.speed(along) * 3.6,
                controls.steer,
                controls.throttle,
                controls.brake,
                motion.drift().to_degrees(),
            );
        }
        if events.contains(&Event::PutBack)
            || events.iter().any(|e| matches!(e, Event::Finished(_)))
        {
            break;
        }
    }
}

fn names(made: &Made) -> Vec<String> {
    made.course
        .parts
        .iter()
        .map(|part| {
            let surface = match part.surface {
                Surface::Tarmac => "",
                Surface::Dirt => "~",
                Surface::Ice => "=",
            };
            let pad = match part.pad {
                Side::Middle => "",
                Side::Left => "<",
                Side::Right => ">",
            };
            format!("{surface}{}{pad}", part.piece().id)
        })
        .collect()
}

fn show(made: &Made) {
    println!("{}", names(made).join(" "));
    println!(
        "{:.0} m, {} checkpoints",
        made.course.length,
        made.course.gates.len() - 1
    );
    for (skill, run) in SKILLS.iter().zip(&made.runs) {
        println!(
            "{} {} splits {:?}, {} bytes",
            skill.name,
            clock(run.time),
            run.splits,
            run.to_bytes().len()
        );
    }
    println!("{}", made.track.to_text());
}

fn spread(mut values: Vec<f32>) -> String {
    if values.is_empty() {
        return "-".into();
    }
    values.sort_by(f32::total_cmp);
    let at = |share: f32| values[((values.len() - 1) as f32 * share) as usize];
    format!(
        "{:.0} / {:.0} / {:.0} / {:.0} / {:.0}",
        at(0.0),
        at(0.1),
        at(0.5),
        at(0.9),
        at(1.0)
    )
}

/// The turns and heights of a track as letters: how alike two tracks are is how many of their
/// triples they share.
fn shape(made: &Made) -> HashSet<Vec<u8>> {
    let pieces: Vec<u8> = made.course.parts.iter().map(|part| part.piece).collect();
    pieces.windows(3).map(<[u8]>::to_vec).collect()
}

fn sweep(first: u32, count: u32, level: u8, wide: bool) {
    let next = AtomicU32::new(first);
    let results = Mutex::new(Vec::new());
    let start = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= first + count {
                        return;
                    }
                    let begin = Instant::now();
                    let id = TrackId { seed, level };
                    let new = if wide {
                        Generator::wide
                    } else {
                        Generator::new
                    };
                    let result = new(id).finish();
                    let took = begin.elapsed().as_secs_f32();
                    results.lock().expect("a list").push((seed, result, took));
                }
            });
        }
    });
    let mut results = results.into_inner().expect("a list");
    results.sort_by_key(|r| r.0);
    let made: Vec<&Made> = results.iter().filter_map(|r| r.1.0.as_ref()).collect();
    println!(
        "\nLevel {}: {} of {count} seeds, {} at the first try, {:.1} s",
        level + 1,
        made.len(),
        results.iter().filter(|r| r.1.1.is_empty()).count(),
        start.elapsed().as_secs_f32()
    );
    let failed: Vec<u32> = results
        .iter()
        .filter(|r| r.1.0.is_none())
        .map(|r| r.0)
        .collect();
    println!("  given up: {failed:?}");
    println!(
        "  cuts a seed: {}",
        spread(results.iter().map(|r| r.1.1.len() as f32).collect())
    );
    println!(
        "  milliseconds a seed: {}",
        spread(results.iter().map(|r| r.2 * 1000.0).collect())
    );
    let mut why: BTreeMap<Cut, (u32, BTreeMap<&str, u32>)> = BTreeMap::new();
    for (cut, piece) in results.iter().flat_map(|r| &r.1.1) {
        let entry = why.entry(*cut).or_default();
        entry.0 += 1;
        *entry.1.entry(piece).or_default() += 1;
    }
    for (cut, (count, pieces)) in why {
        let mut pieces: Vec<_> = pieces.into_iter().collect();
        pieces.sort_by_key(|p| std::cmp::Reverse(p.1));
        pieces.truncate(8);
        println!("  {cut:?}: {count} {pieces:?}");
    }
    println!(
        "  length (m): {}",
        spread(made.iter().map(|m| m.course.length).collect())
    );
    for (i, skill) in SKILLS.iter().enumerate() {
        println!(
            "  {} (s): {}",
            skill.name,
            spread(made.iter().map(|m| m.runs[i].time as f32 / 100.0).collect())
        );
    }
    println!(
        "  checkpoints: {}",
        spread(
            made.iter()
                .map(|m| m.course.gates.len() as f32 - 1.0)
                .collect()
        )
    );
    let mut uses: BTreeMap<&str, u32> = BTreeMap::new();
    let mut kinds = Vec::new();
    for made in &made {
        let ids: HashSet<&str> = made
            .course
            .parts
            .iter()
            .map(|p| p.piece().id.as_str())
            .map(|id| {
                id.strip_suffix("-l")
                    .or(id.strip_suffix("-r"))
                    .unwrap_or(id)
            })
            .collect();
        kinds.push(ids.len() as f32);
        for id in ids {
            *uses.entry(id).or_default() += 1;
        }
    }
    let uses: Vec<String> = uses
        .iter()
        .map(|(id, n)| format!("{id} {:.0}%", 100.0 * *n as f32 / made.len().max(1) as f32))
        .collect();
    println!("  tracks with: {}", uses.join(", "));
    println!("  different pieces a track: {}", spread(kinds));
    let own = |m: &&Made| {
        let parts = m.track.parts.iter();
        parts.filter(|p| usize::from(p.piece) >= KIT_PIECES).count() as f32
    };
    println!(
        "  of the game's own shapes a track: {}",
        spread(made.iter().map(own).collect())
    );
    let shapes: Vec<_> = made.iter().map(|m| shape(m)).collect();
    let mut closest = Vec::new();
    for (i, a) in shapes.iter().enumerate() {
        let most = shapes
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, b)| a.intersection(b).count() as f32 / a.union(b).count().max(1) as f32)
            .fold(0.0f32, f32::max);
        closest.push(100.0 * most);
    }
    println!(
        "  percent of triples shared with the most alike other: {}",
        spread(closest)
    );
}
