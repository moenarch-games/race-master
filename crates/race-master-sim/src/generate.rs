//! Tracks from a seed.
//!
//! The generator lays figures (a sweep of bends, a climb, a loop with its run-up, a jump) one after
//! the other on the grid, never through each other. Then the machine driver drives what it made, in
//! the real simulation, as every one of its three skills. Where a driver falls or is too slow, the
//! track is cut back to before that place and grows on in another way. So is one on which the fastest
//! driver gains nothing by leaving its way for a pad. Only a track that all three have finished is
//! given out, together with their runs: the ghosts and the medal times.
//!
//! It works in small steps, so that a client can let it work beside the picture.

use crate::driver::{Driver, Line, SKILLS, Skill};
use crate::hash::Chance;
use crate::piece::{Join, PIECES, Piece};
use crate::replay::{Attempt, Recording, Trouble};
use crate::run::Run;
use crate::surface::Surface;
use crate::track::{
    Builder, Course, FARTHEST, HIGHEST, LOWEST, MOST_PIECES, Placed, Side, Site, Track,
};
use std::sync::Arc;

/// Raised by every change that makes another track of the same seed.
pub const GENERATOR: u16 = 3;
/// From gentle bends to everything at once.
pub const LEVELS: u8 = 5;
/// After this many cuts the seed begins anew from the start line, and after this many beginnings it
/// is given up. A beginning in which the track grew into a corner says nothing about the next, so
/// the second number is only there that nobody ever waits for ever.
const PATIENCE: usize = 40;
const BEGINNINGS: u32 = 40;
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
    /// It lacks what its level is about, or nothing on it rewards the fastest driver for being
    /// braver than the others.
    Tame,
}

/// How often what was cut, for the sweep's report.
pub type Cuts = Vec<(Cut, String)>;

/// A figure: what it is called, from which level on it comes, how often, and its pieces. `*` before
/// a piece leaves it out half of the time, `=` makes it of ice; `<` stands for the side the figure
/// turns to, `>` for the other and `?` for either. A `boost` with a side has its pad there.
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
    // A pad beside the way, nothing else to do.
    figure(
        "offer",
        0,
        [2.0, 1.5, 1.0, 1.0, 0.6],
        &["straight", "boost?", "straight-2"],
    ),
    // A pad where the bend does not lead by itself: whoever wants it turns in later.
    figure(
        "late",
        0,
        [2.5, 2.0, 1.5, 1.5, 1.5],
        &["bend-3<", "boost<", "straight-2"],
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
    // A pad that throws the car at a bend.
    figure(
        "early",
        1,
        [0.0, 2.0, 1.5, 1.5, 1.5],
        &["straight", "boost?", "straight", "bend-3<"],
    ),
    // Two pads on either side: the first makes the second harder.
    figure(
        "slalom",
        2,
        [0.0, 0.0, 2.0, 1.5, 1.5],
        &["boost<", "straight", "boost>", "straight-2"],
    ),
    // Come down where the pad is.
    figure(
        "landing",
        2,
        [0.0, 0.0, 2.0, 1.5, 1.5],
        &["straight-2", "jump-1", "boost?", "straight"],
    ),
    // A leap that ends in a bend: the pad before it makes it longer.
    figure(
        "leap",
        3,
        [0.0, 0.0, 0.0, 2.0, 2.0],
        &["straight", "boost?", "jump-1", "bend-4<"],
    ),
    // Over the edge and into a bend: come down soon, or there is no road left to brake on.
    figure(
        "short leap",
        2,
        [0.0, 0.0, 2.0, 2.0, 1.5],
        &["straight-2", "jump-1", "bend-2<", "straight"],
    ),
    // The road rises to meet the nose, or falls away under it.
    figure(
        "uphill leap",
        3,
        [0.0, 0.0, 0.0, 1.5, 1.5],
        &["straight-2", "jump-1", "climb-in", "climb-out"],
    ),
    figure(
        "downhill leap",
        3,
        [0.0, 0.0, 0.0, 2.0, 1.5],
        &[
            "boost",
            "straight-2",
            "jump-1",
            "fall-in",
            "fall",
            "fall-out",
        ],
    ),
    // Ice where one would brake, and ice where one has to turn.
    figure(
        "slide",
        2,
        [0.0, 0.0, 2.5, 2.0, 1.5],
        &["straight-2", "=straight-2", "bend-2<", "straight"],
    ),
    figure(
        "ice bend",
        2,
        [0.0, 0.0, 2.5, 2.0, 1.5],
        &["straight-2", "=bend-4<", "straight"],
    ),
    figure(
        "ice bank",
        3,
        [0.0, 0.0, 0.0, 2.0, 2.0],
        &["straight", "=bank-3<", "*=ess<", "straight"],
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
        [0.0, 0.0, 0.0, 0.0, 3.0],
        &["straight", "boost", "straight-2", "loop<", "straight"],
    ),
    // Out of a loop to a pad beside the way.
    figure(
        "loop and pad",
        4,
        [0.0, 0.0, 0.0, 0.0, 1.5],
        &["boost", "straight-2", "loop<", "boost?", "straight"],
    ),
    // The speed that the loop wants is too much for what follows it, or just enough.
    figure(
        "loop to bend",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["boost", "straight-2", "loop<", "bend-2<", "straight"],
    ),
    figure(
        "loop to leap",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["boost", "straight-2", "loop<", "jump-1", "straight"],
    ),
    // One pad for two loops.
    figure(
        "two loops",
        4,
        [0.0, 0.0, 0.0, 0.0, 1.5],
        &[
            "boost",
            "straight-2",
            "loop<",
            "straight",
            "loop>",
            "straight",
        ],
    ),
    // A leap that ends on ice.
    figure(
        "ice leap",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["straight", "jump-1", "=bend-4<", "straight"],
    ),
    figure(
        "loop to wall",
        4,
        [0.0, 0.0, 0.0, 0.0, 1.5],
        &["boost", "straight-2", "loop<", "wall-bend<", "straight"],
    ),
];

/// Figures of the pieces that came after the generator had settled. A seed's track never has them, or
/// it would be another one; the stretches that go on with somebody's own road do ([`Stretch`]).
const NEW_FIGURES: &[Figure] = &[
    figure(
        "rise",
        0,
        [1.5, 1.0, 1.0, 1.0, 1.0],
        &["rise", "*rise", "*straight"],
    ),
    figure(
        "sink",
        0,
        [1.5, 1.0, 1.0, 1.0, 1.0],
        &["sink", "*sink", "*straight"],
    ),
    figure(
        "climbing sweep",
        0,
        [2.0, 2.0, 1.5, 1.5, 1.5],
        &["bend-up-3<", "*bend-up-3<", "*straight"],
    ),
    figure(
        "falling sweep",
        0,
        [2.0, 2.0, 1.5, 1.5, 1.5],
        &["bend-down-3<", "*bend-down-3<", "*straight"],
    ),
    figure(
        "climbing bend",
        1,
        [0.0, 2.0, 1.5, 1.5, 1.5],
        &["bend-up-2<", "*bend-down-2>", "straight"],
    ),
    figure(
        "falling bend",
        1,
        [0.0, 2.0, 1.5, 1.5, 1.5],
        &["bend-down-2<", "*bend-up-2>", "straight"],
    ),
    figure(
        "leap up",
        2,
        [0.0, 0.0, 2.0, 2.0, 2.0],
        &["straight-2", "jump-up", "straight"],
    ),
    figure(
        "wall to wall",
        3,
        [0.0, 0.0, 0.0, 2.5, 2.0],
        &["straight", "*boost", "wall-over<", "straight"],
    ),
    figure(
        "roll",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["boost", "straight-2", "roll<", "straight-2"],
    ),
    figure(
        "half loop up",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["boost", "straight-2", "half-loop-up<", "straight-2"],
    ),
    figure(
        "half loop down",
        4,
        [0.0, 0.0, 0.0, 0.0, 2.0],
        &["straight-2", "half-loop-down<", "straight-2"],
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

/// The figure of this number, the new ones behind the others.
fn known(number: usize) -> &'static Figure {
    let new = number.checked_sub(FIGURES.len());
    new.map_or_else(|| &FIGURES[number], |new| &NEW_FIGURES[new])
}

/// How long a track of each level is at least and at most (metres), and the metres from one
/// checkpoint to the next. A higher level asks for more, it does not only last longer.
const LENGTHS: [[f32; 2]; LEVELS as usize] = [
    [1300.0, 1700.0],
    [1400.0, 1800.0],
    [1500.0, 1950.0],
    [1650.0, 2150.0],
    [1800.0, 2350.0],
];
/// The seconds that the fastest driver has to win at least by going for pads that the others leave, as
/// it plans. Then it has to win some of them when both ways are driven ([`PROVED`], in ticks).
const BRAVERY: [f32; LEVELS as usize] = [0.2, 0.3, 0.4, 0.5, 0.6];
const GATES: f32 = 380.0;
const PROVED: u32 = 15;
/// How often a short straight that no pad is near gets one at its side.
const OFFERS: [f32; LEVELS as usize] = [0.3, 0.35, 0.45, 0.5, 0.6];
/// How many different figures that its level brings a track has at least.
const NEW: usize = 2;
/// The finish and the straight before it.
const RUN_OUT: f32 = 260.0;
/// A track stays within this many half cells of its start.
const REACH: i32 = 36;

/// The fastest driver if it left its way for nothing.
const MEEK: Skill = Skill {
    brave: false,
    ..SKILLS[SKILLS.len() - 1]
};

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
    /// How far from the middle of the grid it may go, in half cells.
    reach: i32,
    /// Whether it lays [`NEW_FIGURES`] too.
    wide: bool,
    stage: Stage,
    runs: Vec<Recording>,
    /// Whether the fastest driver has shown that it is slower without its bravery.
    proved: bool,
    /// How often it began, and the cuts there were before.
    beginning: u32,
    before: usize,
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
    /// Nothing came of this seed, however often it began. No seed is known that does this.
    GaveUp,
}

impl Generator {
    #[must_use]
    pub fn new(id: TrackId) -> Self {
        Self::beginning(id, 0)
    }

    fn beginning(id: TrackId, beginning: u32) -> Self {
        let level = id.level.min(LEVELS - 1);
        let label = 0x7261_636b
            ^ u64::from(level) << 32
            ^ u64::from(GENERATOR) << 40
            ^ u64::from(beginning) << 56;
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
            reach: REACH,
            wide: false,
            stage: Stage::Laying,
            runs: Vec::new(),
            proved: false,
            beginning,
            before: 0,
            cuts: Vec::new(),
        }
    }

    /// The same with [`NEW_FIGURES`], to see what they would make of a seed's track. The game never asks
    /// for it.
    #[must_use]
    pub fn wide(id: TrackId) -> Self {
        Self {
            wide: true,
            ..Self::new(id)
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
        if self.cuts.len() - self.before > PATIENCE {
            if self.beginning + 1 == BEGINNINGS {
                return Progress::GaveUp;
            }
            let cuts = std::mem::take(&mut self.cuts);
            *self = Self {
                before: cuts.len(),
                cuts,
                wide: self.wide,
                ..Self::beginning(self.id, self.beginning + 1)
            };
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
        let back =
            1 + usize::from(self.chance.happens(0.35)) + (self.cuts.len() - self.before) / 12;
        self.shorten(from.saturating_sub(back));
        self.stage = Stage::Laying;
        self.runs.clear();
        self.proved = false;
    }

    fn shorten(&mut self, figures: usize) {
        if let Some(&(begin, _)) = self.figures.get(figures) {
            self.parts.truncate(begin);
            self.figures.truncate(figures);
        }
    }

    fn site(&self) -> Site {
        let mut site = Site::default();
        for part in &self.parts {
            site.fill(part, 0);
        }
        site
    }

    fn lay(&mut self) {
        let mut length: f32 = self.parts.iter().map(|p| p.piece().length).sum();
        let mut site = self.site();
        while length < self.length - RUN_OUT {
            if !self.figure(&mut site) {
                self.cut(self.parts.len() - 1, Cut::NoRoom);
                return;
            }
            length = self.parts.iter().map(|p| p.piece().length).sum();
        }
        if self.new_figures() < NEW {
            self.cut(self.parts.len() * 2 / 3, Cut::Tame);
            return;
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
            ..Track::default()
        };
        self.parts.truncate(self.parts.len() - 2);
        let course = match track.check() {
            Ok(course) => Arc::new(course),
            Err(faults) => unreachable!("the generator laid a bad track: {faults:?}"),
        };
        // The plans of all drivers first: they cost next to nothing.
        for skill in SKILLS[..SKILLS.len() - 1].iter().chain([&MEEK]) {
            let line = Line::new(&course, skill, 0.0);
            if let Some(along) = line.too_slow() {
                self.cut(course.find(along).0, Cut::TooSlow);
                return;
            }
        }
        let meek = Line::new(&course, &MEEK, 0.0).time();
        let driver = Driver::new(&course, SKILLS[SKILLS.len() - 1]);
        if meek - driver.line.time() < BRAVERY[usize::from(self.id.level)] {
            self.cut(self.parts.len() / 2, Cut::Tame);
            return;
        }
        let run = Run::new(Arc::clone(&course));
        // The fastest first: it is the likeliest to fall.
        let attempt = Attempt::with(run.clone(), driver);
        self.stage = Stage::Driving(Box::new((track, course, run, attempt)));
    }

    fn judge(
        &mut self,
        driving: (Track, Arc<Course>, Run, Attempt),
        result: Result<(), Trouble>,
    ) -> Progress {
        let (track, course, run, attempt) = driving;
        if !self.proved && !self.runs.is_empty() {
            // The fastest without its bravery: if that falls, it needs it all the more.
            let gold = self.runs[0].time;
            let meek = attempt.run.finished;
            if meek.is_some_and(|meek| meek < gold + PROVED) {
                self.cut(track.parts.len() / 2, Cut::Tame);
                return Progress::Working(self.share());
            }
            self.proved = true;
            self.send((track, course, run), SKILLS[SKILLS.len() - 2]);
            return Progress::Working(self.share());
        }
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
        let next = if self.proved {
            SKILLS[SKILLS.len() - 1 - self.runs.len()]
        } else {
            MEEK
        };
        self.send((track, course, run), next);
        Progress::Working(self.share())
    }

    /// Has somebody drive the track next.
    fn send(&mut self, (track, course, run): (Track, Arc<Course>, Run), skill: Skill) {
        let attempt = Attempt::new(run.clone(), skill);
        self.stage = Stage::Driving(Box::new((track, course, run, attempt)));
    }

    /// Lays one more figure, whichever fits.
    fn figure(&mut self, site: &mut Site) -> bool {
        let level = usize::from(self.id.level);
        let at = self.parts.last().map_or(0, |part| part.exit().level);
        // Half of the road is laid, and it has little yet of what its level is about.
        let laid: f32 = self.parts.iter().map(|part| part.piece().length).sum();
        let hurry = laid > self.length * 0.45 && self.new_figures() < NEW;
        let more = if self.wide { NEW_FIGURES } else { &[] };
        let mut weights: Vec<f32> = FIGURES
            .iter()
            .chain(more)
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
                    weight *= if hurry { 6.0 } else { 1.6 };
                }
                match figure.id {
                    "climb" | "uphill leap" | "climbing sweep" | "rise" | "leap up" if at > 14 => {
                        0.0
                    }
                    "climb" if at < 6 => weight * 2.0,
                    "fall" | "downhill leap" | "falling sweep" | "sink" if at < 8 => 0.0,
                    "half loop up" if at > 10 => 0.0,
                    "half loop down" if at < 10 => 0.0,
                    "fall" if at > 12 => weight * 2.5,
                    _ => weight,
                }
            })
            .collect();
        // Loose road comes in stretches of a few figures.
        let loose = [0.0, 0.12, 0.17, 0.16, 0.16][level];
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
            // A short straight may as well have a pad at its side.
            let calm = self.parts.iter().rev().take(4);
            let mut calm = calm.clone().all(|part| part.piece().pads.is_empty())
                && !known(pick).pieces.iter().any(|id| id.contains("boost"));
            for &piece in known(pick).pieces {
                let piece = match piece.strip_prefix('*') {
                    Some(_) if self.chance.happens(0.5) => continue,
                    Some(maybe) => maybe,
                    None => piece,
                };
                let offers = calm && piece == "straight" && self.chance.happens(OFFERS[level]);
                calm &= !offers;
                pieces.push(match if offers { "boost?" } else { piece } {
                    "boost?" if self.chance.happens(0.5) => "boost<",
                    "boost?" => "boost>",
                    piece => piece,
                });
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

    /// How many different figures it has that are new on its level.
    fn new_figures(&self) -> usize {
        let new = |i: usize| known(i).level == self.id.level;
        let mut laid: Vec<usize> = self.figures.iter().map(|&(_, i)| i).collect();
        laid.sort_unstable();
        laid.dedup();
        laid.into_iter().filter(|&i| new(i)).count()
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
        let ground = if self.dirt {
            Surface::Dirt
        } else {
            Surface::Tarmac
        };
        builder.rails =
            self.id.level == 0 || self.chance.happens(0.45 - 0.08 * f32::from(self.id.level));
        let mut fits = true;
        for id in ids {
            let (id, ice) = id.strip_prefix('=').map_or((*id, false), |id| (id, true));
            builder.surface = if ice { Surface::Ice } else { ground };
            let (id, to_left) = match (id.strip_suffix('<'), id.strip_suffix('>')) {
                (Some(id), _) => (id, Some(left)),
                (_, Some(id)) => (id, Some(!left)),
                _ => (id, None),
            };
            builder.pad = match to_left {
                Some(true) => Side::Left,
                Some(false) => Side::Right,
                None => Side::Middle,
            };
            let id = match to_left {
                Some(to_left) if id != "boost" => {
                    format!("{id}-{}", if to_left { "l" } else { "r" })
                }
                _ => id.to_owned(),
            };
            let part = builder.push(Piece::number(&id).expect("a piece of the kit"));
            let out = part.exit();
            fits = free(site, &part)
                && (LOWEST..=HIGHEST - 2).contains(&out.level)
                && out.x.abs() <= self.reach
                && out.z.abs() <= self.reach;
            if !fits {
                break;
            }
            site.fill(&part, 0);
            self.parts.push(part);
        }
        // The road has to go on somewhere: the cells ahead are free.
        if fits && room {
            let ahead = Placed {
                piece: Piece::number("straight-2").expect("a piece of the kit"),
                at: builder.next,
                surface: Surface::Tarmac,
                rails: false,
                pad: Side::Middle,
            };
            fits = free(site, &ahead);
        }
        debug_assert!(PIECES[usize::from(self.parts[begin - 1].piece)].leaves == Join::Flat);
        if fits {
            return Some(());
        }
        for part in self.parts.drain(begin..) {
            site.clear(&part, 0);
        }
        None
    }
}

/// Lays another stretch at the open end of a track somebody builds, out of the same figures, and has
/// the machine drivers try it: they come to it as fast as they would, and have to get over it. What
/// lies before it is the builder's, and is not judged.
#[derive(Clone, Debug)]
pub struct Stretch {
    generator: Generator,
    /// The road that leads to it, and how many parts were there before.
    way: Vec<Placed>,
    before: usize,
    tries: u32,
    /// Which driver is on it.
    driving: Option<Box<(usize, Attempt)>>,
}

/// Metres of a stretch, at least.
const STRETCH: f32 = 260.0;
const TRIES: u32 = 24;

impl Stretch {
    /// At the way out of the part `end` of `track`; `id` says which and how hard.
    #[must_use]
    pub fn new(track: &Track, end: usize, id: TrackId) -> Self {
        let way = track.up_to(end);
        let others = (0..track.parts.len()).filter(|i| !way.contains(i));
        let mut generator = Generator::wide(id);
        generator.parts = others
            .chain(way.iter().copied())
            .map(|i| track.parts[i])
            .collect();
        generator.reach = FARTHEST - 24;
        generator.dirt = track.parts[end].surface == Surface::Dirt;
        Self {
            before: generator.parts.len(),
            generator,
            way: way.iter().map(|&i| track.parts[i]).collect(),
            tries: 0,
            driving: None,
        }
    }

    /// A few milliseconds of the work: nothing yet, or the new parts, or that there is no room.
    pub fn step(&mut self) -> Option<Option<Vec<Placed>>> {
        let Some(mut driving) = self.driving.take() else {
            self.tries += 1;
            if self.tries > TRIES || self.before + 16 > MOST_PIECES {
                return Some(None);
            }
            if self.lay() {
                self.drive(SKILLS.len() - 1);
            }
            return None;
        };
        for _ in 0..SLICE {
            match driving.1.tick() {
                None => {}
                Some(Err(_)) => return None,
                Some(Ok(())) if driving.0 == 0 => {
                    return Some(Some(self.generator.parts[self.before..].to_vec()));
                }
                Some(Ok(())) => {
                    self.drive(driving.0 - 1);
                    return None;
                }
            }
        }
        self.driving = Some(driving);
        None
    }

    fn lay(&mut self) -> bool {
        let generator = &mut self.generator;
        generator.parts.truncate(self.before);
        generator.figures.clear();
        if generator.parts[self.before - 1].piece().leaves != Join::Flat {
            return false;
        }
        let mut site = generator.site();
        let mut length = 0.0;
        while length < STRETCH {
            if !generator.figure(&mut site) {
                return false;
            }
            let new = &generator.parts[self.before..];
            length = new.iter().map(|part| part.piece().length).sum();
        }
        true
    }

    /// Sends a driver over it.
    fn drive(&mut self, skill: usize) {
        let mut builder = Builder::new(0);
        builder.track.parts.clone_from(&self.way);
        let new = &self.generator.parts[self.before..];
        builder.track.parts.extend(new);
        builder.next = new[new.len() - 1].exit();
        let course = builder.with("straight-2").with("finish").track.way();
        let course = Arc::new(course.expect("it ends with the finish"));
        let begins = course.begins[self.way.len()];
        let line = Line::new(&course, &SKILLS[skill], 0.0);
        let speed = line.expected(begins);
        if line.too_slow().is_some_and(|along| along >= begins) {
            return;
        }
        let run = Run::from(course, begins, speed);
        let attempt = Attempt::new(run, SKILLS[skill]);
        self.driving = Some(Box::new((skill, attempt)));
    }
}

/// Whether `part` has its place to itself, clear of the sea.
fn free(site: &Site, part: &Placed) -> bool {
    part.cells().all(|(_, low, _)| low >= LOWEST - 1) && site.against(part).next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_goes_on_where_the_road_ends() {
        let track = Builder::new(6)
            .with("start")
            .with("straight-2")
            .with("bend-3-r")
            .track;
        for level in [0, 4] {
            let mut stretch = Stretch::new(&track, 2, TrackId { seed: 5, level });
            let new = loop {
                if let Some(new) = stretch.step() {
                    break new.expect("there is room on an empty sea");
                }
            };
            assert_eq!(new[0].at, track.parts[2].exit());
            let mut whole = track.clone();
            whole.parts.extend(new);
            // Only the finish is missing.
            let last = whole.parts.len() - 1;
            let faults = whole.check().unwrap_err();
            assert_eq!(faults, [crate::track::Fault::OpenEnd(last)]);
        }
    }
}
