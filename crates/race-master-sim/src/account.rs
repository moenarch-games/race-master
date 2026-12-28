//! Where the time between two runs on a track went, and by what.
//!
//! Two cars side by side on a road stay as far apart in what their speed is worth (its square) until one
//! of them does something else than the other: meets a pad, brakes earlier, comes down askew. So the
//! account walks along the road and keeps that difference as a debt with owners. What makes it grow
//! owns what it grew by; when it shrinks, all owners' shares shrink alike. Every metre the slower
//! car loses a little time, and the owners pay it by their shares. A pad that was missed so pays for the
//! whole straight behind it, up to where the other one has to brake too, and all payments together
//! are the time between the runs.

use crate::car::{Controls, Pad, build};
use crate::run::{Event, Run};
use crate::surface::Surface;
use crate::track::Course;

/// Metres between the places that are compared.
const STRIDE: f32 = 2.0;
/// Speeds are compared over so many places to either side: single ticks are coarse.
const WINDOW: usize = 2;
/// A debt below this (m²/s²) is none.
const NOTHING: f32 = 1.0;

/// What a car did in a tick.
#[derive(Clone, Copy, Debug, Default)]
struct Moment {
    /// Metres along the course.
    along: f32,
    gas: bool,
    brake: bool,
    air: bool,
    /// A pad pushes.
    pushed: bool,
    slides: bool,
    knocked: bool,
    /// It came down askew: what that cost, with the angle's sign (m/s).
    lost: f32,
    /// How it stood to a pad that it left without a push.
    missed: Option<Pad>,
    back: bool,
}

/// What one car did all the way, tick by tick.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    moments: Vec<Moment>,
}

impl Trail {
    pub fn clear(&mut self) {
        self.moments.clear();
    }

    /// Takes down a tick that `run` just did by `controls`. Ticks before the start do not count.
    pub fn note(&mut self, run: &Run, controls: Controls, events: &[Event]) {
        if !run.started() {
            return;
        }
        let at = run.motion().position;
        let course = &run.course;
        let mut along = self.moments.last().map_or(run.car.along, |last| last.along);
        // The wheels know the way only on the road; in the air it is followed from the last place.
        for _ in 0..4 {
            let frame = course.at(along);
            along = (along + (at - frame.at).dot(frame.ahead)).clamp(0.0, course.length);
        }
        // Put back or thrown far, the car is where its wheels say, if that is nearer. They are not
        // believed blindly: at the front of a very long piece their place stands still for some metres.
        let off = |along: f32| (at - course.at(along).at).length();
        if off(run.car.along) + 4.0 < off(along) {
            along = run.car.along;
        }
        let mut moment = Moment {
            along,
            gas: controls.throttle > 200,
            brake: controls.brake > 25,
            air: run.car.flying(),
            pushed: run.car.boost > 0.0,
            slides: run.car.wheels.iter().any(|wheel| wheel.slip > 1.5),
            knocked: run.car.scraping,
            ..Moment::default()
        };
        for event in events {
            match *event {
                Event::Hit(_) => moment.knocked = true,
                Event::Landed(landing) => moment.lost = landing.lost * landing.off.signum(),
                Event::Missed(pad) => moment.missed = Some(pad),
                Event::PutBack => moment.back = true,
                _ => {}
            }
        }
        self.moments.push(moment);
    }

    /// The tick at which the car first came to each place, and what it did there.
    fn places(&self, count: usize) -> Vec<Spot> {
        let mut places: Vec<Spot> = Vec::with_capacity(count);
        let mut before = 0.0;
        let mut since = Moment::default();
        for (tick, moment) in self.moments.iter().enumerate() {
            // What happens in one tick is seen at the next place.
            since.knocked |= moment.knocked;
            since.back |= moment.back;
            since.missed = moment.missed.or(since.missed);
            if moment.lost.abs() > since.lost.abs() {
                since.lost = moment.lost;
            }
            while places.len() < count && places.len() as f32 * STRIDE <= moment.along {
                let to = places.len() as f32 * STRIDE;
                let share = (to - before) / (moment.along - before).max(1e-3);
                places.push(Spot {
                    tick: tick as f32 + share.clamp(0.0, 1.0),
                    did: Moment {
                        knocked: since.knocked,
                        lost: since.lost,
                        missed: since.missed,
                        back: since.back,
                        ..*moment
                    },
                });
                since = Moment::default();
            }
            before = moment.along;
        }
        places
    }
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    tick: f32,
    did: Moment,
}

/// Why one car was slower than the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    /// It went back to a checkpoint, or into the sea.
    Back,
    /// It touched a rail.
    Rail,
    /// The other one met a pad that it left, or came to it so.
    Pad(Pad),
    /// It came down with the nose too high, or too low.
    High,
    Low,
    /// It flew where the other one was down already, or did in the air what cost speed.
    Air,
    /// It braked sooner for the same bend.
    Early,
    /// It braked later, and then had to brake longer.
    Late,
    /// It braked on ice, which hardly does.
    OnIce,
    /// It took less speed through the bend.
    Slow,
    Slide,
    /// It was off the gas.
    Gas,
    /// Nothing of all this: the way over the road.
    Line,
}

/// Time lost to the other car by one cause at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loss {
    pub cause: Cause,
    /// The part of the course where it was done, and the metres along the course.
    pub part: usize,
    pub along: f32,
    /// In seconds; below nothing it was won.
    pub time: f32,
}

/// What `mine` lost to `theirs` between two places along the course (metres), the most first.
#[must_use]
pub fn compare(course: &Course, mine: &Trail, theirs: &Trail, from: f32, to: f32) -> Vec<Loss> {
    let count = (course.length / STRIDE) as usize + 1;
    let (mine, theirs) = (mine.places(count), theirs.places(count));
    let count = mine.len().min(theirs.len());
    let mut account = Account::default();
    if count < 2 * WINDOW + 2 {
        return account.losses;
    }
    // Seconds for a stride, evened out.
    let pace = |places: &[Spot], i: usize| {
        let (a, b) = (i.saturating_sub(WINDOW), (i + WINDOW + 1).min(count - 1));
        ((places[b].tick - places[a].tick) * crate::TICK / (b - a) as f32).max(1e-3)
    };
    let worth = |pace: f32| (STRIDE / pace).powi(2) / 2.0;
    let mut zones = [Zone::default(); 2];
    let mut debt = 0.0;
    for i in 0..count - 1 {
        let along = i as f32 * STRIDE;
        let now = [mine[i].did, theirs[i].did];
        let (own, other) = (pace(&mine, i), pace(&theirs, i));
        let next = worth(other) - worth(own);
        for (zone, did) in zones.iter_mut().zip(now) {
            zone.step(did.brake, along);
        }
        // Whoever still is slower when the other one is done braking brought less into the bend.
        for who in 0..2 {
            if zones[1 - who].ended == Some(along) && zones[who].begun.is_some() {
                account.carry(if who == 0 { 1.0 } else { -1.0 });
            }
        }
        let grown = next - debt;
        // Who falls back now, and why.
        let who = usize::from(grown < 0.0);
        let look = |places: &[Spot], what: &dyn Fn(&Moment) -> bool| {
            let to = (i + WINDOW + 2).min(count);
            places[i.saturating_sub(WINDOW + 1)..to]
                .iter()
                .any(|place| what(&place.did))
        };
        let (a, b) = if who == 0 {
            (&mine, &theirs)
        } else {
            (&theirs, &mine)
        };
        let (part, _) = course.find(along);
        let cause = {
            let (x, y) = (now[who], now[1 - who]);
            let hurt = |sign: f32| look(a, &|did| did.lost * sign > 0.5);
            if look(a, &|did| did.back) {
                Cause::Back
            } else if hurt(1.0) {
                Cause::High
            } else if hurt(-1.0) {
                Cause::Low
            } else if y.pushed && !x.pushed {
                let reach = (build::BOOST_TIME * 90.0 / STRIDE) as usize;
                let near = &a[i.saturating_sub(reach)..(i + 16).min(count)];
                let missed = near.iter().find_map(|place| place.did.missed);
                Cause::Pad(missed.unwrap_or_default())
            } else if look(a, &|did| did.knocked) && !look(b, &|did| did.knocked) {
                Cause::Rail
            } else if x.air || y.air {
                Cause::Air
            } else if x.brake {
                let ice = course.parts[part].surface == Surface::Ice;
                match (zones[who].begun, zones[1 - who].begun) {
                    _ if ice && !y.brake => Cause::OnIce,
                    (Some(own), Some(other)) if own > other + 4.0 => Cause::Late,
                    _ if !y.brake && zones[1 - who].begun.is_some() => Cause::Slow,
                    _ => Cause::Early,
                }
            } else if x.slides && !y.slides {
                Cause::Slide
            } else if !x.gas && y.gas {
                Cause::Gas
            } else {
                Cause::Line
            }
        };
        let place = place(course, cause, part);
        account.owe(debt, next, cause, place, along);
        debt = next;
        if (from..to).contains(&along) {
            let time = mine[i + 1].tick - mine[i].tick - theirs[i + 1].tick + theirs[i].tick;
            account.pay(time * crate::TICK, part, along);
        }
    }
    account
        .losses
        .sort_by(|a, b| b.time.abs().total_cmp(&a.time.abs()));
    account.losses
}

/// The part that a cause belongs to, seen from where it was felt: the pad behind the car, the jump it
/// came from, the bend ahead that it braked for.
fn place(course: &Course, cause: Cause, part: usize) -> usize {
    const NEAR: usize = 3;
    let parts = &course.parts;
    let is = |part: usize, names: &[&str]| {
        let id = parts[part].piece().id.as_str();
        names.iter().any(|name| id.starts_with(name))
    };
    let behind = |names: &[&str]| {
        let mut near = (part.saturating_sub(NEAR)..=part).rev();
        near.find(|&part| is(part, names))
    };
    let found = match cause {
        Cause::Pad(_) => behind(&["boost"]),
        Cause::High | Cause::Low | Cause::Air => behind(&["jump", "drop", "hump"]),
        Cause::Early | Cause::Late | Cause::OnIce | Cause::Slow => {
            let idle = ["straight", "gate", "boost", "start", "finish"];
            (part..parts.len().min(part + NEAR)).find(|&part| !is(part, &idle))
        }
        _ => None,
    };
    found.unwrap_or(part)
}

/// Where somebody brakes for a bend: from the first touch until shortly after the last.
#[derive(Clone, Copy, Debug, Default)]
struct Zone {
    begun: Option<f32>,
    last: f32,
    ended: Option<f32>,
}

impl Zone {
    /// Who lets go of the brake for longer than this (metres) is done with it.
    const GAP: f32 = 24.0;

    fn step(&mut self, brakes: bool, along: f32) {
        self.ended = None;
        if brakes {
            self.begun = self.begun.or(Some(along));
            self.last = along;
        } else if self.begun.is_some() {
            if along - self.last <= STRIDE {
                self.ended = Some(along);
            }
            if along - self.last > Self::GAP {
                self.begun = None;
            }
        }
    }
}

/// The debt's owners and what they paid.
#[derive(Default)]
struct Account {
    owners: Vec<(Cause, usize, f32, f32)>,
    losses: Vec<Loss>,
}

impl Account {
    fn owe(&mut self, before: f32, now: f32, cause: Cause, part: usize, along: f32) {
        // Through nothing: the old owners are quit.
        let kept = if before * now <= 0.0 {
            0.0
        } else {
            now / before
        };
        if kept < 1.0 {
            for owner in &mut self.owners {
                owner.3 *= kept;
            }
            self.owners.retain(|owner| owner.3.abs() > 0.05);
            if kept > 0.0 {
                return;
            }
        }
        let grown = if kept > 1.0 { now - before } else { now };
        let known = self.owners.iter_mut().find(|o| (o.0, o.1) == (cause, part));
        match known {
            Some(owner) => owner.3 += grown,
            None => self.owners.push((cause, part, along, grown)),
        }
    }

    /// What was owed to early brakes is now owed to less speed in the bend.
    fn carry(&mut self, sign: f32) {
        for owner in &mut self.owners {
            if owner.0 == Cause::Early && owner.3 * sign > 0.0 {
                owner.0 = Cause::Slow;
            }
        }
    }

    fn pay(&mut self, time: f32, part: usize, along: f32) {
        let all: f32 = self.owners.iter().map(|owner| owner.3).sum();
        if all.abs() < NOTHING {
            self.book(Cause::Line, part, along, time);
            return;
        }
        for (cause, part, along, share) in std::mem::take(&mut self.owners) {
            self.book(cause, part, along, time * share / all);
            self.owners.push((cause, part, along, share));
        }
    }

    fn book(&mut self, cause: Cause, part: usize, along: f32, time: f32) {
        let mut known = self.losses.iter_mut();
        match known.find(|loss| (loss.cause, loss.part) == (cause, part)) {
            Some(loss) => loss.time += time,
            None => self.losses.push(Loss {
                cause,
                part,
                along,
                time,
            }),
        }
    }
}
