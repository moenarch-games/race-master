//! The medal times of a track, and who they come from.
//!
//! On a generated track they are the times of the three machine drivers, who have all finished it.
//! Somebody's own track may be one that they fall from and a person does not. So there is a rule for
//! every track that anybody has finished:
//!
//! - All three drivers finish: their times, the slowest is bronze and the fastest gold.
//! - Else the fastest who finished, a driver or the builder, sets gold. Silver is a tenth more, and
//!   bronze four tenths, about as far apart as the drivers' times are.
//! - Nobody finished: there are no medals, and the track is not ready to be shared.

use crate::car::Controls;
use crate::driver::{Aim, SKILLS};
use crate::replay::{Attempt, Recording, Refusal, Trouble};
use crate::run::Run;
use crate::track::Track;

/// Whose time gold is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    /// All of them, each a medal.
    Drivers,
    /// Only this one of [`SKILLS`], or more than one but not all.
    Driver(usize),
    /// Who built it.
    Builder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medals {
    /// Bronze, silver and gold, in ticks.
    pub times: [u32; 3],
    pub from: Reference,
}

impl Medals {
    /// From how the drivers fared, one for each of [`SKILLS`], and the builder's own time.
    #[must_use]
    pub fn of(drivers: &[Result<Recording, Trouble>], builder: Option<u32>) -> Option<Self> {
        let times: Vec<(u32, usize)> = drivers
            .iter()
            .enumerate()
            .filter_map(|(skill, run)| Some((run.as_ref().ok()?.time, skill)))
            .collect();
        if times.len() == SKILLS.len() {
            let mut times = [times[0].0, times[1].0, times[2].0];
            times.sort_unstable_by(|a, b| b.cmp(a));
            return Some(Self {
                times,
                from: Reference::Drivers,
            });
        }
        let driver = times.into_iter().min();
        let driver = driver.map(|(time, skill)| (time, Reference::Driver(skill)));
        let builder = builder.map(|time| (time, Reference::Builder));
        let (gold, from) = driver
            .into_iter()
            .chain(builder)
            .min_by_key(|&(time, _)| time)?;
        Some(Self {
            times: [gold * 14 / 10, gold * 11 / 10, gold],
            from,
        })
    }

    /// The medal for a time: 0 for none, up to 3 for gold.
    #[must_use]
    pub fn medal(&self, ticks: u32) -> usize {
        self.times.iter().filter(|&&time| ticks <= time).count()
    }
}

/// Finds out whether a track can be driven, a slice at a time beside whatever else goes on: first a
/// run that came with it is driven again, then every machine driver tries it, the slowest first.
#[derive(Clone, Debug)]
pub struct Trial {
    track: Track,
    fresh: Run,
    /// The run that came with the track, and how many of its ticks are driven.
    proof: Option<(Recording, Run, usize)>,
    attempt: Option<Box<Attempt>>,
    /// The run that came with it, once it is known to be good or not.
    pub shown: Option<Result<Recording, Refusal>>,
    /// How each of [`SKILLS`] fared.
    pub drivers: Vec<Result<Recording, Trouble>>,
    /// What the fastest of them does about each pad of the course, once it has driven.
    pub aims: Vec<Aim>,
}

impl Trial {
    /// `fresh` is a new run on `track`.
    #[must_use]
    pub fn new(track: Track, fresh: Run, proof: Option<Recording>) -> Self {
        let mut shown = None;
        let proof = proof.filter(|proof| {
            let same = proof.track == track.fingerprint();
            if !same {
                shown = Some(Err(Refusal::OtherTrack));
            }
            same
        });
        Self {
            proof: proof.map(|recording| (recording, fresh.clone(), 0)),
            track,
            fresh,
            attempt: None,
            shown,
            drivers: Vec::new(),
            aims: Vec::new(),
        }
    }

    /// Of a track whose drivers are known to finish.
    #[must_use]
    pub fn driven(track: Track, fresh: Run, runs: Vec<Recording>) -> Self {
        Self {
            drivers: runs.into_iter().map(Ok).collect(),
            ..Self::new(track, fresh, None)
        }
    }

    /// The medals, once it is done; `builder` is a time of the builder's own, if it is not the run
    /// that came with the track.
    #[must_use]
    pub fn medals(&self, builder: Option<u32>) -> Option<Medals> {
        let shown = self.shown.as_ref().and_then(|run| run.as_ref().ok());
        let builder = builder.or(shown.map(|run| run.time));
        self.done().then(|| Medals::of(&self.drivers, builder))?
    }

    #[must_use]
    pub fn done(&self) -> bool {
        self.proof.is_none() && self.drivers.len() == SKILLS.len()
    }

    /// How far it is, 0 to 1.
    #[must_use]
    pub fn share(&self) -> f32 {
        let on = self.attempt.as_ref().map_or(0.0, |attempt| {
            (attempt.run.farthest() / attempt.run.course.length).min(1.0)
        });
        (self.drivers.len() as f32 + on) / SKILLS.len() as f32
    }

    /// Drives `ticks` more; whether it is done.
    pub fn step(&mut self, ticks: usize) -> bool {
        for _ in 0..ticks {
            if let Some((recording, run, at)) = &mut self.proof {
                if let Some(&controls) = recording.controls.get(*at) {
                    run.tick(controls);
                    *at += 1;
                    continue;
                }
                let good = run.finished == Some(recording.time) && run.splits == recording.splits;
                self.shown = Some(if good {
                    Ok(recording.clone())
                } else {
                    Err(Refusal::OtherVersion)
                });
                self.proof = None;
            }
            let Some(&skill) = SKILLS.get(self.drivers.len()) else {
                return true;
            };
            let fresh = &self.fresh;
            let attempt =
                (self.attempt).get_or_insert_with(|| Box::new(Attempt::new(fresh.clone(), skill)));
            let Some(result) = attempt.tick() else {
                continue;
            };
            let controls: Vec<Controls> = std::mem::take(&mut attempt.controls);
            let run = result.map(|()| {
                Recording::of(&attempt.run, &self.track, controls).expect("a finished run")
            });
            self.aims.clone_from(&attempt.driver.line.aims);
            self.drivers.push(run);
            self.attempt = None;
        }
        self.done()
    }

    /// Drives to the end of it.
    #[must_use]
    pub fn finish(mut self) -> Self {
        while !self.step(1000) {}
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::Builder;
    use std::sync::Arc;

    fn run(time: u32) -> Result<Recording, Trouble> {
        Ok(Recording {
            track: 0,
            controls: Vec::new(),
            time,
            splits: Vec::new(),
        })
    }

    #[test]
    fn whoever_finishes_sets_the_medals() {
        let fell = || Err(Trouble::Fell(50.0));
        let of = |drivers: [Result<Recording, Trouble>; 3], own| {
            Medals::of(&drivers, own).map(|medals| (medals.times, medals.from))
        };
        let all = [run(400), run(300), run(310)];
        assert_eq!(
            of(all, Some(9)),
            Some(([400, 310, 300], Reference::Drivers))
        );
        let one = || [run(1000), fell(), fell()];
        let expected = Some(([1400, 1100, 1000], Reference::Driver(0)));
        assert_eq!(of(one(), None), expected);
        assert_eq!(of(one(), Some(2000)), expected);
        let own = Some(([700, 550, 500], Reference::Builder));
        assert_eq!(of(one(), Some(500)), own);
        assert_eq!(of([fell(), fell(), fell()], Some(500)), own);
        assert_eq!(of([fell(), fell(), fell()], None), None);
        let medals = Medals::of(&[run(300), run(200), run(100)], None).expect("medals");
        assert_eq!([301, 300, 150, 100].map(|t| medals.medal(t)), [0, 1, 2, 3]);
    }

    #[test]
    fn a_trial_says_where_somebody_fell_and_judges_the_run_that_came_with_the_track() {
        // A far jump straight out of a hairpin: too slow for everybody.
        let hard = Builder::new(6)
            .with("start")
            .with("bend-1-r")
            .with("jump-2")
            .with("finish")
            .track;
        let fresh = Run::new(Arc::new(hard.check().expect("a track")));
        let trial = Trial::new(hard, fresh, None).finish();
        for driver in &trial.drivers {
            let along = driver.as_ref().err().map(|trouble| trouble.along());
            let there = along.is_some_and(|along| (90.0..290.0).contains(&along));
            assert!(there, "nobody comes over it: {along:?}");
        }
        assert_eq!(Medals::of(&trial.drivers, None), None);

        let easy = Builder::new(6)
            .with("start")
            .with("bend-4-r")
            .with("finish")
            .track;
        let fresh = Run::new(Arc::new(easy.check().expect("a track")));
        let trial = Trial::new(easy.clone(), fresh.clone(), None).finish();
        assert!(trial.drivers.iter().all(Result::is_ok) && trial.shown.is_none());
        let proof = trial.drivers[0].clone().expect("a run");
        let good = Trial::new(easy.clone(), fresh.clone(), Some(proof.clone())).finish();
        assert_eq!(good.shown, Some(Ok(proof.clone())));
        let mut false_time = proof.clone();
        false_time.time -= 100;
        let bad = Trial::new(easy.clone(), fresh.clone(), Some(false_time)).finish();
        assert_eq!(bad.shown, Some(Err(Refusal::OtherVersion)));
        let other = Recording { track: 1, ..proof };
        let other = Trial::new(easy, fresh, Some(other));
        assert_eq!(other.shown, Some(Err(Refusal::OtherTrack)));
    }
}
