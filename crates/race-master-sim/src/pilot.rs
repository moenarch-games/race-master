//! The pilot: a driver who knows the track. The three of [`SKILLS`] drive at sight, each everywhere as
//! well as anywhere. The pilot has driven the track many times and knows for each part how much it
//! bears, how wide to go and which pad pays. What it found is a [`Plan`], and its run is the fourth
//! time, over gold.
//!
//! [`Search`] finds the plan by driving in the real simulation, always the same tries in the same
//! order, so that everybody finds the same pilot. At last it drives the plan with a hand that
//! trembles: a time that only one exact run comes to is luck, and nobody is asked for it.

use crate::car::Controls;
use crate::driver::{Aim, Driver, Line, SKILLS, Skill};
use crate::replay::{Attempt, Recording};
use crate::run::Run;
use crate::surface::Surface;
use crate::track::{Course, Track};
use std::collections::VecDeque;
use std::sync::Arc;

const GOLD: Skill = SKILLS[SKILLS.len() - 1];
/// A plan's steps: the share of the grip that is none, and that one step is; and of the width.
const LEAST: f32 = 0.40;
const GRIP: f32 = 0.03;
const WIDTH: f32 = 0.1;
const LEAN: f32 = 0.15;
const CLEAR: f32 = 0.1;
/// A hand's steps: of the grip, of the width, to which side it leans (5 is neither), and how much
/// road it wants behind a leap. The most of each.
type Hand = [i8; 4];
const MOST: Hand = [31, 10, 10, 8];
/// The steps that the gold driver's skill comes to.
const AT_SIGHT: Hand = [14, 8, 5, 8];
const AIMS: [Aim; 4] = [Aim::Pass, Aim::Take, Aim::ClipIn, Aim::ClipOut];
/// The digits of a plan's text.
const DIGITS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// What the pilot knows about a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// For each part of the course, how it is driven.
    hands: Vec<Hand>,
    /// What it does about each pad.
    pub aims: Vec<Aim>,
}

impl Plan {
    /// Of the gold driver on this course.
    #[must_use]
    pub fn at_sight(course: &Course) -> Self {
        Self {
            hands: vec![AT_SIGHT; course.parts.len()],
            aims: Line::new(course, &GOLD, 0.0).aims,
        }
    }

    #[must_use]
    pub fn driver(&self, course: &Course) -> Driver {
        let of = |along: f32| {
            let [grip, width, lean, clear] = self.hands[course.find(along).0];
            Skill {
                grip: LEAST + GRIP * f32::from(grip),
                width: WIDTH * f32::from(width),
                lean: LEAN * f32::from(lean - AT_SIGHT[2]),
                clear: CLEAR * f32::from(clear),
                ..GOLD
            }
        };
        Driver {
            line: Line::varied(course, &of, &self.aims, 0.0),
            skill: GOLD,
        }
    }

    /// The plan without one kind of what the pilot knows, to see what that is worth: 0 how much each
    /// part bears, 1 the width and the side, 2 the leaps, 3 the pads.
    #[must_use]
    pub fn without(&self, what: usize, course: &Course) -> Self {
        let mut plan = self.clone();
        for hand in &mut plan.hands {
            match what {
                0 => hand[0] = AT_SIGHT[0],
                1 => (hand[1], hand[2]) = (AT_SIGHT[1], AT_SIGHT[2]),
                2 => hand[3] = AT_SIGHT[3],
                _ => {}
            }
        }
        if what == 3 {
            plan.aims = Self::at_sight(course).aims;
        }
        plan
    }

    /// Four digits for each part, a dot, and one for each pad.
    #[must_use]
    pub fn to_text(&self) -> String {
        let digit = |step: i8| char::from(DIGITS[step.clamp(0, 31) as usize]);
        let hands = self.hands.iter().flatten().map(|&step| digit(step));
        let aims = self
            .aims
            .iter()
            .map(|&aim| digit(AIMS.iter().position(|&a| a == aim).unwrap_or(0) as i8));
        hands.chain(['.']).chain(aims).collect()
    }

    /// Reads what [`Self::to_text`] wrote, if it is for this course.
    #[must_use]
    pub fn from_text(text: &str, course: &Course) -> Option<Self> {
        let (hands, aims) = text.split_once('.')?;
        let digits = |text: &str| {
            let steps = text.bytes().map(|digit| {
                let step = DIGITS.iter().position(|&known| known == digit)?;
                i8::try_from(step).ok()
            });
            steps.collect::<Option<Vec<i8>>>()
        };
        let (hands, aims) = (digits(hands)?, digits(aims)?);
        let fits = hands.len() == 4 * course.parts.len() && aims.len() == course.pads().len();
        let hands = hands.as_chunks::<4>().0.iter();
        let hands = hands.map(|steps| [0, 1, 2, 3].map(|i| steps[i].min(MOST[i])));
        let aim = |&step: &i8| AIMS[step as usize % AIMS.len()];
        fits.then(|| Self {
            hands: hands.collect(),
            aims: aims.iter().map(aim).collect(),
        })
    }
}

/// Something to try: what it changes in the best plan so far.
#[derive(Clone, Copy, Debug)]
enum Try {
    /// Everywhere, or on one surface: so many steps above sight.
    All(Option<Surface>, Hand),
    /// Something else about a pad.
    Pad(usize, Aim),
    /// So many steps more on a part and what leads to it.
    Part(usize, Hand),
}

/// A plan and what came of it.
#[derive(Clone, Debug)]
struct Found {
    plan: Plan,
    run: Recording,
    /// Ticks when each part was come to, and the run there: what changes a part is tried from
    /// shortly before it.
    at: Vec<u32>,
    stops: Vec<Run>,
}

/// One drive that is under way.
#[derive(Clone, Debug)]
struct Drive {
    plan: Plan,
    attempt: Attempt,
    at: Vec<u32>,
    stops: Vec<Run>,
    /// At this part it has to be ahead of the best.
    judged: usize,
    /// It began at the start line. Any other only shows whether it is worth a whole drive.
    whole: bool,
    /// Which trembling hand drives, if one does.
    hand: Option<u32>,
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Search {
    track: Track,
    fresh: Run,
    tries: VecDeque<Try>,
    count: usize,
    /// The best and those before it, the last the fastest.
    found: Vec<Found>,
    drive: Option<Box<Drive>>,
    /// What looked good from halfway, to be driven from the start.
    again: Option<Plan>,
    /// The best time of somebody who is braver everywhere alike.
    pub alike: Option<u32>,
    /// Trembling hands that came through with the last of `found`.
    proved: u32,
    /// Gold here, in ticks.
    gold: u32,
    done: bool,
    /// Ticks driven for it.
    pub work: usize,
}

/// So many parts before what it changes a try begins, and so many behind it it is judged.
const BEFORE: usize = 4;
const BEHIND: usize = 4;
/// So many hands have to come through, and so much under gold each (ticks).
const HANDS: u32 = 3;
const UNDER: u32 = 20;
/// How far a trembling hand is off at most (of 127), and how long it stays there (ticks).
const TREMBLE: u32 = 8;
const HOLD: u32 = 12;

impl Search {
    /// `fresh` is a new run on `track`, `gold` the gold driver's time.
    #[must_use]
    pub fn new(track: Track, fresh: Run, gold: u32) -> Self {
        let course = Arc::clone(&fresh.course);
        let mut tries = VecDeque::new();
        for width in [0, 1, 2] {
            for grip in [0, 2, 4, 6, 8] {
                tries.push_back(Try::All(None, [grip, width, 0, 0]));
            }
        }
        for surface in [Surface::Dirt, Surface::Ice] {
            if course.parts.iter().any(|part| part.surface == surface) {
                for grip in [8, 12, 16] {
                    tries.push_back(Try::All(Some(surface), [grip, 2, 0, 0]));
                }
            }
        }
        // Where nothing has to be done, one hand is as good as the other.
        let busy = |part: usize| {
            let here = &course.parts[part];
            let id = here.piece().id.as_str();
            let idle = [
                "start", "straight", "gate", "boost", "finish", "climb", "fall", "rise", "sink",
            ];
            !idle.iter().any(|name| id.starts_with(name)) || here.surface != Surface::Tarmac
        };
        for step in [4, 2] {
            for pad in 0..course.pads().len() {
                tries.extend(AIMS.map(|aim| Try::Pad(pad, aim)));
            }
            for part in (0..course.parts.len()).filter(|&part| busy(part)) {
                for change in [
                    [step, 0, 0, 0],
                    [-step, 0, 0, 0],
                    [0, 2, 0, 0],
                    [0, -3, 0, 0],
                    [0, 0, step / 2, 0],
                    [0, 0, -step / 2, 0],
                ] {
                    tries.push_back(Try::Part(part, change));
                }
                let id = course.parts[part].piece().id.as_str();
                if ["jump", "drop", "hump"]
                    .iter()
                    .any(|name| id.starts_with(name))
                {
                    tries.push_back(Try::Part(part, [0, 0, 0, -step]));
                }
            }
        }
        Self {
            track,
            fresh,
            count: tries.len(),
            tries,
            found: Vec::new(),
            drive: None,
            again: None,
            alike: None,
            proved: 0,
            gold,
            done: false,
            work: 0,
        }
    }

    /// Of a track whose pilot is known: its plan is driven once more, and nothing else is tried.
    #[must_use]
    pub fn known(track: Track, fresh: Run, plan: Plan) -> Self {
        let attempt = Attempt::with(fresh.clone(), plan.driver(&fresh.course));
        Self {
            drive: Some(Box::new(Drive {
                plan,
                attempt,
                at: Vec::new(),
                stops: Vec::new(),
                judged: usize::MAX,
                whole: true,
                hand: None,
            })),
            tries: VecDeque::new(),
            proved: HANDS,
            ..Self::new(track, fresh, u32::MAX)
        }
    }

    /// How far it is, 0 to 1.
    #[must_use]
    pub fn share(&self) -> f32 {
        1.0 - self.tries.len() as f32 / self.count as f32
    }

    #[must_use]
    pub fn done(&self) -> bool {
        self.done
    }

    /// The pilot's plan and run, once it is done and there is one.
    #[must_use]
    pub fn pilot(&self) -> Option<(&Plan, &Recording)> {
        let found = self.found.last().filter(|_| self.done)?;
        Some((&found.plan, &found.run))
    }

    /// What to drive next.
    fn next(&mut self) -> Option<Drive> {
        let course = Arc::clone(&self.fresh.course);
        let drive = |plan: Plan, hand| Drive {
            attempt: Attempt::with(self.fresh.clone(), plan.driver(&course)),
            plan,
            at: Vec::new(),
            stops: Vec::new(),
            judged: usize::MAX,
            whole: true,
            hand,
        };
        if let Some(plan) = self.again.take() {
            return Some(drive(plan, None));
        }
        let sight = || Plan::at_sight(&course);
        while let Some(next) = self.tries.pop_front() {
            let best = self.found.last().map(|found| &found.plan);
            let mut plan = best.cloned().unwrap_or_else(sight);
            let before = best.map(|_| plan.clone());
            let steps =
                |from: Hand, by: Hand| [0, 1, 2, 3].map(|i| (from[i] + by[i]).clamp(0, MOST[i]));
            let part = match next {
                Try::All(surface, by) => {
                    for (hand, part) in plan.hands.iter_mut().zip(&course.parts) {
                        if surface.is_none_or(|surface| surface == part.surface) {
                            *hand = steps(AT_SIGHT, by);
                        }
                    }
                    None
                }
                Try::Pad(pad, aim) => {
                    plan.aims[pad] = aim;
                    Some(course.find(course.pads()[pad].0.to).0)
                }
                Try::Part(part, by) => {
                    // What leads to a part belongs to it.
                    for hand in &mut plan.hands[part.saturating_sub(1)..=part] {
                        *hand = steps(*hand, by);
                    }
                    Some(part)
                }
            };
            if !matches!(next, Try::All(None, _)) && self.alike.is_none() {
                self.alike = self.found.last().map(|found| found.run.time);
            }
            if before.as_ref() == Some(&plan) {
                continue;
            }
            let (Some(part), Some(best)) = (part, self.found.last()) else {
                return Some(drive(plan, None));
            };
            // From where the car may have to brake otherwise than before.
            let from = part.saturating_sub(BEFORE);
            let mut half = drive(plan, None);
            half.attempt.run = best.stops[from].clone();
            half.attempt.controls = best.run.controls[..best.at[from] as usize].to_vec();
            half.at = best.at[..from].to_vec();
            (half.judged, half.whole) = (part + BEHIND, false);
            return Some(half);
        }
        while let Some(found) = self.found.last() {
            if self.proved == HANDS {
                break;
            }
            if found.run.time + UNDER <= self.gold {
                return Some(drive(found.plan.clone(), Some(self.proved)));
            }
            self.found.pop();
        }
        self.done = true;
        None
    }

    /// Drives `ticks` more; whether it is done.
    pub fn step(&mut self, ticks: usize) -> bool {
        for _ in 0..ticks {
            if self.done {
                return true;
            }
            let Some(mut drive) = self.drive.take().or_else(|| self.next().map(Box::new)) else {
                return true;
            };
            self.work += 1;
            match drive.tick(self.found.last()) {
                None => self.drive = Some(drive),
                Some(good) => self.judge(*drive, good),
            }
        }
        self.done
    }

    fn judge(&mut self, drive: Drive, good: bool) {
        if drive.hand.is_some() {
            let time = drive.attempt.run.finished.filter(|_| good);
            if time.is_some_and(|time| time + UNDER <= self.gold) {
                self.proved += 1;
            } else {
                self.found.pop();
                self.proved = 0;
            }
            return;
        }
        if !drive.whole {
            self.again = good.then_some(drive.plan);
            return;
        }
        let Drive {
            plan,
            attempt,
            at,
            stops,
            ..
        } = drive;
        let run = Recording::of(&attempt.run, &self.track, attempt.controls);
        let best = self.found.last().map_or(u32::MAX, |found| found.run.time);
        if let Some(run) = run.filter(|run| good && run.time < best) {
            // Only the best is gone on from.
            if let Some(before) = self.found.last_mut() {
                before.stops = Vec::new();
            }
            self.found.push(Found {
                plan,
                run,
                at,
                stops,
            });
        }
    }

    /// Drives to the end of it.
    #[must_use]
    pub fn finish(mut self) -> Self {
        while !self.step(10_000) {}
        self
    }
}

impl Drive {
    /// One tick; once it is over, whether it came to the finish.
    fn tick(&mut self, best: Option<&Found>) -> Option<bool> {
        if let Some(hand) = self.hand {
            return self.tremble(hand);
        }
        self.stop(best)
            .or_else(|| Some(self.attempt.tick()?.is_ok()))
    }

    /// Takes down where a part begins; the verdict, if it falls there.
    fn stop(&mut self, best: Option<&Found>) -> Option<bool> {
        let run = &self.attempt.run;
        let part = self.at.len();
        let begins = run.course.begins.get(part)?;
        if run.farthest() < *begins {
            return None;
        }
        self.at.push(run.ticks());
        if self.whole {
            self.stops.push(run.clone());
        }
        // Even there it may still be ahead by its speed.
        let ahead = best.is_none_or(|best| self.at[part] <= best.at[part] + 1);
        (part == self.judged && !self.whole).then_some(ahead)
    }

    fn tremble(&mut self, hand: u32) -> Option<bool> {
        let attempt = &mut self.attempt;
        let tick = attempt.run.ticks_driven();
        // Any number that jumps about will do, as long as it is the same everywhere.
        let mut dice =
            (tick / HOLD + 1).wrapping_mul(2_654_435_761) ^ hand.wrapping_mul(0x9e37_79b9);
        dice ^= dice >> 15;
        dice = dice.wrapping_mul(0x85eb_ca6b);
        dice ^= dice >> 13;
        let off = (dice % (2 * TREMBLE + 1)) as i32 - TREMBLE as i32;
        attempt
            .tick_with(|controls: &mut Controls| {
                let steer = i32::from(controls.steer) + off;
                controls.steer = steer.clamp(-127, 127) as i8;
            })
            .map(|result| result.is_ok())
    }
}
