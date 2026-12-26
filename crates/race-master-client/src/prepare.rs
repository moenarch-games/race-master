//! Gets a track ready to be driven, a slice of work at a time so that the picture goes on: a track
//! of the series, one from a seed, or one somebody sent. The machine driver drives the first two to the
//! finish at all its skills first; those runs are the medal times and the ghosts. A track that was sent
//! can be driven at once, and the drivers try it meanwhile.

use crate::share::{self, Parcel};
use race_master_sim::driver::SKILLS;
use race_master_sim::generate::{Generator, LEVELS, Progress, TrackId};
use race_master_sim::medals::Trial;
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
    /// One of the player's own, by its number on the shelf.
    Own(u64),
    /// What somebody was sent, as [`share::read`] takes it.
    Sent(String),
}

/// What the levels are called.
pub const LEVEL_NAMES: [&str; LEVELS as usize] = ["Calm", "Breeze", "Swell", "Gale", "Storm"];

impl Wanted {
    pub fn name(&self) -> String {
        match self {
            Self::Series(index) => SERIES[*index].name.clone(),
            Self::Seed(id) => format!("{} {}", LEVEL_NAMES[usize::from(id.level)], id.seed),
            Self::Own(_) => "Your track".to_owned(),
            Self::Sent(_) => "A track you were sent".to_owned(),
        }
    }

    fn note(&self) -> String {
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
            Self::Own(_) => "Your own track".to_owned(),
            Self::Sent(_) => "Somebody sent you this".to_owned(),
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
            Self::Own(id) => vec![("own", id.to_string())],
            Self::Sent(_) => Vec::new(),
        }
    }
}

/// A track that is ready.
pub struct Ready {
    pub wanted: Wanted,
    pub name: String,
    pub note: String,
    pub track: Track,
    pub course: Arc<Course>,
    /// A car on the start line; every try begins as a clone of it.
    pub fresh: Run,
    /// How the drivers fared. They are through with a track of the series or from a seed before it is
    /// here, and try one that was sent while it is driven. The player's own have theirs in the
    /// builder.
    pub trial: Option<Trial>,
}

impl Ready {
    pub fn new(wanted: Wanted, track: Track, fresh: Run, trial: Option<Trial>) -> Self {
        Self {
            name: wanted.name(),
            note: wanted.note(),
            wanted,
            track,
            course: Arc::clone(&fresh.course),
            fresh,
            trial,
        }
    }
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
    /// It can be driven at once.
    There(Option<Box<Ready>>),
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

/// Why there is nothing to prepare.
pub enum Nothing {
    Said(String),
    /// A track that cannot be driven as it is; its builder may go on with it.
    Unfinished(Box<Parcel>),
}

impl From<&str> for Nothing {
    fn from(why: &str) -> Self {
        Self::Said(why.to_owned())
    }
}

impl Preparing {
    /// # Errors
    ///
    /// If there is no such track.
    pub fn new(wanted: Wanted) -> Result<Self, Nothing> {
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
            Wanted::Own(_) => return Err("There is no such track of yours".into()),
            Wanted::Sent(text) => {
                let parcel = share::read(text).map_err(|why| Nothing::from(unread(why)))?;
                return Self::sent(wanted, parcel);
            }
        };
        let course = track.check().map_err(|faults| {
            Nothing::Said(format!("That track cannot be driven: {:?}", faults[0]))
        })?;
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

    fn sent(wanted: Wanted, parcel: Parcel) -> Result<Self, Nothing> {
        let Ok(course) = parcel.track.check() else {
            return Err(Nothing::Unfinished(Box::new(parcel)));
        };
        let Parcel {
            name, track, run, ..
        } = parcel;
        let fresh = Run::new(Arc::new(course));
        let trial = Trial::new(track.clone(), fresh.clone(), run);
        let mut ready = Ready::new(wanted.clone(), track, fresh, Some(trial));
        if !name.is_empty() {
            ready.name = name;
        }
        if parcel.damaged {
            "Its builder's run is from another version of the game".clone_into(&mut ready.note);
        }
        Ok(Self {
            wanted,
            work: Work::There(Some(Box::new(ready))),
            share: 0.0,
        })
    }

    /// The track to show meanwhile, if it is known already.
    pub fn course(&self) -> Option<&Track> {
        match &self.work {
            Work::Driving(driving) => Some(&driving.track),
            _ => None,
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
                Work::There(ready) => return Ok(ready.take().map(|ready| *ready)),
                Work::Making(generator) => match generator.step() {
                    Progress::Working(share) => self.share = share,
                    Progress::Done(made) => {
                        let id = generator.id;
                        let fresh = Run::new(made.course);
                        let trial = Trial::driven(made.track.clone(), fresh.clone(), made.runs);
                        let wanted = Wanted::Seed(id);
                        return Ok(Some(Ready::new(wanted, made.track, fresh, Some(trial))));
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
                let (track, fresh) = (self.track.clone(), self.fresh.clone());
                let runs = std::mem::take(&mut self.runs);
                let trial = Trial::driven(track.clone(), fresh.clone(), runs);
                return Ok(Some(Ready::new(wanted.clone(), track, fresh, Some(trial))));
            };
            self.attempt = Attempt::new(self.fresh.clone(), skill);
        }
        Ok(None)
    }
}
