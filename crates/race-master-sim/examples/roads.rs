//! What can be built with the pieces, and what cannot.
//!
//! - `list [PIECES]`: thirty short roads that somebody who builds expects to make, each told by what it
//!   has to do and where it has to end, not by pieces. For each it looks for a row of at most five
//!   pieces that does it, and has the three drivers come over it.
//! - `ends [PIECES]`: every end that the ten tracks and generated ones have while they are laid: how
//!   many of the ways on that the grid has a piece goes, and how much of the grid around can be
//!   reached with a few.
//! - `choose`: which of the pieces that the kit does not have close most of the gaps, one after the other.
//! - `drive SKILL PIECE…`: how a driver (0 to 2) comes over a row of pieces, after the same run-up.
//! - `over PIECE…`: which drivers come over each of these, at which speeds, and how far aside it throws them.
//!
//! `PIECES` takes only so many of the pieces, from the first on: `42` is what the kit has.

use race_master_sim::driver::SKILLS;
use race_master_sim::generate::{Generator, TrackId};
use race_master_sim::piece::{Frame, Join, KIT_PIECES as KIT, PIECES, Piece, Role};
use race_master_sim::replay::Attempt;
use race_master_sim::run::Run;
use race_master_sim::series::SERIES;
use race_master_sim::track::{Builder, HIGHEST, LOWEST, Placed, Site, Spot, Track};
use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let most = args.get(1).and_then(|a| a.parse().ok());
    let most = most.unwrap_or(PIECES.len()).min(PIECES.len());
    let known: Vec<u8> = (0..most as u8).collect();
    match args.first().map(String::as_str) {
        Some("list") => list(&known),
        Some("ends") => ends(&known),
        Some("choose") => choose(),
        Some("over") => args[1..].iter().for_each(|id| over(id)),
        Some("drive") => drive(most.min(2), &args[2..]),
        _ => println!(
            "roads list [PIECES] | ends [PIECES] | choose | over PIECE… | drive SKILL PIECE…"
        ),
    }
}

/// A place on a road, every two metres.
struct Place {
    frame: Frame,
    paved: bool,
    pad: bool,
    /// It belongs to a bend, and to one of a quarter turn.
    turns: bool,
    quarter: bool,
    /// Metres over the road's beginning.
    height: f32,
}

impl Place {
    fn grade(&self) -> f32 {
        self.frame.ahead.1
    }
    /// How far the road leans to a side: 1 is a wall, above it is over the car's head.
    fn lean(&self) -> f32 {
        1.0 - self.frame.up.1
    }
    /// Which side is up: the right one above 0.
    fn side(&self) -> f32 {
        self.frame.right().1
    }
}

type Range = RangeInclusive<i32>;

/// A road somebody wants.
struct Wish {
    name: &'static str,
    /// Where it ends: half cells to the right, levels up, half cells ahead, quarter turns to the right.
    right: Range,
    up: Range,
    ahead: Range,
    turn: u8,
    /// The longest it may be (metres).
    most: f32,
    does: fn(&[Place]) -> bool,
}

/// Half cells and levels that a road takes while it is under way.
const ROOM: i32 = 14;

fn any(_: &[Place]) -> bool {
    true
}

/// Metres of road for which `is` holds.
fn metres(places: &[Place], is: impl Fn(&Place) -> bool) -> f32 {
    places.iter().filter(|place| is(place)).count() as f32 * 2.0
}

/// The longest stretch in one go for which `is` holds (metres).
fn longest(places: &[Place], is: impl Fn(&Place) -> bool) -> f32 {
    let (mut most, mut now) = (0, 0);
    for place in places {
        now = if is(place) { now + 1 } else { 0 };
        most = most.max(now);
    }
    most as f32 * 2.0
}

fn paved(places: &[Place]) -> bool {
    places.iter().all(|place| place.paved)
}

/// Climbs (or falls, with −1) wherever it turns, but for the first and last metres of it.
fn turns_at_a_slope(places: &[Place], way: f32) -> bool {
    let bend = metres(places, |p| p.turns);
    let slope = metres(places, |p| p.turns && p.grade() * way > 0.02);
    paved(places) && bend > 40.0 && slope > 0.7 * bend
}

fn steepest(places: &[Place]) -> f32 {
    places.iter().map(|p| p.grade().abs()).fold(0.0, f32::max)
}

/// Leans over to a side by 60° or more; the sides and the top of a loop do not.
fn on_a_wall(place: &Place) -> bool {
    place.lean() > 0.5 && place.side().abs() > 0.8
}

/// From the first wall to the last, the longest stretch that leans by less than 11° (metres).
fn level_between_walls(places: &[Place]) -> Option<f32> {
    let first = places.iter().position(on_a_wall)?;
    let last = places.iter().rposition(on_a_wall)?;
    Some(longest(&places[first..=last], |p| p.lean() < 0.02))
}

fn both_walls(places: &[Place]) -> bool {
    let wall = |right: bool| {
        let on = |p: &Place| on_a_wall(p) && (p.side() > 0.0) == right;
        metres(places, on) > 24.0
    };
    wall(true) && wall(false)
}

/// Turns back over its head, and by no quarter bend.
fn half_loop(places: &[Place]) -> bool {
    let over = metres(places, |p| p.frame.up.1 < -0.5) > 4.0;
    paved(places) && over && places.iter().all(|p| !p.quarter)
}

fn over_head(places: &[Place]) -> bool {
    metres(places, |p| p.frame.up.1 < -0.7) > 4.0
}

/// The height of the road where it goes on behind the first gap, over where it broke off (metres).
fn leap(places: &[Place]) -> Option<f32> {
    let lip = places.iter().position(|p| !p.paved)?;
    let land = places[lip..].iter().position(|p| p.paved)? + lip;
    Some(places[land].frame.at.1 - places[lip.max(1) - 1].frame.at.1)
}

const fn wish(
    name: &'static str,
    right: Range,
    up: Range,
    ahead: Range,
    turn: u8,
    most: f32,
    does: fn(&[Place]) -> bool,
) -> Wish {
    Wish {
        name,
        right,
        up,
        ahead,
        turn,
        most,
        does,
    }
}

fn wishes() -> Vec<Wish> {
    vec![
        wish("One level up", 0..=0, 1..=1, 2..=10, 0, 300.0, paved),
        wish("One level down", 0..=0, -1..=-1, 2..=10, 0, 300.0, paved),
        wish(
            "Two levels up, straight on",
            0..=0,
            2..=2,
            2..=12,
            0,
            300.0,
            paved,
        ),
        wish(
            "Two levels down, straight on",
            0..=0,
            -2..=-2,
            2..=12,
            0,
            300.0,
            paved,
        ),
        wish(
            "A gentle climb over a long straight",
            0..=0,
            2..=4,
            8..=20,
            0,
            340.0,
            |p| paved(p) && steepest(p) < 0.15 && longest(p, |p| p.grade() < 0.01) < 24.0,
        ),
        wish(
            "A steep climb of six levels",
            0..=0,
            6..=6,
            4..=14,
            0,
            300.0,
            paved,
        ),
        wish(
            "Over a crest and down",
            0..=0,
            0..=0,
            4..=16,
            0,
            300.0,
            |p| p.iter().any(|p| p.height > 7.0),
        ),
        wish(
            "A bridge over another road",
            0..=0,
            0..=0,
            12..=24,
            0,
            400.0,
            |p| paved(p) && longest(p, |p| p.height > 11.0) > 40.0,
        ),
        wish(
            "A quarter bend that climbs",
            1..=9,
            1..=8,
            1..=9,
            1,
            260.0,
            |p| turns_at_a_slope(p, 1.0),
        ),
        wish(
            "A quarter bend that falls",
            1..=9,
            -8..=-1,
            1..=9,
            1,
            260.0,
            |p| turns_at_a_slope(p, -1.0),
        ),
        wish(
            "A climbing hairpin",
            4..=12,
            2..=16,
            -4..=4,
            2,
            420.0,
            |p| turns_at_a_slope(p, 1.0),
        ),
        wish(
            "A falling hairpin",
            4..=12,
            -16..=-2,
            -4..=4,
            2,
            420.0,
            |p| turns_at_a_slope(p, -1.0),
        ),
        wish(
            "Round in a circle, up over itself",
            0..=0,
            3..=24,
            0..=0,
            0,
            560.0,
            |p| turns_at_a_slope(p, 1.0),
        ),
        wish("A level hairpin", 4..=12, 0..=0, -4..=4, 2, 300.0, paved),
        wish(
            "A lane two cells to the side",
            4..=4,
            0..=0,
            4..=16,
            0,
            300.0,
            any,
        ),
        wish(
            "Down a hill into a loop",
            -4..=4,
            -4..=-4,
            8..=18,
            0,
            420.0,
            over_head,
        ),
        wish("Two loops", -4..=4, 0..=0, 8..=18, 0, 500.0, |p| {
            metres(p, |p| p.frame.up.1 < -0.7) > 60.0
        }),
        wish(
            "A half loop onto an upper deck",
            -4..=4,
            3..=14,
            -10..=10,
            2,
            420.0,
            half_loop,
        ),
        wish(
            "A half loop down under the road",
            -4..=4,
            -14..=-3,
            -10..=10,
            2,
            420.0,
            half_loop,
        ),
        wish(
            "A roll like a corkscrew",
            -4..=4,
            0..=0,
            4..=16,
            0,
            400.0,
            |p| over_head(p) && p.iter().all(|p| p.height < 20.0),
        ),
        wish(
            "A wall ride of 160 m",
            -4..=4,
            0..=0,
            8..=20,
            0,
            500.0,
            |p| longest(p, on_a_wall) > 160.0,
        ),
        wish(
            "From wall to wall, never level",
            -4..=4,
            0..=0,
            6..=20,
            0,
            420.0,
            |p| {
                let over = p.iter().any(|p| p.frame.up.1 < 0.0);
                both_walls(p) && !over && level_between_walls(p).is_some_and(|m| m < 12.0)
            },
        ),
        wish(
            "A wall ride that goes on round a bend",
            4..=20,
            0..=0,
            4..=20,
            1,
            460.0,
            |p| {
                // On the wall in the bend as well as before or behind it.
                metres(p, |p| on_a_wall(p) && !p.turns) > 24.0
                    && metres(p, |p| on_a_wall(p) && p.turns) > 24.0
                    && level_between_walls(p).is_some_and(|m| m < 12.0)
            },
        ),
        wish(
            "A bank out of a leap",
            5..=5,
            0..=0,
            10..=20,
            1,
            340.0,
            |p| leap(p).is_some() && metres(p, |p| p.lean() > 0.1) > 40.0,
        ),
        wish(
            "A leap onto a higher road",
            0..=0,
            1..=4,
            6..=16,
            0,
            340.0,
            |p| leap(p).is_some_and(|up| up > -1.5),
        ),
        wish(
            "A leap down two levels",
            0..=0,
            -2..=-2,
            6..=16,
            0,
            340.0,
            |p| leap(p).is_some(),
        ),
        wish(
            "A leap down four levels or more",
            0..=0,
            -8..=-4,
            6..=16,
            0,
            340.0,
            |p| leap(p).is_some_and(|up| up < -9.0),
        ),
        wish(
            "A leap off the end of a climb",
            0..=0,
            0..=8,
            6..=18,
            0,
            400.0,
            |p| {
                let lip = p.iter().position(|p| !p.paved).unwrap_or(0);
                lip > 24 && p[lip - 16..lip].iter().all(|p| p.grade() > 0.1)
            },
        ),
        wish("A pad on a climb", 0..=0, 1..=6, 4..=14, 0, 340.0, |p| {
            p.iter().any(|p| p.pad && p.grade() > 0.05)
        }),
        wish("A narrow bend", 1..=9, 0..=0, 1..=9, 1, 260.0, |p| {
            metres(p, |p| p.turns && p.frame.half < 5.5) > 24.0
        }),
    ]
}

fn profile(parts: &[Placed]) -> Vec<Place> {
    let mut places = Vec::new();
    let mut from = None;
    for part in parts {
        let piece = part.piece();
        let count = (piece.length / 2.0).round().max(1.0) as usize;
        for i in 0..count {
            let along = piece.length * i as f32 / count as f32;
            let frame = part.frame(piece.at(along));
            places.push(Place {
                height: frame.at.1 - *from.get_or_insert(frame.at.1),
                frame,
                paved: piece.paved(along),
                pad: part.pads().any(|p| (p.from..p.to).contains(&along)),
                turns: piece.turn != 0,
                quarter: piece.turn % 2 == 1,
            });
        }
    }
    places
}

/// How many pieces a road may take.
const ROW: usize = 5;
/// The level at which roads are tried.
const AT: i32 = 14;

struct Hunt<'a> {
    wish: &'a Wish,
    known: &'a [u8],
    builder: Builder,
    length: f32,
    /// What does it, but the drivers do not come over it.
    fell: Option<(Vec<u8>, [bool; 3])>,
    tried: usize,
}

impl Hunt<'_> {
    /// Tries rows of exactly `left` more pieces.
    fn go(&mut self, left: usize) -> Option<Vec<u8>> {
        let (next, wish) = (self.builder.next, self.wish);
        if left == 0 {
            let exit = [next.x, next.level - AT, -next.z];
            let there = wish.right.contains(&exit[0])
                && wish.up.contains(&exit[1])
                && wish.ahead.contains(&exit[2])
                && next.turn == wish.turn
                && self.builder.leaves() == Join::Flat;
            return if there { self.judge() } else { None };
        }
        // Too far to come back in time.
        let far = |at: i32, range: &Range| (range.start() - at).max(at - range.end());
        let far = far(next.x, &wish.right).max(far(-next.z, &wish.ahead));
        if far > 12 * left as i32 {
            return None;
        }
        for &number in self.known {
            let piece = &PIECES[usize::from(number)];
            if piece.role != Role::Road
                || piece.enters != self.builder.leaves()
                || self.length + piece.length > wish.most
            {
                continue;
            }
            let before = self.builder.next;
            let part = self.builder.push(number);
            let out = part.exit();
            if out.x.abs() <= ROOM + 8 && (-ROOM..=ROOM + 12).contains(&-out.z) {
                self.length += piece.length;
                let found = self.go(left - 1);
                self.length -= piece.length;
                if found.is_some() {
                    return found;
                }
            }
            self.builder.track.parts.pop();
            self.builder.next = before;
            if self.tried > 60 {
                return None;
            }
        }
        None
    }

    fn judge(&mut self) -> Option<Vec<u8>> {
        let parts = &self.builder.track.parts;
        let mut site = Site::default();
        for (i, part) in parts.iter().enumerate() {
            if site.against(part).next().is_some() {
                return None;
            }
            site.fill(part, i);
        }
        if !(self.wish.does)(&profile(parts)) {
            return None;
        }
        self.tried += 1;
        let row: Vec<u8> = parts.iter().map(|part| part.piece).collect();
        let through = driven(&row);
        if through == [true; 3] {
            return Some(row);
        }
        let better = |fell: &(Vec<u8>, [bool; 3])| {
            through.iter().filter(|&&t| t).count() > fell.1.iter().filter(|&&t| t).count()
        };
        if self.fell.as_ref().is_none_or(better) {
            self.fell = Some((row, through));
        }
        None
    }
}

/// Which of the drivers come over these pieces, with a run-up and a pad before them.
fn driven(row: &[u8]) -> [bool; 3] {
    let track = tried(row);
    let course = Arc::new(track.way().expect("a finish"));
    let run = Run::new(course);
    SKILLS.map(|skill| Attempt::new(run.clone(), skill).finish(&track).is_ok())
}

fn over(id: &str) {
    let piece = Piece::number(id).expect("a piece");
    let mut builder = Builder::new(AT).with("start");
    builder = builder.with(match PIECES[usize::from(piece)].enters {
        Join::Flat => "straight-2",
        Join::Up => "climb-in",
        Join::Down => "fall-in",
    });
    builder.push(piece);
    builder = match builder.leaves() {
        Join::Flat => builder,
        Join::Up => builder.with("climb-out"),
        Join::Down => builder.with("fall-out"),
    };
    let track = builder
        .with("straight-2")
        .with("straight-2")
        .with("finish")
        .track;
    let course = Arc::new(track.way().expect("a finish"));
    let (from, to) = (course.begins[2], course.begins[3]);
    println!(
        "{id}, by the speed (m/s) at which somebody comes to it: metres aside of the line, or - for a fall"
    );
    for skill in SKILLS {
        print!("  {:6}", skill.name);
        for speed in (36..=84).step_by(4) {
            let run = Run::from(Arc::clone(&course), from - 24.0, speed as f32);
            let mut attempt = Attempt::new(run, skill);
            let mut aside = 0.0f32;
            let result = loop {
                let along = attempt.run.car.along;
                if (from..to + 40.0).contains(&along) {
                    let frame = course.at(along);
                    let side = (attempt.run.motion().position - frame.at).dot(frame.right());
                    let place = &attempt.driver.line.places[(along / 2.0) as usize];
                    aside = aside.max((side - place.offset).abs());
                }
                if let Some(result) = attempt.tick() {
                    break result;
                }
            };
            match result {
                Ok(()) => print!(" {speed}:{aside:.1}"),
                Err(_) => print!(" {speed}: - "),
            }
        }
        println!();
    }
}

fn drive(skill: usize, row: &[String]) {
    let row = row.iter().map(|id| Piece::number(id).expect("a piece"));
    let track = tried(&row.collect::<Vec<u8>>());
    let course = Arc::new(track.way().expect("a finish"));
    let mut attempt = Attempt::new(Run::new(Arc::clone(&course)), SKILLS[skill]);
    for tick in 0.. {
        let motion = attempt.run.motion();
        let along = attempt.run.car.along;
        let (part, inside) = course.find(along);
        if tick % 10 == 0 && (5..course.parts.len() - 1).contains(&part) {
            let (frame, line) = (course.at(along), &attempt.driver.line);
            let place = &line.places[(along / 2.0) as usize];
            let off = motion.position - frame.at;
            println!(
                "{:14} {inside:4.0} m  side {:5.1} of {:5.1}  over {:5.2}  {:4.1} m/s of {:4.1}, at least {:4.1}  up {:5.2}  slide {:4.0}° {}",
                course.parts[part].piece().id,
                off.dot(frame.right()),
                place.offset,
                off.dot(frame.up),
                motion.speed(),
                line.speed(along),
                place.least,
                frame.up.1,
                motion.drift().to_degrees(),
                if attempt.run.car.flying() {
                    "in the air"
                } else {
                    ""
                },
            );
        }
        if let Some(result) = attempt.tick() {
            println!("{result:?}");
            return;
        }
    }
}

/// These pieces with a run-up and a pad before them, and a finish behind.
fn tried(row: &[u8]) -> Track {
    let mut builder = Builder::new(AT);
    for id in ["start", "straight-2", "boost", "straight-2", "straight-2"] {
        builder = builder.with(id);
    }
    for &piece in row {
        builder.push(piece);
    }
    builder.with("straight-2").with("finish").track
}

fn names(row: &[u8]) -> String {
    let names: Vec<&str> = row.iter().map(|&i| &*PIECES[usize::from(i)].id).collect();
    names.join(", ")
}

enum Found {
    /// It can be laid and is driven.
    Yes(Vec<u8>),
    /// It can be laid, and who came through.
    Falls(Vec<u8>, [bool; 3]),
    No,
}

fn hunt(wish: &Wish, known: &[u8]) -> Found {
    let mut hunt = Hunt {
        wish,
        known,
        builder: Builder::new(AT),
        length: 0.0,
        fell: None,
        tried: 0,
    };
    for count in 1..=ROW {
        if let Some(row) = hunt.go(count) {
            return Found::Yes(row);
        }
        hunt.builder = Builder::new(AT);
    }
    hunt.fell
        .map_or(Found::No, |(row, who)| Found::Falls(row, who))
}

fn hunts(known: &[u8], which: impl Fn(&str) -> bool) -> Vec<(&'static str, Found)> {
    let mut wishes = wishes();
    wishes.retain(|wish| which(wish.name));
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, Found)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((i, wish)) = {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        wishes.get(i).map(|wish| (i, wish))
                    } {
                        done.push((i, hunt(wish, known)));
                    }
                    done
                })
            })
            .collect();
        let done = workers
            .into_iter()
            .flat_map(|w| w.join().expect("a worker"));
        done.collect()
    });
    found.sort_by_key(|(i, _)| *i);
    let found = found.into_iter();
    found.map(|(i, found)| (wishes[i].name, found)).collect()
}

fn list(known: &[u8]) {
    let all = hunts(known, |_| true);
    let (mut good, mut laid) = (0, 0);
    for (name, found) in &all {
        let what = match found {
            Found::Yes(row) => {
                good += 1;
                format!("yes    {}", names(row))
            }
            Found::Falls(row, who) => {
                laid += 1;
                let who = who.map(|through| if through { 'x' } else { '-' });
                format!("falls  {} {}", String::from_iter(who), names(row))
            }
            Found::No => "NO".to_owned(),
        };
        println!("{name:42} {what}");
    }
    println!(
        "\n{} pieces, {} roads: {good} built and driven, {laid} built but not driven by all, {} not to be built",
        known.len(),
        all.len(),
        all.len() - good - laid
    );
}

/// The ways on that the grid has from an end: a quarter turn, so many levels up or down, and how steep
/// the road then is.
const CLIMBS: Range = -2..=2;
const JOINS: [Join; 3] = [Join::Flat, Join::Up, Join::Down];

/// The tracks of the game and generated ones, as they are laid piece by piece.
fn tracks() -> Vec<(String, Track)> {
    let series = SERIES.iter().map(|e| (e.name.clone(), e.track()));
    let mut tracks: Vec<(String, Track)> = series.collect();
    let made: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..5u8)
            .map(|level| {
                scope.spawn(move || {
                    let seeds = (1..=4).map(|seed| TrackId { seed, level });
                    let made = seeds.filter_map(|id| Generator::new(id).finish().0);
                    made.map(|made| ("generated".to_owned(), made.track))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("tracks"))
            .collect()
    });
    tracks.extend(made);
    tracks
}

type Way = (u8, i32, Join);

fn ways() -> Vec<Way> {
    let mut ways = Vec::new();
    for turn in 0..4 {
        for up in CLIMBS {
            ways.extend(JOINS.map(|join| (turn, up, join)));
        }
    }
    ways
}

fn ends(known: &[u8]) {
    let ways = ways();
    let pieces: Vec<(u8, &Piece)> = known
        .iter()
        .map(|&i| (i, &PIECES[usize::from(i)]))
        .filter(|(_, piece)| piece.role != Role::Start)
        .collect();
    // For each kind of end: how many there are, and for each way on how many have a piece for it at
    // all and one that fits where it is.
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    let mut fits: BTreeMap<Way2, usize> = BTreeMap::new();
    let (mut total, mut any, mut room) = (0usize, 0usize, 0usize);
    for (_, track) in tracks() {
        let order = track.along(track.start().expect("a start"));
        let mut site = Site::default();
        for &i in &order[..order.len() - 1] {
            let part = track.parts[i];
            site.fill(&part, i);
            let (at, leaves) = (part.exit(), part.piece().leaves);
            *count.entry(name(leaves)).or_default() += 1;
            for &(turn, up, join) in &ways {
                total += 1;
                let mut there = pieces.iter().filter(|(_, piece)| {
                    piece.enters == leaves
                        && piece.turn == turn
                        && piece.exit[1] == up
                        && piece.leaves == join
                });
                any += usize::from(there.clone().next().is_some());
                let fit = there.any(|&(number, _)| {
                    let next = Placed {
                        piece: number,
                        at,
                        ..part
                    };
                    let deep = next.cells().any(|(_, low, _)| low < LOWEST - 1);
                    !deep && next.exit().level <= HIGHEST && site.against(&next).next().is_none()
                });
                if fit {
                    room += 1;
                    *fits
                        .entry((name(leaves), turn, up, name(join)))
                        .or_default() += 1;
                }
            }
        }
    }
    println!(
        "{} pieces; ends by the road's steepness: {count:?}",
        known.len()
    );
    let share = |n: usize| 100.0 * n as f32 / total as f32;
    println!(
        "of {} ways on from an end (4 directions, -2 to +2 levels, level or climbing or falling after it) \
         {:.1} % have a piece, {:.1} % one that fits there",
        ways.len(),
        share(any),
        share(room)
    );
    println!("ways on with a piece, by the end's steepness (turn, levels: what follows):");
    for leaves in JOINS {
        for turn in 0..4 {
            for up in CLIMBS {
                let after: Vec<&str> = JOINS
                    .into_iter()
                    .filter(|&join| {
                        pieces.iter().any(|(_, p)| {
                            (p.enters, p.turn, p.exit[1], p.leaves) == (leaves, turn, up, join)
                        })
                    })
                    .map(name)
                    .collect();
                if !after.is_empty() {
                    println!("  {:7} {turn} {up:+}: {}", name(leaves), after.join(" "));
                }
            }
        }
    }
    for row in 1..=4 {
        let (all, there) = reached(known, row);
        println!(
            "with up to {row} pieces {there} of {all} places around an end can be reached ({:.1} %)",
            100.0 * there as f32 / all as f32
        );
    }
}

type Way2 = (&'static str, u8, i32, &'static str);

fn name(join: Join) -> &'static str {
    match join {
        Join::Flat => "level",
        Join::Up => "up",
        Join::Down => "down",
    }
}

/// Of the places within eight cells and four levels of an end, how many a road of up to `row` pieces
/// from there comes to, level; on an open sea, and wherever it would cross itself or not.
fn reached(known: &[u8], row: usize) -> (usize, usize) {
    const FAR: i32 = 16;
    let home = Spot {
        level: AT,
        ..Spot::default()
    };
    let mut seen: HashSet<(Spot, Join)> = HashSet::from([(home, Join::Flat)]);
    let mut last = vec![(home, Join::Flat)];
    for _ in 0..row {
        let mut fresh = Vec::new();
        for (at, leaves) in last {
            for &number in known {
                let piece = &PIECES[usize::from(number)];
                if piece.enters != leaves || !matches!(piece.role, Role::Road | Role::Gate) {
                    continue;
                }
                let [right, up, ahead] = piece.exit;
                let next = (at.step(right, up, ahead, piece.turn), piece.leaves);
                if seen.insert(next) {
                    fresh.push(next);
                }
            }
        }
        last = fresh;
    }
    let (mut all, mut there) = (0, 0);
    for turn in 0..4 {
        for x in -FAR..=FAR {
            for z in -FAR..=FAR {
                for level in AT - 4..=AT + 4 {
                    let spot = Spot { x, level, z, turn };
                    if spot.on_grid() && (x, z) != (0, 0) {
                        all += 1;
                        there += usize::from(seen.contains(&(spot, Join::Flat)));
                    }
                }
            }
        }
    }
    (all, there)
}

/// Pieces that are one and the same to a builder: a left and a right one.
fn families() -> Vec<(String, Vec<u8>)> {
    let mut families: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, piece) in PIECES.iter().enumerate().skip(KIT) {
        let stem = piece.id.strip_suffix("-l").or(piece.id.strip_suffix("-r"));
        let stem = stem.unwrap_or(&piece.id).to_owned();
        match families.iter_mut().find(|(name, _)| *name == stem) {
            Some((_, pieces)) => pieces.push(i as u8),
            None => families.push((stem, vec![i as u8])),
        }
    }
    families
}

/// Which roads each family makes possible by itself; then one after the other what adds most.
fn choose() {
    let kit: Vec<u8> = (0..KIT as u8).collect();
    let yes = |found: &Found| matches!(found, Found::Yes(_));
    let mut open: Vec<&str> = Vec::new();
    for (name, found) in hunts(&kit, |_| true) {
        if !yes(&found) {
            open.push(name);
        }
    }
    println!("the kit: {:?} places; open {open:?}", reached(&kit, 3));
    let mut left = Vec::new();
    for (name, pieces) in families() {
        let with: Vec<u8> = kit.iter().chain(&pieces).copied().collect();
        let mut closes = hunts(&with, |road| open.contains(&road));
        closes.retain(|(_, found)| yes(found));
        let closes: Vec<&str> = closes.into_iter().map(|(road, _)| road).collect();
        let places = reached(&with, 3).1;
        println!("  + {name}: {places} places, {closes:?}");
        left.push((name, pieces, closes));
    }
    let mut known = kit;
    while !left.is_empty() {
        let mut best = (0, (0, 0));
        for (i, (_, pieces, closes)) in left.iter().enumerate() {
            let with: Vec<u8> = known.iter().chain(pieces).copied().collect();
            let new = closes.iter().filter(|road| open.contains(road)).count();
            let worth = (new, reached(&with, 3).1);
            if worth > best.1 {
                best = (i, worth);
            }
        }
        let (i, (new, places)) = best;
        let (name, pieces, closes) = left.remove(i);
        open.retain(|road| !closes.contains(road));
        known.extend(pieces);
        println!(
            "{name}: {new} roads more, {places} places; {} open",
            open.len()
        );
    }
    println!("open: {open:?}");
}
