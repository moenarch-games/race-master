//! Tracks from a seed.
//!
//! The generator lays figures (a sweep of bends, a climb, a loop with its run-up, a jump) one after
//! the other on the grid, never through each other. Then the machine driver drives what it made, in
//! the real simulation, as every one of its three skills. Where a driver falls or is too slow, the
//! track is cut back to before that place and grows on in another way. Only a track that all three
//! have finished is given out, together with their runs: the ghosts and the medal times.
//!
//! It works in small steps, so that a client can let it work beside the picture.

use crate::driver::{Line, SKILLS};
use crate::hash::Chance;
use crate::piece::{Join, PIECES, Piece};
use crate::replay::{Attempt, Recording, Trouble};
use crate::run::Run;
use crate::surface::Surface;
use crate::track::{Builder, Course, HIGHEST, LOWEST, Placed, Track};
use std::collections::HashMap;
use std::sync::Arc;

/// Raised by every change that makes another track of the same seed.
pub const GENERATOR: u16 = 1;
/// From gentle bends to everything at once.
pub const LEVELS: u8 = 5;
/// After this many cuts the seed is given up.
const PATIENCE: u32 = 60;
/// Ticks the machine driver goes in one step of the work.
const SLICE: u32 = 400;

/// Which track: a seed and a level from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackId {
    pub seed: u32,
    pub level: u8,
}

/// A track that can be driven, and by whom in what time.
#[derive(Clone, Debug)]
pub struct Made {
    pub track: Track,
    pub course: Arc<Course>,
    /// One for each of [`SKILLS`].
    pub runs: Vec<Recording>,
}

/// Why a piece of a track was cut off again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cut {
    /// No figure fits any more.
    NoRoom,
    /// The plan says already that the car comes too slowly to a loop, a wall or a jump.
    TooSlow,
    /// A driver fell off there.
    Fell,
    /// A driver came to rest there.
    Stuck,
    /// The slowest driver is faster than a better one.
    Order,
    /// Shorter or longer than its level asks for.
    Length,
}

/// How often what was cut, for the sweep's report.
pub type Cuts = Vec<(Cut, String)>;

/// A figure: what it is called, from which level on it comes, how often, and its pieces. `*` before
/// a piece leaves it out half of the time; `<` stands for the side the figure turns to and `>` for
/// the other.
struct Figure {
    id: &'static str,
    level: u8,
    weight: [f32; LEVELS as usize],
    pieces: &'static [&'static str],
}

const FIGURES: &[Figure] = &[
    figure(
        "straight",
        0,
        [2.0, 1.5, 1.0, 1.0, 0.6],
        &["straight-2", "*straight"],
    ),
    figure(
        "sweep",
        0,
        [4.0, 3.0, 2.0, 1.5, 1.0],
        &["bend-4<", "*straight"],
    ),
    figure(
        "sweeps",
        0,
        [3.0, 2.0, 1.5, 1.0, 1.0],
        &["bend-3<", "*straight", "bend-3>"],
    ),
    figure(
        "bend",
        0,
        [3.0, 3.0, 2.0, 1.5, 1.0],
        &["bend-3<", "*straight-2"],
    ),
    figure(
        "bank",
        0,
        [3.0, 3.0, 2.0, 2.0, 2.0],
        &["bank-3<", "*straight"],
    ),
    figure(
        "banks",
        0,
        [1.5, 2.0, 2.0, 2.0, 2.0],
        &["bank-3<", "*straight", "bank-3>"],
    ),
    figure(
        "ess",
        0,
        [2.0, 2.0, 2.0, 1.5, 1.0],
        &["ess<", "*straight", "*ess>"],
    ),
    figure(
        "climb",
        0,
        [1.5, 2.0, 2.0, 2.0, 2.0],
        &["climb-in", "climb", "*climb", "climb-out", "*straight"],
    ),
    figure(
        "fall",
        0,
        [1.5, 2.0, 2.0, 2.0, 2.0],
        &["fall-in", "fall", "*fall", "fall-out", "*straight"],
    ),
    figure(
        "boost",
        0,
        [1.0, 1.5, 1.5, 1.5, 1.5],
        &["boost", "straight-2"],
    ),
    figure(
        "hump",
        1,
        [0.0, 2.0, 1.5, 1.0, 1.0],
        &["straight", "hump", "straight"],
    ),
    figure(
        "dip",
        1,
        [0.0, 2.0, 1.5, 1.0, 1.0],
        &["dip", "*hump", "straight"],
    ),
    figure(
        "waves",
        2,
        [0.0, 0.0, 1.0, 1.0, 1.0],
        &["hump", "dip", "straight"],
    ),
    figure(
        "tight",
        1,
        [0.0, 2.0, 2.0, 1.5, 1.5],
        &["bend-2<", "*bend-2>", "straight"],
    ),
    figure(
        "steep bend",
        1,
        [0.0, 1.5, 2.0, 2.0, 2.0],
        &["bank-2<", "*bank-2>"],
    ),
    figure(
        "chicane",
        1,
        [0.0, 1.5, 1.0, 1.0, 1.0],
        &["chicane<", "*straight"],
    ),
    figure(
        "narrow",
        1,
        [0.0, 1.0, 1.0, 1.0, 1.0],
        &["narrow", "*bend-3<"],
    ),
    figure(
        "corner",
        2,
        [0.0, 0.0, 1.0, 1.0, 1.0],
        &["straight", "bend-1<", "straight"],
    ),
    figure("bowl", 2, [0.0, 0.0, 2.0, 2.0, 2.0], &["bowl<", "straight"]),
    figure(
        "jump",
        2,
        [0.0, 0.0, 3.0, 2.0, 2.0],
        &["straight-2", "jump-1", "straight"],
    ),
    figure(
        "far jump",
        3,
        [0.0, 0.0, 0.0, 3.5, 3.5],
        &["boost", "straight-2", "jump-2", "straight-2"],
    ),
    figure(
        "drop",
        3,
        [0.0, 0.0, 0.0, 2.0, 2.0],
        &["straight", "drop", "straight-2"],
    ),
    figure(
        "wall bend",
        3,
        [0.0, 0.0, 0.0, 3.5, 2.5],
        &["straight-2", "wall-bend<", "straight"],
    ),
    figure(
        "wall",
        3,
        [0.0, 0.0, 0.0, 2.5, 2.0],
        &["straight", "*boost", "wall<", "straight"],
    ),
    figure(
        "loop",
        4,
        [0.0, 0.0, 0.0, 0.0, 4.5],
        &["straight", "boost", "straight-2", "loop<", "straight"],
    ),
    figure(
        "loop to wall",
        4,
        [0.0, 0.0, 0.0, 0.0, 1.5],
        &["boost", "straight-2", "loop<", "wall-bend<", "straight"],
    ),
];

const fn figure(
    id: &'static str,
    level: u8,
    weight: [f32; LEVELS as usize],
    pieces: &'static [&'static str],
) -> Figure {
    Figure {
        id,
        level,
        weight,
        pieces,
    }
}

/// How long a track of each level is at least and at most (metres), and the metres from one
/// checkpoint to the next.
const LENGTHS: [[f32; 2]; LEVELS as usize] = [
    [1300.0, 1700.0],
    [1600.0, 2100.0],
    [1900.0, 2500.0],
    [2200.0, 3000.0],
    [2500.0, 3500.0],
];
const GATES: f32 = 380.0;
/// The finish and the straight before it.
const RUN_OUT: f32 = 260.0;
/// A track stays within this many half cells of its start.
const REACH: i32 = 36;

/// See the module.
#[derive(Clone, Debug)]
pub struct Generator {
    pub id: TrackId,
    chance: Chance,
    length: f32,
    parts: Vec<Placed>,
    /// Where each figure began, and which it is.
    figures: Vec<(usize, usize)>,
    dirt: bool,
    stage: Stage,
    runs: Vec<Recording>,
    pub cuts: Cuts,
}

#[derive(Clone, Debug)]
enum Stage {
    Laying,
    Driving(Box<(Track, Arc<Course>, Run, Attempt)>),
}

/// What a step of the work came to.
#[derive(Clone, Debug)]
pub enum Progress {
    /// Going on; the share done, at a guess.
    Working(f32),
    Done(Box<Made>),
    /// Nothing came of this seed.
    GaveUp,
}

impl Generator {
    #[must_use]
    pub fn new(id: TrackId) -> Self {
        let level = id.level.min(LEVELS - 1);
        let label = 0x7261_636b ^ u64::from(level) << 32 ^ u64::from(GENERATOR) << 40;
        let mut chance = Chance::new(u64::from(id.seed), label);
        let [least, most] = LENGTHS[usize::from(level)];
        let length = chance.between(least, most);
        let mut start = Builder::new(LOWEST + 2 + (chance.unit() * 5.0) as i32);
        for id in ["start", "straight-2"] {
            start = start.with(id);
        }
        Self {
            id: TrackId {
                seed: id.seed,
                level,
            },
            chance,
            length,
            parts: start.track.parts,
            figures: Vec::new(),
            dirt: false,
            stage: Stage::Laying,
            runs: Vec::new(),
            cuts: Vec::new(),
        }
    }

    /// Works to the end.
    #[must_use]
    pub fn finish(mut self) -> (Option<Made>, Cuts) {
        loop {
            match self.step() {
                Progress::Working(_) => {}
                Progress::Done(made) => return (Some(*made), self.cuts),
                Progress::GaveUp => return (None, self.cuts),
            }
        }
    }

    /// A few milliseconds of the work.
    pub fn step(&mut self) -> Progress {
        if self.cuts.len() as u32 > PATIENCE {
            return Progress::GaveUp;
        }
        match std::mem::replace(&mut self.stage, Stage::Laying) {
            Stage::Laying => self.lay(),
            Stage::Driving(mut driving) => {
                for _ in 0..SLICE {
                    let Some(result) = driving.3.tick() else {
                        continue;
                    };
                    return self.judge(*driving, result);
                }
                self.stage = Stage::Driving(driving);
            }
        }
        Progress::Working(self.share())
    }

    fn share(&self) -> f32 {
        let laid = (self.parts.len() as f32 / (self.length / 70.0)).min(1.0);
        0.3 * laid + 0.7 * self.runs.len() as f32 / SKILLS.len() as f32
    }

    /// Cuts the track back to the figure before the part `at`.
    fn cut(&mut self, at: usize, why: Cut) {
        let at = at.min(self.parts.len().saturating_sub(1));
        let from = self.figures.partition_point(|&(begin, _)| begin <= at);
        let name = self.parts[at].piece().id.clone();
        self.cuts.push((why, name));
        // Mostly the figure itself, sometimes the one that led to it.
        let back = 1 + usize::from(self.chance.happens(0.35)) + self.cuts.len() / 12;
        self.shorten(from.saturating_sub(back));
        self.stage = Stage::Laying;
        self.runs.clear();
    }

    fn shorten(&mut self, figures: usize) {
        if let Some(&(begin, _)) = self.figures.get(figures) {
            self.parts.truncate(begin);
            self.figures.truncate(figures);
        }
    }

    fn lay(&mut self) {
        let mut length: f32 = self.parts.iter().map(|p| p.piece().length).sum();
        let mut site = Site::default();
        for part in &self.parts {
            site.fill(part);
        }
        while length < self.length - RUN_OUT {
            if !self.figure(&mut site) {
                self.cut(self.parts.len() - 1, Cut::NoRoom);
                return;
            }
            length = self.parts.iter().map(|p| p.piece().length).sum();
        }
        if self
            .append(&mut site, &["straight-2", "finish"], false, false)
            .is_none()
        {
            self.cut(self.parts.len() - 1, Cut::NoRoom);
            return;
        }
        let track = Track {
            parts: self.parts.clone(),
        };
        self.parts.truncate(self.parts.len() - 2);
        let course = match track.check() {
            Ok(course) => Arc::new(course),
            Err(faults) => unreachable!("the generator laid a bad track: {faults:?}"),
        };
        // The plans of all drivers first: they cost next to nothing.
        for skill in &SKILLS {
            if let Some(along) = Line::new(&course, skill, 0.0).too_slow() {
                self.cut(course.find(along).0, Cut::TooSlow);
                return;
            }
        }
        let run = Run::new(Arc::clone(&course));
        // The fastest first: it is the likeliest to fall.
        let attempt = Attempt::new(run.clone(), SKILLS[SKILLS.len() - 1]);
        self.stage = Stage::Driving(Box::new((track, course, run, attempt)));
    }

    fn judge(
        &mut self,
        driving: (Track, Arc<Course>, Run, Attempt),
        result: Result<(), Trouble>,
    ) -> Progress {
        let (track, course, run, attempt) = driving;
        if let Err(trouble) = result {
            let why = match trouble {
                Trouble::Fell(_) => Cut::Fell,
                Trouble::Stuck(_) => Cut::Stuck,
            };
            // It may have been the piece before that threw it off.
            self.cut(course.find(trouble.along()).0, why);
            return Progress::Working(self.share());
        }
        let recording =
            Recording::of(&attempt.run, &track, attempt.controls).expect("a finished run");
        // They come from the fastest to the slowest and are kept the other way round.
        if self
            .runs
            .first()
            .is_some_and(|faster| faster.time + 50 > recording.time)
        {
            self.cut(track.parts.len() / 2, Cut::Order);
            return Progress::Working(self.share());
        }
        self.runs.insert(0, recording);
        if self.runs.len() == SKILLS.len() {
            let runs = std::mem::take(&mut self.runs);
            return Progress::Done(Box::new(Made {
                track,
                course,
                runs,
            }));
        }
        let skill = SKILLS[SKILLS.len() - 1 - self.runs.len()];
        let attempt = Attempt::new(run.clone(), skill);
        self.stage = Stage::Driving(Box::new((track, course, run, attempt)));
        Progress::Working(self.share())
    }

    /// Lays one more figure, whichever fits.
    fn figure(&mut self, site: &mut Site) -> bool {
        let level = usize::from(self.id.level);
        let at = self.parts.last().map_or(0, |part| part.exit().level);
        let mut weights: Vec<f32> = FIGURES
            .iter()
            .enumerate()
            .map(|(i, figure)| {
                if usize::from(figure.level) > level {
                    return 0.0;
                }
                let mut weight = figure.weight[level];
                // What came lately comes less; what this level brings anew comes for sure.
                for (back, &(_, before)) in self.figures.iter().rev().take(6).enumerate() {
                    if before == i {
                        weight *= 0.1 + 0.15 * back as f32;
                    }
                }
                let new = usize::from(figure.level) == level && level > 0;
                if new && !self.figures.iter().any(|&(_, before)| before == i) {
                    weight *= 1.6;
                }
                match figure.id {
                    "climb" if at > 14 => 0.0,
                    "climb" if at < 6 => weight * 2.0,
                    "fall" if at < 8 => 0.0,
                    "fall" if at > 12 => weight * 2.5,
                    _ => weight,
                }
            })
            .collect();
        // Loose road comes in stretches of a few figures.
        let loose = [0.0, 0.12, 0.22, 0.2, 0.16][level];
        self.dirt = if self.dirt {
            self.chance.happens(0.62)
        } else {
            self.chance.happens(loose)
        };
        let gate = self.gate_due();
        loop {
            let sum: f32 = weights.iter().sum();
            if sum <= 0.0 {
                return false;
            }
            let mut draw = self.chance.unit() * sum;
            let mut pick = 0;
            for (i, &weight) in weights.iter().enumerate() {
                if weight > 0.0 {
                    pick = i;
                    draw -= weight;
                    if draw <= 0.0 {
                        break;
                    }
                }
            }
            let mut pieces: Vec<&str> = Vec::new();
            if gate {
                pieces.push("gate");
            }
            for &piece in FIGURES[pick].pieces {
                match piece.strip_prefix('*') {
                    Some(maybe) if self.chance.happens(0.5) => pieces.push(maybe),
                    Some(_) => {}
                    None => pieces.push(piece),
                }
            }
            let left = self.chance.happens(0.5);
            let begin = self.parts.len();
            for left in [left, !left] {
                if self.append(site, &pieces, left, true).is_some() {
                    self.figures.push((begin, pick));
                    return true;
                }
            }
            weights[pick] = 0.0;
        }
    }

    fn gate_due(&self) -> bool {
        let since: f32 = self
            .parts
            .iter()
            .rev()
            .take_while(|part| part.piece().id != "gate")
            .map(|part| part.piece().length)
            .sum();
        since > GATES
    }

    /// Lays `ids` in a row if all of them fit; else none.
    fn append(&mut self, site: &mut Site, ids: &[&str], left: bool, room: bool) -> Option<()> {
        let begin = self.parts.len();
        let mut builder = Builder::new(0);
        builder.next = self.parts.last()?.exit();
        builder.surface = if self.dirt {
            Surface::Dirt
        } else {
            Surface::Tarmac
        };
        builder.rails =
            self.id.level == 0 || self.chance.happens(0.45 - 0.08 * f32::from(self.id.level));
        let mut fits = true;
        for id in ids {
            let id = match (id.strip_suffix('<'), id.strip_suffix('>')) {
                (Some(id), _) => format!("{id}-{}", if left { "l" } else { "r" }),
                (_, Some(id)) => format!("{id}-{}", if left { "r" } else { "l" }),
                _ => (*id).to_owned(),
            };
            let part = builder.push(Piece::number(&id).expect("a piece of the kit"));
            let out = part.exit();
            fits = site.free(&part)
                && (LOWEST..=HIGHEST - 2).contains(&out.level)
                && out.x.abs() <= REACH
                && out.z.abs() <= REACH;
            if !fits {
                break;
            }
            site.fill(&part);
            self.parts.push(part);
        }
        // The road has to go on somewhere: the cells ahead are free.
        if fits && room {
            let ahead = Placed {
                piece: Piece::number("straight-2").expect("a piece of the kit"),
                at: builder.next,
                surface: Surface::Tarmac,
                rails: false,
            };
            fits = site.free(&ahead);
        }
        debug_assert!(PIECES[usize::from(self.parts[begin - 1].piece)].leaves == Join::Flat);
        if fits {
            return Some(());
        }
        for part in self.parts.drain(begin..) {
            site.clear(&part);
        }
        None
    }
}

/// What is filled already.
#[derive(Clone, Debug, Default)]
struct Site(HashMap<(i32, i32), Vec<(i32, i32)>>);

impl Site {
    fn free(&self, part: &Placed) -> bool {
        part.cells().all(|(cell, low, high)| {
            let here = self.0.get(&cell).map_or(&[][..], |levels| levels);
            low >= LOWEST - 1 && here.iter().all(|&(from, to)| low >= to || from >= high)
        })
    }

    fn fill(&mut self, part: &Placed) {
        for (cell, low, high) in part.cells() {
            self.0.entry(cell).or_default().push((low, high));
        }
    }

    fn clear(&mut self, part: &Placed) {
        for (cell, low, high) in part.cells() {
            if let Some(levels) = self.0.get_mut(&cell)
                && let Some(i) = levels.iter().position(|&l| l == (low, high))
            {
                levels.swap_remove(i);
            }
        }
    }
}
