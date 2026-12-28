//! What tracks ask of a driver, in numbers: where the time between the medals is won, how far a
//! driver that searches gets under gold and by what, what each piece does to the way it is driven,
//! what going back to a checkpoint costs, and what a steering hand in the air is worth.
//!
//! - `audit [FROM] [TO]`: all of it over the series, or over its tracks from one number to another.
//! - `audit above SEEDS [FIRST] [LEVEL]`: how far the pilot gets under gold and by what, over the series
//!   (SEEDS 0) or over that many seeds of each level or of one.
//! - `audit levels SEEDS [FIRST]`: what the gold driver has to do on that many seeds of each level,
//!   without the search and the tries, which take most of the time.

use race_master_sim::account::{Cause, Loss, Trail, compare};
use race_master_sim::car::Controls;
use race_master_sim::driver::{Aim, Driver, Line, SKILLS, Skill};
use race_master_sim::generate::{Generator, LEVELS, TrackId};
use race_master_sim::pilot::Search;
use race_master_sim::replay::Attempt;
use race_master_sim::run::{Event, Run};
use race_master_sim::series::SERIES;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Course, Placed, Side, Track};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const GOLD: Skill = SKILLS[2];

/// What a stretch of road is to a driver.
fn class(part: &Placed) -> &'static str {
    let id = part.piece().id.as_str();
    let is = |names: &[&str]| names.iter().any(|name| id.starts_with(name));
    let bends = is(&["bend", "bank", "bowl", "ess", "chicane"]);
    match part.surface {
        _ if is(&["wall", "loop"]) => "walls and loops",
        _ if is(&["jump", "drop", "hump", "dip"]) => "jumps and humps",
        Surface::Tarmac if bends => "bends, tarmac",
        Surface::Dirt if bends => "bends, dirt",
        _ if is(&["boost"]) => "pads",
        _ => "straight, up, down",
    }
}

/// One way of driving a track, tick by tick.
#[derive(Clone, Default)]
struct Trace {
    /// Ticks when each part was come to, and at last the finish.
    at: Vec<u32>,
    /// For every part: ticks flat out with the hands still, under the brakes, in the air.
    flat: Vec<u32>,
    brake: Vec<u32>,
    air: Vec<u32>,
    speed: Vec<f32>,
    time: Option<u32>,
    trail: Trail,
}

/// Drives `driver` over the course from `run`, with `meddle` changing what it does.
fn trace(mut run: Run, driver: &Driver, mut meddle: impl FnMut(&Run, &mut Controls)) -> Trace {
    let course = Arc::clone(&run.course);
    let parts = course.parts.len();
    let mut trace = Trace {
        at: vec![0; parts + 1],
        flat: vec![0; parts],
        brake: vec![0; parts],
        air: vec![0; parts],
        speed: vec![0.0; parts],
        time: None,
        trail: Trail::default(),
    };
    let (mut part, mut still) = (0, 0);
    for _ in 0..30_000 {
        let motion = run.motion();
        let mut controls = driver.drive(&run.car, &motion);
        meddle(&run, &mut controls);
        let events = run.tick(controls);
        trace.trail.note(&run, controls, &events);
        while part + 1 < parts && run.farthest() >= course.begins[part + 1] {
            part += 1;
            trace.at[part] = run.ticks();
            trace.speed[part] = motion.speed();
        }
        trace.air[part] += u32::from(run.car.flying());
        trace.brake[part] += u32::from(controls.brake > 25);
        let still_hands = controls.steer.unsigned_abs() < 40;
        trace.flat[part] += u32::from(controls.throttle > 230 && still_hands);
        if run.finished.is_some() {
            trace.at[parts] = run.ticks();
            trace.time = run.finished;
            break;
        }
        still = if motion.speed() < 2.0 { still + 1 } else { 0 };
        if still > 250 || events.iter().any(|e| matches!(e, Event::Missing(_))) {
            break;
        }
        if events.contains(&Event::PutBack) && !controls.respawn {
            break;
        }
    }
    trace
}

fn plan(course: &Course, skills: &[Skill], aims: &[Aim]) -> Driver {
    // A braver bend begins with its brakes: a skill holds from a little before its part.
    let of = |along: f32| skills[course.find(along).0];
    Driver {
        line: Line::varied(course, &of, aims, 0.0),
        skill: GOLD,
    }
}

/// The fastest way a search finds: first one skill for all of the track, then part by part.
struct Found {
    skills: Vec<Skill>,
    aims: Vec<Aim>,
    whole: u32,
    best: Trace,
}

fn search(course: &Arc<Course>, fresh: &Run, gold: &Line, rounds: usize) -> Found {
    let parts = course.parts.len();
    let drive = |skills: &[Skill], aims: &[Aim]| {
        trace(fresh.clone(), &plan(course, skills, aims), |_, _| {})
    };
    let mut skills = vec![GOLD; parts];
    let mut aims = gold.aims.clone();
    let mut best = drive(&skills, &aims);
    let better = |new: &Trace, old: &Trace| {
        new.time
            .is_some_and(|time| old.time.is_none_or(|old| time < old))
    };
    let grips = [0.76, 0.82, 0.88, 0.94, 1.0, 1.06];
    for &grip in &grips[..if rounds > 0 { grips.len() } else { 0 }] {
        for width in [0.6, 0.8, 0.9, 1.0] {
            let all = vec![
                Skill {
                    grip,
                    width,
                    ..GOLD
                };
                parts
            ];
            let new = drive(&all, &aims);
            if better(&new, &best) {
                (skills, best) = (all, new);
            }
        }
    }
    let whole = best.time.unwrap_or(0);
    for round in 0..rounds {
        for pad in 0..aims.len() {
            for aim in [Aim::Take, Aim::Pass] {
                let mut other = aims.clone();
                other[pad] = aim;
                let new = drive(&skills, &other);
                if better(&new, &best) {
                    (aims, best) = (other, new);
                }
            }
        }
        let step = if round == 0 { 0.12 } else { 0.05 };
        for part in 0..parts {
            for (grip, width) in [(step, 0.0), (-step, 0.0), (0.0, 0.2), (0.0, -0.3)] {
                let mut other = skills.clone();
                // What leads to a part belongs to it.
                for skill in &mut other[part.saturating_sub(1)..=part] {
                    skill.grip = (skill.grip + grip).clamp(0.4, 1.25);
                    skill.width = (skill.width + width).clamp(0.0, 1.0);
                }
                let new = drive(&other, &aims);
                if better(&new, &best) {
                    (skills, best) = (other, new);
                }
            }
        }
    }
    Found {
        skills,
        aims,
        whole,
        best,
    }
}

/// What one track came to.
struct Audit {
    name: String,
    level: Option<u8>,
    course: Arc<Course>,
    drivers: Vec<Trace>,
    /// What the gold driver does about each pad, and its time if it leaves its way for none.
    aims: Vec<Aim>,
    meek: Trace,
    /// The same if it keeps its foot on the gas in the air.
    blunt: Trace,
    found: Found,
    /// Seconds lost by going back as soon as each checkpoint is passed, and 1 and 3 s after it.
    back: Vec<[f32; 3]>,
    /// For every flight: its seconds, and the most a hand on the wheel in it won.
    /// The same for other feet.
    hands: Vec<(f32, f32, f32)>,
}

fn audit(name: String, level: Option<u8>, course: Arc<Course>, whole: bool) -> Audit {
    let fresh = Run::new(Arc::clone(&course));
    let drivers: Vec<Driver> = SKILLS.map(|skill| Driver::new(&course, skill)).into();
    let traces: Vec<Trace> = (drivers.iter())
        .map(|driver| trace(fresh.clone(), driver, |_, _| {}))
        .collect();
    let gold = &drivers[2];
    let time = |trace: &Trace| trace.time.map(|time| time as f32 / 100.0);
    let best = time(&traces[2]).unwrap_or(f32::NAN);
    let mut back = Vec::new();
    for gate in 0..if whole { course.checkpoints() } else { 0 } {
        back.push([0, 100, 300].map(|after| {
            let mut asked = false;
            let new = trace(fresh.clone(), gold, |run, controls| {
                let there = run.splits.get(gate);
                let due = there.is_some_and(|&split| run.ticks() >= split + after);
                if due && !asked {
                    (asked, controls.respawn) = (true, true);
                }
            });
            time(&new).map_or(f32::NAN, |new| new - best)
        }));
    }
    // The flights of the gold driver.
    let mut flights: Vec<[u32; 2]> = Vec::new();
    trace(fresh.clone(), gold, |run, _| {
        let now = run.ticks();
        match flights.last_mut() {
            Some(last) if run.car.flying() && last[1] + 1 == now => last[1] = now,
            _ if run.car.flying() => flights.push([now; 2]),
            _ => {}
        }
    });
    flights.retain(|[from, to]| whole && to - from > 25);
    let hands = flights.iter().map(|&[from, to]| {
        let tries = [-127i8, -60, 60, 127].into_iter().flat_map(|steer| {
            let half = u32::midpoint(from, to);
            [[from, to], [half, to]].map(|[from, to]| {
                let new = trace(fresh.clone(), gold, |run, controls| {
                    if (from..=to).contains(&run.ticks()) {
                        controls.steer = steer;
                    }
                });
                time(&new).map_or(-9.0, |new| best - new)
            })
        });
        // Other feet until shortly before the road, where gold brings the nose to it.
        let feet = [[255, 0], [0, 0], [0, 255]].map(|[gas, brake]| {
            let new = trace(fresh.clone(), gold, |run, controls| {
                if (from..to.saturating_sub(35)).contains(&run.ticks()) {
                    (controls.throttle, controls.brake) = (gas, brake);
                }
            });
            time(&new).map_or(-9.0, |new| best - new)
        });
        let feet = feet.into_iter().fold(-9.0, f32::max);
        ((to - from) as f32 / 100.0, tries.fold(-9.0, f32::max), feet)
    });
    let hands = hands.collect();
    // The same driver with its foot on the gas in the air.
    let blunt = Skill {
        flies: false,
        ..GOLD
    };
    let blunt = trace(fresh.clone(), &Driver::new(&course, blunt), |_, _| {});
    let meek = Skill {
        brave: false,
        ..GOLD
    };
    let meek = trace(fresh.clone(), &Driver::new(&course, meek), |_, _| {});
    let found = search(&course, &fresh, &gold.line, if whole { 2 } else { 0 });
    Audit {
        name,
        level,
        course,
        drivers: traces,
        aims: gold.line.aims.clone(),
        meek,
        blunt,
        found,
        back,
        hands,
    }
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, count) = values
        .filter(|v| v.is_finite())
        .fold((0.0, 0), |(sum, count), v| (sum + v, count + 1));
    sum / (count as f32).max(1.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u32>().ok());
    if args.first().is_some_and(|arg| arg == "above") {
        return above(number(1).unwrap_or(0), number(2).unwrap_or(1), number(3));
    }
    let levels = args.first().is_some_and(|arg| arg == "levels");
    let mut tasks: Vec<(Option<TrackId>, usize)> = Vec::new();
    if levels {
        let (seeds, first) = (number(1).unwrap_or(20), number(2).unwrap_or(1));
        for level in 0..LEVELS {
            tasks.extend((first..first + seeds).map(|seed| (Some(TrackId { seed, level }), 0)));
        }
    } else {
        let (from, to) = (number(0).unwrap_or(1).max(1), number(1).unwrap_or(10));
        let to = SERIES.len().min(to as usize);
        tasks.extend((from as usize - 1..to).map(|i| (None, i)));
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(&(id, i)) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (name, level, course) = if let Some(id) = id {
                        let Some(made) = Generator::new(id).finish().0 else {
                            continue;
                        };
                        let name = format!("{}/{}", id.seed, id.level + 1);
                        (name, Some(id.level), made.course)
                    } else {
                        let entry = &SERIES[i];
                        let course = entry.track().check().expect("a track of the series");
                        (entry.name.clone(), None, Arc::new(course))
                    };
                    let result = audit(name, level, course, !levels);
                    done.lock().expect("a list").push(result);
                }
            });
        }
    });
    let mut done = done.into_inner().expect("a list");
    done.sort_by_key(|audit| (audit.level, audit.name.clone()));
    if levels {
        for level in 0..LEVELS {
            println!("\n# Level {}", level + 1);
            demands(
                &done
                    .iter()
                    .filter(|a| a.level == Some(level))
                    .collect::<Vec<_>>(),
            );
        }
        return;
    }
    for audit in &done {
        row(audit);
    }
    report(&done.iter().collect::<Vec<_>>());
}

/// What a track asks for, as a cause of lost time names it.
fn thing(course: &Course, loss: &Loss) -> &'static str {
    let part = &course.parts[loss.part];
    let loose = match part.surface {
        Surface::Tarmac => 0,
        Surface::Dirt => 1,
        Surface::Ice => 2,
    };
    match loss.cause {
        Cause::Pad(_) => "pads",
        Cause::High | Cause::Low | Cause::Air => "flights",
        Cause::Early | Cause::Late | Cause::OnIce => ["brakes", "brakes, dirt", "ice"][loose],
        Cause::Slow | Cause::Slide | Cause::Line | Cause::Gas => {
            ["bends", "bends, dirt", "ice"][loose]
        }
        Cause::Back | Cause::Rail => "mishaps",
    }
}

const THINGS: [&str; 8] = [
    "pads",
    "flights",
    "brakes",
    "brakes, dirt",
    "bends",
    "bends, dirt",
    "ice",
    "mishaps",
];

/// What `above` finds on one track.
struct Room {
    name: String,
    level: Option<u8>,
    course: Arc<Course>,
    /// Silver, gold's hands without pads and flying, gold, the pilot.
    times: [f32; 4],
    /// Of gold against the pilot, and of silver against gold.
    losses: [Vec<Loss>; 2],
    work: usize,
    took: f32,
    plan: String,
    /// Seconds under gold of a gold driver who is only braver everywhere alike.
    alike: f32,
    /// What each kind of the pilot's knowledge is worth: the seconds it is slower without; more than
    /// any if it does not even come through.
    worth: [f32; 4],
}

fn room(name: String, level: Option<u8>, track: Track, course: Arc<Course>) -> Room {
    let fresh = Run::new(Arc::clone(&course));
    let plain = Skill {
        brave: false,
        flies: false,
        ..GOLD
    };
    let drive = |driver: &Driver| trace(fresh.clone(), driver, |_, _| {});
    let [silver, clean, gold] =
        [SKILLS[1], plain, GOLD].map(|skill| drive(&Driver::new(&course, skill)));
    let begin = std::time::Instant::now();
    let search = Search::new(track, fresh.clone(), gold.time.unwrap_or(0)).finish();
    let took = begin.elapsed().as_secs_f32();
    let (plan, best) = match search.pilot() {
        Some((plan, _)) => (plan.to_text(), drive(&plan.driver(&course))),
        None => (String::new(), Trace::default()),
    };
    let worth = [0, 1, 2, 3].map(|what| {
        let Some((plan, _)) = search.pilot() else {
            return 0.0;
        };
        let less = drive(&plan.without(what, &course).driver(&course));
        less.time.map_or(99.0, |_| seconds(&less) - seconds(&best))
    });
    let alike = search.alike.unwrap_or(0) as f32 / 100.0;
    let against = |mine: &Trace, theirs: &Trace| {
        compare(&course, &mine.trail, &theirs.trail, 0.0, course.length)
    };
    Room {
        losses: [against(&gold, &best), against(&silver, &gold)],
        alike: seconds(&gold) - alike,
        worth,
        times: [&silver, &clean, &gold, &best].map(seconds),
        work: search.work,
        name,
        level,
        course,
        took,
        plan,
    }
}

/// How far the pilot gets under gold, and by what.
fn above(seeds: u32, first: u32, only: Option<u32>) {
    let mut tasks: Vec<Option<TrackId>> = Vec::new();
    for level in (0..LEVELS).filter(|&level| only.is_none_or(|only| only == u32::from(level) + 1)) {
        tasks.extend((first..first + seeds).map(|seed| Some(TrackId { seed, level })));
    }
    if seeds == 0 {
        tasks = vec![None; SERIES.len()];
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&id) = tasks.get(i) else { return };
                    let found = if let Some(id) = id {
                        let Some(made) = Generator::new(id).finish().0 else {
                            continue;
                        };
                        let name = format!("{}.{}", id.seed, id.level + 1);
                        room(name, Some(id.level), made.track, made.course)
                    } else {
                        let entry = &SERIES[i];
                        let course = entry.track().check().expect("a track of the series");
                        room(entry.name.clone(), None, entry.track(), Arc::new(course))
                    };
                    done.lock().expect("a list").push((i, found));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("a list");
    done.sort_by_key(|row| row.0);
    let rooms: Vec<&Room> = done.iter().map(|row| &row.1).collect();
    println!(
        "{:<16} silver  clean   gold  pilot   under gold   by what",
        ""
    );
    for room in &rooms {
        let [silver, clean, gold, pilot] = room.times;
        println!(
            "{:<16} {silver:6.2} {clean:6.2} {gold:6.2} {pilot:6.2}  {:5.2} s {:4.1}%  {}",
            room.name,
            gold - pilot,
            100.0 * (1.0 - pilot / gold),
            by_what(room, 0)
        );
        let [grip, line, leaps, pads] = room.worth;
        println!(
            "{:<16} braver everywhere alike {:.2} s; slower without knowing: what each part bears {grip:.2}, the line {line:.2}, the leaps {leaps:.2}, the pads {pads:.2}",
            "", room.alike
        );
        println!("{:<16} silver to gold: {}", "", by_what(room, 1));
        if seeds == 0 {
            for loss in room.losses[0].iter().take(6) {
                let part = &room.course.parts[loss.part];
                println!(
                    "    {:5.2} s  {:?} at {:4.0} m, {} {}",
                    loss.time,
                    loss.cause,
                    loss.along,
                    part.piece().id,
                    part.surface.name()
                );
            }
            println!(
                "    {} ({} ticks, {:.1} s)",
                room.plan, room.work, room.took
            );
        }
    }
    for level in rooms
        .iter()
        .map(|r| r.level)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let here: Vec<&&Room> = rooms.iter().filter(|r| r.level == level).collect();
        let mut under: Vec<f32> = here.iter().map(|r| 1.0 - r.times[3] / r.times[2]).collect();
        let none = under.iter().filter(|u| u.is_nan()).count();
        under.retain(|u| !u.is_nan());
        under.sort_by(f32::total_cmp);
        let at = |share: f32| {
            under
                .get((under.len().saturating_sub(1) as f32 * share) as usize)
                .map_or(f32::NAN, |u| 100.0 * u)
        };
        let share = |i: usize| {
            let mut tops: BTreeMap<&str, usize> = BTreeMap::new();
            for room in &here {
                if let Some((top, _)) = sums(room, i).into_iter().max_by(|a, b| a.1.total_cmp(&b.1))
                {
                    *tops.entry(top).or_default() += 1;
                }
            }
            let kinds = here.iter().map(|room| {
                let sums = sums(room, i);
                sums.values().filter(|&&time| time >= 0.1).count() as f32
            });
            format!(
                "{:.1} things of 0.1 s or more, the first is {tops:?}",
                mean(kinds)
            )
        };
        println!(
            "\nlevel {:?}: {} tracks, {none} without a pilot; under gold {:.1} / {:.1} / {:.1}%; {}",
            level.map(|level| level + 1),
            here.len(),
            at(0.0),
            at(0.5),
            at(1.0),
            share(0)
        );
        let of = |f: &dyn Fn(&Room) -> f32| mean(here.iter().map(|room| f(room)));
        let some = |what: usize| here.iter().filter(|room| room.worth[what] >= 0.1).count();
        println!(
            "  braver everywhere alike gets {:.0}% of the way; tracks that ask to know (0.1 s or more): what each part bears {}, the line {}, the leaps {}, the pads {}",
            100.0 * of(&|room| room.alike) / of(&|room| room.times[2] - room.times[3]),
            some(0),
            some(1),
            some(2),
            some(3)
        );
        println!("  silver to gold: {}", share(1));
        println!(
            "  the search: {:.0} thousand ticks, {:.1} s",
            mean(here.iter().map(|r| r.work as f32 / 1000.0)),
            mean(here.iter().map(|r| r.took))
        );
    }
}

fn sums(room: &Room, i: usize) -> BTreeMap<&'static str, f32> {
    let mut sums: BTreeMap<&str, f32> = BTreeMap::new();
    for loss in &room.losses[i] {
        *sums.entry(thing(&room.course, loss)).or_default() += loss.time;
    }
    sums
}

fn by_what(room: &Room, i: usize) -> String {
    let sums = sums(room, i);
    let parts: Vec<String> = THINGS
        .iter()
        .filter_map(|thing| Some((thing, *sums.get(thing)?)))
        .filter(|(_, time)| time.abs() >= 0.05)
        .map(|(thing, time)| format!("{thing} {time:.2}"))
        .collect();
    parts.join(", ")
}

fn seconds(trace: &Trace) -> f32 {
    trace.time.map_or(f32::NAN, |time| time as f32 / 100.0)
}

fn row(audit: &Audit) {
    let [bronze, silver, gold] = [0, 1, 2].map(|i| seconds(&audit.drivers[i]));
    println!(
        "{:<16} {:5.0} m  bronze {bronze:6.2} silver {silver:6.2} gold {gold:6.2}  one skill {:6.2}  search {:6.2} ({:+.1}%)",
        audit.name,
        audit.course.length,
        audit.found.whole as f32 / 100.0,
        seconds(&audit.found.best),
        100.0 * (seconds(&audit.found.best) / gold - 1.0),
    );
}

fn report(audits: &[&Audit]) {
    println!("Where the time is won (share of the length; share of the seconds between):");
    println!(
        "  {:<20} {:>6} {:>14} {:>14} {:>14}",
        "", "length", "bronze-silver", "silver-gold", "gold-search"
    );
    let mut rows: BTreeMap<&str, [f32; 4]> = BTreeMap::new();
    let mut pieces: BTreeMap<String, Vec<[f32; 7]>> = BTreeMap::new();
    for audit in audits {
        let all = [0, 1, 2].map(|i| &audit.drivers[i]);
        let runs = [all[0], all[1], all[2], &audit.found.best];
        if runs.iter().any(|run| run.time.is_none()) {
            continue;
        }
        for (i, part) in audit.course.parts.iter().enumerate() {
            let took = runs.map(|run| (run.at[i + 1] - run.at[i]) as f32 / 100.0);
            let row = rows.entry(class(part)).or_default();
            row[0] += part.piece().length;
            for k in 0..3 {
                row[k + 1] += took[k] - took[k + 1];
            }
            let gold = all[2];
            let ticks = ((gold.at[i + 1] - gold.at[i]) as f32).max(1.0);
            let id = part
                .piece()
                .id
                .trim_end_matches("-l")
                .trim_end_matches("-r");
            let dirt = match part.surface {
                Surface::Tarmac => String::new(),
                other => format!(" {}", other.name()),
            };
            pieces.entry(format!("{id}{dirt}")).or_default().push([
                took[2],
                gold.flat[i] as f32 / ticks,
                gold.brake[i] as f32 / ticks,
                gold.air[i] as f32 / ticks,
                100.0 * (took[1] / took[2] - 1.0),
                100.0 * (1.0 - took[3] / took[2]),
                audit.found.skills[i].grip,
            ]);
        }
    }
    let sums = rows.values().fold([0.0f32; 4], |mut sums, row| {
        for (sum, value) in sums.iter_mut().zip(row) {
            *sum += value;
        }
        sums
    });
    for (name, row) in &rows {
        let share = |k: usize| 100.0 * row[k] / sums[k].max(0.01);
        println!(
            "  {name:<20} {:5.0}% {:13.0}% {:13.0}% {:13.0}%",
            share(0),
            share(1),
            share(2),
            share(3)
        );
    }
    println!(
        "Pieces under the gold driver: times passed, share flat out with still hands, braking, in"
    );
    println!(
        "the air; percent silver is slower there, percent the search is faster, grip it chose:"
    );
    for (id, rows) in &pieces {
        let of = |k: usize| mean(rows.iter().map(|row| row[k]));
        println!(
            "  {id:<18} {:4}  flat {:3.0}%  brake {:3.0}%  air {:3.0}%  silver {:+5.1}%  search {:+5.1}%  grip {:.2}",
            rows.len(),
            100.0 * of(1),
            100.0 * of(2),
            100.0 * of(3),
            of(4),
            of(5),
            of(6)
        );
    }
    let back: Vec<[f32; 3]> = audits.iter().flat_map(|a| a.back.clone()).collect();
    for (k, when) in ["at once", "after 1 s", "after 3 s"].iter().enumerate() {
        let mut costs: Vec<f32> = back
            .iter()
            .map(|b| b[k])
            .filter(|v| v.is_finite())
            .collect();
        costs.sort_by(f32::total_cmp);
        if costs.is_empty() {
            continue;
        }
        println!(
            "Going back to a checkpoint {when} costs {:.2} s (from {:.2} to {:.2}); {} of {} times it wins",
            costs[costs.len() / 2],
            costs[0],
            costs[costs.len() - 1],
            costs.iter().filter(|&&c| c < 0.0).count(),
            costs.len()
        );
    }
    let hands: Vec<(f32, f32, f32)> = audits.iter().flat_map(|a| a.hands.clone()).collect();
    println!(
        "Flights: {}, {:.2} s each; a hand on the wheel wins {:.3} s at the mean, at most {:.2} s; other feet {:.3} s, at most {:.2} s",
        hands.len(),
        mean(hands.iter().map(|h| h.0)),
        mean(hands.iter().map(|h| h.1.max(0.0))),
        hands.iter().map(|h| h.1).fold(0.0, f32::max),
        mean(hands.iter().map(|h| h.2.max(0.0))),
        hands.iter().map(|h| h.2).fold(0.0, f32::max)
    );
    demands(audits);
}

/// What the gold driver has to do on these tracks.
fn demands(audits: &[&Audit]) {
    let gold = |a: &Audit| a.drivers[2].clone();
    let good: Vec<&&Audit> = audits.iter().filter(|a| gold(a).time.is_some()).collect();
    let minute = |f: &dyn Fn(&Audit, &Trace) -> f32| {
        let each: Vec<f32> = good
            .iter()
            .map(|a| {
                let trace = gold(a);
                f(a, &trace) * 60.0 / seconds(&trace)
            })
            .collect();
        let middle = mean(each.iter().copied());
        let off = mean(each.iter().map(|v| (v - middle).powi(2))).sqrt();
        format!("{middle:.1} ± {off:.1}")
    };
    let brakes = |_: &Audit, t: &Trace| {
        (0..t.brake.len())
            .filter(|&i| t.brake[i] > 15 && (i == 0 || t.brake[i - 1] <= 15))
            .count() as f32
    };
    // The different things a track asks for: what the level has, and what this one shows of it.
    let kinds = |a: &Audit| {
        let any = |of: &dyn Fn(&Placed) -> bool| usize::from(a.course.parts.iter().any(of));
        let named = |names: &'static [&str]| {
            any(&|part| names.iter().any(|name| part.piece().id.starts_with(name)))
        };
        // What stands behind a jump or a loop and wants something of whoever comes out of it.
        let into = |from: &[&str]| {
            usize::from(a.course.parts.windows(2).any(|pair| {
                let [one, two] = [0, 1].map(|i| pair[i].piece().id.as_str());
                from.iter().any(|name| one.starts_with(name))
                    && !["straight", "gate", "finish"]
                        .iter()
                        .any(|name| two.starts_with(name))
            }))
        };
        let more = into(&["jump", "drop"]) + into(&["loop"]);
        let eight = any(&|part| part.surface == Surface::Dirt)
            + any(&|part| part.surface.name() == "ice")
            + usize::from(a.course.pads().iter().any(|pad| pad.1 != Side::Middle))
            + named(&["bend-1", "bend-2", "bank-2"])
            + named(&["narrow", "chicane"])
            + named(&["jump", "drop"])
            + named(&["wall"])
            + named(&["loop"]);
        [eight, eight + more]
    };
    println!(
        "  different things asked for, of 8: {:.1}, with what a leap or a loop leads into, of 10: {:.1}; pads at the side: {} a minute",
        mean(good.iter().map(|a| kinds(a)[0] as f32)),
        mean(good.iter().map(|a| kinds(a)[1] as f32)),
        minute(&|a, _| a
            .course
            .pads()
            .iter()
            .filter(|p| p.1 != Side::Middle)
            .count() as f32)
    );
    let sum = |v: &[u32]| v.iter().sum::<u32>() as f32;
    println!(
        "{} tracks: gold {:.1} s, bronze +{:.0}%, silver +{:.0}%, one skill {:+.1}%, search {:+.1}%",
        good.len(),
        mean(good.iter().map(|a| seconds(&a.drivers[2]))),
        100.0
            * mean(
                good.iter()
                    .map(|a| seconds(&a.drivers[0]) / seconds(&a.drivers[2]) - 1.0)
            ),
        100.0
            * mean(
                good.iter()
                    .map(|a| seconds(&a.drivers[1]) / seconds(&a.drivers[2]) - 1.0)
            ),
        100.0
            * mean(
                good.iter()
                    .map(|a| a.found.whole as f32 / 100.0 / seconds(&a.drivers[2]) - 1.0)
            ),
        100.0
            * mean(
                good.iter()
                    .map(|a| seconds(&a.found.best) / seconds(&a.drivers[2]) - 1.0)
            ),
    );
    let pads: Vec<(Side, [Aim; 2])> = good
        .iter()
        .flat_map(|a| {
            let sides = a.course.pads().into_iter().map(|(_, side)| side);
            let aims = a.aims.iter().copied().zip(a.found.aims.iter().copied());
            sides
                .zip(aims)
                .map(|(side, (gold, search))| (side, [gold, search]))
        })
        .collect();
    for (name, middle) in [("in the middle", true), ("at the side", false)] {
        let of = pads.iter().filter(|pad| (pad.0 == Side::Middle) == middle);
        let count = |aim: Aim, who: usize| of.clone().filter(|pad| pad.1[who] == aim).count();
        println!(
            "  pads {name}: {}; gold takes {}, search takes {}",
            of.clone().count(),
            count(Aim::Take, 0),
            count(Aim::Take, 1)
        );
    }
    let worth = good
        .iter()
        .map(|a| seconds(&a.meek) - seconds(&a.drivers[2]));
    println!(
        "  bravery about pads wins gold {:.2} s; more than 0.1 s on {} tracks",
        mean(worth.clone()),
        worth.filter(|&w| w > 0.1).count()
    );
    let worth = good
        .iter()
        .map(|a| seconds(&a.blunt) - seconds(&a.drivers[2]));
    println!(
        "  flying wins gold {:.2} s a track against a foot on the gas; more than 0.1 s on {} tracks, which falls on {}",
        mean(worth.clone()),
        worth.filter(|&w| w > 0.1).count(),
        good.iter().filter(|a| a.blunt.time.is_none()).count()
    );
    println!(
        "  of a minute of gold, seconds flat out with still hands: {}",
        minute(&|_, t| sum(&t.flat) / 100.0)
    );
    println!(
        "  braking: {} s, {} times",
        minute(&|_, t| sum(&t.brake) / 100.0),
        minute(&brakes)
    );
    println!("  in the air: {} s", minute(&|_, t| sum(&t.air) / 100.0));
    for surface in Surface::ALL.into_iter().skip(1) {
        let on = |a: &Audit, t: &Trace| {
            let there = |i: &usize| a.course.parts[*i].surface == surface;
            let parts = (0..a.course.parts.len()).filter(there);
            parts.map(|i| (t.at[i + 1] - t.at[i]) as f32 / 100.0).sum()
        };
        println!("  on {}: {} s", surface.name(), minute(&on));
    }
    for name in ["bends", "walls", "jumps", "pads"] {
        let of = |a: &Audit, t: &Trace| {
            let there = |i: &usize| class(&a.course.parts[*i]).starts_with(name);
            let parts = (0..a.course.parts.len()).filter(there);
            parts.map(|i| (t.at[i + 1] - t.at[i]) as f32 / 100.0).sum()
        };
        println!("  in {name}: {} s", minute(&of));
    }
    // Kept for whoever wants one track's run.
    let _ = Attempt::new;
}
