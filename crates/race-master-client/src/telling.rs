//! Says where the time against another run went: the account of [`race_master_sim::account`] in
//! words, a place and what was done there.

use race_master_sim::account::{Cause, Loss, Trail, compare};
use race_master_sim::car::Pad;
use race_master_sim::replay::Recording;
use race_master_sim::run::Run;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Course, Placed, Side};

/// Less than this is not worth a word (seconds).
const LEAST: f32 = 0.05;

/// Where the most time went against another run, and by what.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub text: String,
    /// In ticks; below nothing it was won.
    pub ticks: i64,
}

/// A run that others are compared with, driven ahead of its ghost to know what it did everywhere.
pub struct Watch {
    recording: Recording,
    run: Run,
    trail: Trail,
    next: usize,
}

impl Watch {
    pub fn new(recording: Recording, fresh: Run) -> Self {
        Self {
            recording,
            run: fresh,
            trail: Trail::default(),
            next: 0,
        }
    }

    pub fn is(&self, recording: &Recording) -> bool {
        self.recording == *recording
    }

    pub fn done(&self) -> bool {
        self.next == self.recording.controls.len()
    }

    /// Drives `ticks` more of it.
    pub fn step(&mut self, ticks: usize) {
        let to = (self.next + ticks).min(self.recording.controls.len());
        for &controls in &self.recording.controls[self.next..to] {
            let events = self.run.tick(controls);
            self.trail.note(&self.run, controls, &events);
        }
        self.next = to;
    }

    /// What `mine` lost to it between two places of the course (metres), if it is known.
    pub fn against(&self, mine: &Trail, from: f32, to: f32) -> Option<Why> {
        let course = &self.run.course;
        self.done()
            .then(|| most(course, &compare(course, mine, &self.trail, from, to)))?
    }
}

/// The place where the most went, on the side on which all of it is: won if it was won.
fn most(course: &Course, losses: &[Loss]) -> Option<Why> {
    let all: f32 = losses.iter().map(|loss| loss.time).sum();
    let sign = if all < 0.0 { -1.0 } else { 1.0 };
    // What was done at one place belongs together, and the most of it gives the name.
    let at = |part: usize| {
        let there = losses.iter().filter(move |loss| loss.part == part);
        there.map(|loss| loss.time).sum::<f32>()
    };
    let parts = losses.iter().map(|loss| loss.part);
    let part = parts.max_by(|&a, &b| (at(a) * sign).total_cmp(&(at(b) * sign)))?;
    let time = at(part);
    if time * sign < LEAST {
        return None;
    }
    let there = losses.iter().filter(|loss| loss.part == part);
    let first = there.max_by(|a, b| (a.time * sign).total_cmp(&(b.time * sign)))?;
    let what = done(first.cause)[usize::from(sign < 0.0)];
    let mut place = place(&course.parts[part]);
    // Not the pad, but the road it lies on.
    if course.parts[part].pads().next().is_some() && !matches!(first.cause, Cause::Pad(_)) {
        "At the pad".clone_into(&mut place);
    }
    Some(Why {
        text: format!("{place}: {what}"),
        ticks: (time * 100.0).round() as i64,
    })
}

/// What was done, where it lost time and where it won some.
fn done(cause: Cause) -> [&'static str; 2] {
    match cause {
        Cause::Back => ["went back", "not gone back"],
        Cause::Rail => ["touched the rail", "kept off the rail"],
        Cause::Pad(Pad::Askew) => ["too slanted for it", "met it"],
        Cause::Pad(Pad::Beside) => ["only half on it", "met it"],
        Cause::Pad(_) => ["left aside", "met it"],
        Cause::High => ["landed nose high", "landed better"],
        Cause::Low => ["landed nose low", "landed better"],
        Cause::Air => ["long in the air", "down sooner"],
        Cause::Early => ["braked too soon", "braked later"],
        Cause::Late => ["braked too late", "braked in time"],
        Cause::OnIce => ["braked on the ice", "braked before the ice"],
        Cause::Slow => ["too slow through it", "faster through it"],
        Cause::Slide => ["slid", "did not slide"],
        Cause::Gas => ["off the gas", "longer on the gas"],
        Cause::Line => ["a slower line", "a better line"],
    }
}

/// What a part of a track is called where nobody sees it any more.
fn place(part: &Placed) -> String {
    let id = part.piece().id.as_str();
    let stem = id.split('-').next().unwrap_or(id);
    let what = match stem {
        "boost" => {
            return match part.pad {
                Side::Middle => "Pad",
                Side::Left => "Pad on the left",
                Side::Right => "Pad on the right",
            }
            .to_owned();
        }
        "bend" if id.starts_with("bend-1") => "corner",
        "bend" if id.starts_with("bend-up") => "climbing bend",
        "bend" if id.starts_with("bend-down") => "falling bend",
        "wall" if id.starts_with("wall-bend") => "wall bend",
        "wall" if id.starts_with("wall-over") => "wall to wall",
        "half" => "half loop",
        "ess" => "S-bend",
        "narrow" => "narrows",
        "fall" => "descent",
        "gate" => "checkpoint",
        "finish" => "last straight",
        known => known,
    };
    let turns = matches!(stem, "bend" | "bank" | "bowl" | "wall" | "half");
    let side = match id.rsplit('-').next() {
        Some("l") if turns => "left ",
        Some("r") if turns => "right ",
        _ => "",
    };
    let road = match part.surface {
        Surface::Tarmac => "",
        Surface::Dirt => "dirt ",
        Surface::Ice => "icy ",
    };
    let text = format!("{road}{side}{what}");
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::driver::{SKILLS, Skill};
    use race_master_sim::replay::Attempt;
    use race_master_sim::track::Builder;
    use std::sync::Arc;

    fn trail(run: &Run, recording: &Recording) -> Trail {
        let mut watch = Watch::new(recording.clone(), run.clone());
        while !watch.done() {
            watch.step(500);
        }
        watch.trail
    }

    #[test]
    fn a_pad_that_was_left_is_named() {
        let mut track = Builder::new(6);
        for id in ["start", "straight-2", "boost", "straight-2", "finish"] {
            track = track.with(id);
        }
        let mut track = track.track;
        track.parts[2].pad = Side::Left;
        let fresh = Run::new(Arc::new(track.check().expect("a track")));
        let drive = |brave: bool| {
            let skill = Skill { brave, ..SKILLS[2] };
            let run = Attempt::new(fresh.clone(), skill).finish(&track);
            run.expect("it finishes")
        };
        let (gold, meek) = (drive(true), drive(false));
        assert!(gold.time < meek.time, "{} {}", gold.time, meek.time);
        let mut watch = Watch::new(gold.clone(), fresh.clone());
        let mine = trail(&fresh, &meek);
        let length = fresh.course.length;
        assert_eq!(watch.against(&mine, 0.0, length), None, "not known yet");
        while !watch.done() {
            watch.step(400);
        }
        let why = watch.against(&mine, 0.0, length).expect("a reason");
        assert_eq!(why.text, "Pad on the left: left aside");
        assert!(why.ticks > 5);
        let other = Watch {
            trail: mine,
            ..Watch::new(meek, fresh.clone())
        };
        let other = Watch {
            next: other.recording.controls.len(),
            ..other
        };
        let won = other.against(&trail(&fresh, &gold), 0.0, length);
        assert_eq!(won.expect("a reason").text, "Pad on the left: met it");
        let loss = |cause| Loss {
            cause,
            part: 2,
            along: 140.0,
            time: 0.4,
        };
        let braked = most(&fresh.course, &[loss(Cause::Early)]);
        assert_eq!(
            braked.expect("a reason").text,
            "At the pad: braked too soon"
        );
    }

    #[test]
    fn places_have_names() {
        let named = |id: &str, surface| {
            let mut part = Builder::new(6).with("start").with(id).track.parts[1];
            part.surface = surface;
            place(&part)
        };
        assert_eq!(named("bend-1-l", Surface::Tarmac), "Left corner");
        assert_eq!(named("bank-3-l", Surface::Ice), "Icy left bank");
        assert_eq!(named("ess-r", Surface::Dirt), "Dirt S-bend");
        assert_eq!(named("straight-2", Surface::Tarmac), "Straight");
    }
}
