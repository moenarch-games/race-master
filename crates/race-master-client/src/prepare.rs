//! Gets a track ready to be driven, a slice of work at a time so that the picture goes on: a track
//! of the series, one from a seed, or one somebody sent as text. The machine driver drives each to
//! the finish at all its skills first; those runs are the medal times and the ghosts.

use race_master_sim::driver::SKILLS;
use race_master_sim::generate::{Generator, LEVELS, Progress, TrackId};
use race_master_sim::replay::{Attempt, Recording};
use race_master_sim::run::Run;
use race_master_sim::series::SERIES;
use race_master_sim::track::{Course, Track, Unread};
use std::sync::Arc;
use web_time::{Duration, Instant};

/// Which track to drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// One of the series, from 0.
    Series(usize),
    Seed(TrackId),
    Text(String),
}

/// What the levels are called.
pub const LEVEL_NAMES: [&str; LEVELS as usize] = ["Calm", "Breeze", "Swell", "Gale", "Storm"];

impl Wanted {
    pub fn name(&self) -> String {
        match self {
            Self::Series(index) => SERIES[*index].name.clone(),
            Self::Seed(id) => format!("{} {}", LEVEL_NAMES[usize::from(id.level)], id.seed),
            Self::Text(_) => "A track you were sent".to_owned(),
        }
    }

    pub fn note(&self) -> String {
        match self {
            Self::Series(index) => {
                format!(
                    "Track {} of {}: {}",
                    index + 1,
                    SERIES.len(),
                    SERIES[*index].note
                )
            }
            Self::Seed(id) => format!("Seed {}, level {}", id.seed, id.level + 1),
            Self::Text(_) => String::new(),
        }
    }

    /// As the page's address says it.
    #[cfg(target_arch = "wasm32")]
    pub fn parameters(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Series(index) => vec![("track", (index + 1).to_string())],
            Self::Seed(id) => vec![
                ("seed", id.seed.to_string()),
                ("level", (id.level + 1).to_string()),
            ],
            Self::Text(text) => vec![("code", text.clone())],
        }
    }
}

/// A track that is ready.
pub struct Ready {
    pub wanted: Wanted,
    pub track: Track,
    pub course: Arc<Course>,
    /// A car on the start line; every try begins as a clone of it.
    pub fresh: Run,
    /// One for each of [`SKILLS`].
    pub runs: Vec<Recording>,
}

/// Why a text is not taken, for the player.
pub fn unread(why: Unread) -> &'static str {
    match why {
        Unread::NotATrack => "That is not a track",
        Unread::Damaged => "A letter of that track is wrong or missing",
        Unread::TooLarge => "That track is larger than one may be",
        Unread::Newer => "That track is from a newer version of the game",
    }
}

enum Work {
    /// Seeds are tried one after the other until one gives a track.
    Making(Box<Generator>),
    Driving(Box<Driving>),
}

struct Driving {
    track: Track,
    fresh: Run,
    runs: Vec<Recording>,
    attempt: Attempt,
}

pub struct Preparing {
    pub wanted: Wanted,
    work: Work,
    /// How far it is, 0 to 1.
    pub share: f32,
}

impl Preparing {
    /// # Errors
    ///
    /// If there is no such track.
    pub fn new(wanted: Wanted) -> Result<Self, String> {
        let track = match &wanted {
            Wanted::Seed(id) => {
                return Ok(Self {
                    work: Work::Making(Box::new(Generator::new(*id))),
                    wanted,
                    share: 0.0,
                });
            }
            Wanted::Series(index) => {
                let entry = SERIES.get(*index).ok_or("The series has no such track")?;
                entry.track()
            }
            Wanted::Text(text) => Track::from_text(text).map_err(unread)?,
        };
        let course = track
            .check()
            .map_err(|faults| format!("That track cannot be driven: {:?}", faults[0]))?;
        let fresh = Run::new(Arc::new(course));
        let attempt = Attempt::new(fresh.clone(), SKILLS[0]);
        Ok(Self {
            wanted,
            work: Work::Driving(Box::new(Driving {
                track,
                fresh,
                runs: Vec::new(),
                attempt,
            })),
            share: 0.0,
        })
    }

    /// The track to show meanwhile, if it is known already, and its fingerprint.
    pub fn course(&self) -> Option<(Arc<Course>, u64)> {
        match &self.work {
            Work::Making(_) => None,
            Work::Driving(driving) => {
                let course = Arc::clone(&driving.fresh.course);
                Some((course, driving.track.fingerprint()))
            }
        }
    }

    /// Works for about `time`; the track once it is ready.
    ///
    /// # Errors
    ///
    /// If the track turns out not to be drivable.
    pub fn work(&mut self, time: Duration) -> Result<Option<Ready>, String> {
        let until = Instant::now() + time;
        while Instant::now() < until {
            match &mut self.work {
                Work::Making(generator) => match generator.step() {
                    Progress::Working(share) => self.share = share,
                    Progress::Done(made) => {
                        let id = generator.id;
                        return Ok(Some(Ready {
                            wanted: Wanted::Seed(id),
                            track: made.track,
                            fresh: Run::new(Arc::clone(&made.course)),
                            course: made.course,
                            runs: made.runs,
                        }));
                    }
                    Progress::GaveUp => {
                        // Few seeds lead nowhere; the next one takes their place, and is named.
                        let id = TrackId {
                            seed: generator.id.seed.wrapping_add(1),
                            ..generator.id
                        };
                        **generator = Generator::new(id);
                        self.wanted = Wanted::Seed(id);
                    }
                },
                Work::Driving(driving) => {
                    if let Some(ready) = driving.go(&self.wanted)? {
                        return Ok(Some(ready));
                    }
                    let farthest = driving.attempt.run.farthest() / driving.fresh.course.length;
                    self.share = (driving.runs.len() as f32 + farthest) / SKILLS.len() as f32;
                }
            }
        }
        Ok(None)
    }
}

impl Driving {
    fn go(&mut self, wanted: &Wanted) -> Result<Option<Ready>, String> {
        for _ in 0..100 {
            let Some(result) = self.attempt.tick() else {
                continue;
            };
            result.map_err(|trouble| {
                format!(
                    "The machine driver does not finish that track: {:.0} m is as far as it comes",
                    trouble.along()
                )
            })?;
            let controls = std::mem::take(&mut self.attempt.controls);
            let recording = Recording::of(&self.attempt.run, &self.track, controls);
            self.runs.push(recording.expect("a finished run"));
            let Some(&skill) = SKILLS.get(self.runs.len()) else {
                return Ok(Some(Ready {
                    wanted: wanted.clone(),
                    track: self.track.clone(),
                    course: Arc::clone(&self.fresh.course),
                    fresh: self.fresh.clone(),
                    runs: std::mem::take(&mut self.runs),
                }));
            };
            self.attempt = Attempt::new(self.fresh.clone(), skill);
        }
        Ok(None)
    }
}
