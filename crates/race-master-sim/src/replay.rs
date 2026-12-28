//! Stored runs. A [`Recording`] is what a player or the machine driver did, tick by tick, on a
//! track; driven again it is the same run, and so a ghost.
//!
//! That holds only for the game that made it. [`RULES`] and the pieces' own fingerprint name the
//! game a recording is for; another's is refused, and so is one that does not come to the finish at
//! its own tick.

use crate::car::Controls;
use crate::driver::{Driver, Skill};
use crate::hash::Hasher;
use crate::piece;
use crate::run::{Event, Run};
use crate::track::Track;
use crate::{TICK, TICKS};

/// Raised by every change to how the car drives or a run is judged: the car's numbers, the tyres,
/// the step, physics-engine's revision. `tests/replays.rs` fails when that was forgotten.
pub const RULES: u16 = 3;

const MAGIC: [u8; 4] = *b"RMRN";
/// A run is given up after this long (ticks): ten minutes.
pub const LONGEST: usize = 10 * 60 * TICKS as usize;

/// Why a stored run is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a recording, or a damaged one.
    Damaged,
    /// Of another version of the game.
    OtherVersion,
    /// Of another track.
    OtherTrack,
}

/// See the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    /// The track's [`Track::fingerprint`].
    pub track: u64,
    /// From the tick in which the clock started.
    pub controls: Vec<Controls>,
    /// In ticks.
    pub time: u32,
    pub splits: Vec<u32>,
}

/// A time as it is shown: minutes, seconds and hundredths, which is every tick.
#[must_use]
pub fn clock(ticks: u32) -> String {
    let (minutes, rest) = (ticks / (60 * TICKS), ticks % (60 * TICKS));
    format!("{minutes}:{:02}.{:02}", rest / TICKS, rest % TICKS)
}

impl Recording {
    /// The recording of a `run` on `track` that was driven by `controls` from the start to the
    /// finish.
    #[must_use]
    pub fn of(run: &Run, track: &Track, controls: Vec<Controls>) -> Option<Self> {
        run.whole().then_some(())?;
        Some(Self {
            track: track.fingerprint(),
            controls,
            time: run.finished?,
            splits: run.splits.clone(),
        })
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(RULES.to_le_bytes());
        bytes.extend(piece::fingerprint().to_le_bytes());
        bytes.extend(self.track.to_le_bytes());
        bytes.extend(self.time.to_le_bytes());
        bytes.push(self.splits.len() as u8);
        for split in &self.splits {
            bytes.extend(split.to_le_bytes());
        }
        // Runs of the same controls: a held key is one entry.
        let mut i = 0;
        while i < self.controls.len() {
            let now = self.controls[i];
            let same = self.controls[i..].iter().take(255);
            let same = same.take_while(|&&c| c == now).count();
            let count = same as u8;
            // Most throttles and brakes are nothing or all, and need no bytes of their own.
            let flag = |value: u8, at: u8| match value {
                0 => 0,
                255 => 1 << at,
                _ => 2 << at,
            };
            let flags = flag(now.throttle, 0) | flag(now.brake, 2) | u8::from(now.respawn) << 4;
            bytes.extend([count, flags, now.steer as u8]);
            for value in [now.throttle, now.brake] {
                if !matches!(value, 0 | 255) {
                    bytes.push(value);
                }
            }
            i += same;
        }
        bytes.extend(checksum(&bytes).to_le_bytes());
        bytes
    }

    /// Reads what [`Self::to_bytes`] wrote.
    ///
    /// # Errors
    ///
    /// Why it cannot be driven here.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Refusal> {
        let end = bytes.len().checked_sub(8).ok_or(Refusal::Damaged)?;
        let mut reader = Reader(&bytes[..end]);
        if reader.take::<4>()? != MAGIC {
            return Err(Refusal::Damaged);
        }
        // The version first: a later one may be laid out differently from here on.
        let rules = u16::from_le_bytes(reader.take()?);
        let pieces = u32::from_le_bytes(reader.take()?);
        if (rules, pieces) != (RULES, piece::fingerprint()) {
            return Err(Refusal::OtherVersion);
        }
        if bytes[end..] != checksum(&bytes[..end]).to_le_bytes() {
            return Err(Refusal::Damaged);
        }
        let track = u64::from_le_bytes(reader.take()?);
        let time = u32::from_le_bytes(reader.take()?);
        let [splits] = reader.take()?;
        let splits: Result<Vec<u32>, Refusal> = (0..splits)
            .map(|_| Ok(u32::from_le_bytes(reader.take()?)))
            .collect();
        let mut controls = Vec::new();
        while !reader.0.is_empty() {
            let [count, flags, steer] = reader.take()?;
            let mut value = |at: u8| match flags >> at & 3 {
                0 => Ok(0),
                1 => Ok(255),
                _ => reader.take().map(|[value]| value),
            };
            let now = Controls {
                steer: steer as i8,
                throttle: value(0)?,
                brake: value(2)?,
                respawn: flags & 16 != 0,
            };
            controls.resize(controls.len() + usize::from(count), now);
            if controls.len() > LONGEST {
                return Err(Refusal::Damaged);
            }
        }
        Ok(Self {
            track,
            controls,
            time,
            splits: splits?,
        })
    }

    /// Drives it again from `run`, a new run on its track, to the end.
    ///
    /// # Errors
    ///
    /// If it does not finish at its own tick with its own splits.
    pub fn replay(&self, mut run: Run) -> Result<Run, Refusal> {
        for &controls in &self.controls {
            run.tick(controls);
        }
        if run.finished == Some(self.time) && run.splits == self.splits {
            Ok(run)
        } else {
            Err(Refusal::OtherVersion)
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Refusal> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or(Refusal::Damaged)?;
        self.0 = rest;
        Ok(*head)
    }
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hasher = Hasher::default();
    hasher.bytes(bytes);
    hasher.finish()
}

/// The machine driver on a track, a tick at a time, so that a client can let it drive beside the
/// game; [`Attempt::finish`] drives it to the end.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub run: Run,
    pub driver: Driver,
    pub controls: Vec<Controls>,
    /// Ticks for which it has hardly moved.
    still: u32,
}

/// Why the machine driver's run does not count, and the metres it had come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    /// It stopped somewhere, or drives longer than any track takes.
    Stuck(f32),
    /// It left the road.
    Fell(f32),
}

impl Trouble {
    #[must_use]
    pub fn along(self) -> f32 {
        let (Self::Stuck(along) | Self::Fell(along)) = self;
        along
    }
}

impl Attempt {
    /// `run` is a new run on the track.
    #[must_use]
    pub fn new(run: Run, skill: Skill) -> Self {
        let driver = Driver::new(&run.course, skill);
        Self::with(run, driver)
    }

    /// With a driver that has looked at the course already.
    #[must_use]
    pub fn with(run: Run, driver: Driver) -> Self {
        Self {
            run,
            driver,
            controls: Vec::new(),
            still: 0,
        }
    }

    /// One tick; the result once it is over.
    pub fn tick(&mut self) -> Option<Result<(), Trouble>> {
        self.tick_with(|_| {})
    }

    /// One tick in which `meddle` changes what the driver does.
    pub fn tick_with(&mut self, meddle: impl Fn(&mut Controls)) -> Option<Result<(), Trouble>> {
        let motion = self.run.motion();
        let mut controls = self.driver.drive(&self.run.car, &motion);
        meddle(&mut controls);
        self.controls.push(controls);
        for event in self.run.tick(controls) {
            match event {
                Event::Finished(_) => return Some(Ok(())),
                Event::PutBack | Event::Missing(_) => {
                    return Some(Err(Trouble::Fell(self.run.farthest())));
                }
                _ => {}
            }
        }
        self.still = if motion.speed() < 2.0 {
            self.still + 1
        } else {
            0
        };
        let stuck = self.still as f32 * TICK > 2.5 || self.controls.len() > LONGEST;
        stuck.then(|| Err(Trouble::Stuck(self.run.farthest())))
    }

    /// Drives to the end.
    ///
    /// # Errors
    ///
    /// If it does not come to the finish by itself.
    pub fn finish(mut self, track: &Track) -> Result<Recording, Trouble> {
        loop {
            if let Some(result) = self.tick() {
                result?;
                let end = Trouble::Stuck(self.run.course.length);
                return Recording::of(&self.run, track, self.controls).ok_or(end);
            }
        }
    }
}
