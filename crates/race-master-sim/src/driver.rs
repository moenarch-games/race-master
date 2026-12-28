//! The machine driver. It drives by [`Controls`], like a player, in the same car on the same road:
//! its runs prove that a track can be driven, are the ghosts and give the medal times.
//!
//! Before the start it draws a line over the road and works out how fast each part of it can be
//! taken, and how fast it must be: a loop driven too slowly drops the car. On the way it looks ahead
//! on that line and steers, brakes and accelerates towards it.

use crate::car::{Car, Controls, Motion, build};
use crate::math::{Vector, between};
use crate::piece::Role;
use crate::surface::Surface;
use crate::track::{Course, Push, Side};

/// Metres between the places of a line.
pub const SPACING: f32 = 2.0;
const G: f32 = crate::GRAVITY;

/// How well somebody drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skill {
    pub name: &'static str,
    /// Share of the grip they use in bends and under brakes.
    pub grip: f32,
    /// Share of the road's width they use.
    pub width: f32,
    /// Fastest they dare (m/s).
    pub most: f32,
    /// Whether they leave their way for a pad at the side where that is worth it, and one in the
    /// middle alone where it is not.
    pub brave: bool,
    /// Whether they fly: come down early or late as the road wants it, with the nose at its angle.
    /// The others keep their foot on the gas.
    pub flies: bool,
    /// The share of the road's width that they leave free on one side: on the left above nothing, on
    /// the right below.
    pub lean: f32,
    /// Seconds of straight road they want behind a leap.
    pub clear: f32,
}

/// What somebody does in the air until it is time to bring the nose to the road's angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hand {
    Dive,
    Still,
    Glide,
}

impl Hand {
    /// Where it holds the nose over the way the car flies (radians).
    fn nose(self) -> f32 {
        match self {
            Self::Dive => -build::NOSE_DOWN,
            Self::Still => 0.0,
            Self::Glide => build::NOSE_UP,
        }
    }
}

/// How a flight ends.
#[derive(Clone, Copy, Debug)]
struct Down {
    /// The place on the line, and the seconds to it.
    place: usize,
    after: f32,
    /// How steeply the car then flies against how steeply the road goes, both upwards (radians).
    flight: f32,
    road: f32,
    /// What it costs whoever does not bring the nose to the road (m/s).
    lost: f32,
    /// Whether the road goes on straight there.
    clear: bool,
}

/// What somebody does about a pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Drives as if it were not there.
    Pass,
    /// Goes over it, straight.
    Take,
    /// Comes to it from the side and has it under an axle for its first metres only, or for its last:
    /// that is enough for its push, if the car is straight there.
    ClipIn,
    ClipOut,
}

/// Seconds of straight road that somebody who does not know the track wants behind a leap.
const CLEAR: f32 = 0.8;

/// From the slowest to the fastest: the ghosts and the medals.
pub const SKILLS: [Skill; 3] = [
    Skill {
        name: "Bronze",
        grip: 0.42,
        width: 0.3,
        most: 44.0,
        brave: false,
        flies: false,
        lean: 0.0,
        clear: CLEAR,
    },
    Skill {
        name: "Silver",
        grip: 0.62,
        width: 0.6,
        most: 58.0,
        brave: false,
        flies: false,
        lean: 0.0,
        clear: CLEAR,
    },
    Skill {
        name: "Gold",
        grip: 0.82,
        width: 0.8,
        most: 100.0,
        brave: true,
        flies: true,
        lean: 0.0,
        clear: CLEAR,
    },
];

/// A place on the line.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: Vector,
    pub right: Vector,
    pub up: Vector,
    /// Metres to the right of the road's middle.
    pub offset: f32,
    /// How the line bends in the road and away from it (1/m).
    pub bend: f32,
    pub lift: f32,
    /// The fastest the driver goes here, the slowest at which the car still holds on, and how fast
    /// it will be (m/s).
    pub most: f32,
    pub least: f32,
    pub expected: f32,
    paved: bool,
    mu: f32,
    /// On a pad that the line crosses as it wants to be crossed, or just off one.
    pushed: bool,
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Line {
    pub places: Vec<Place>,
    /// What it does about each pad of the course.
    pub aims: Vec<Aim>,
}

/// Off the middle of a pad a line may go this far, and it goes straight from here before it on (m).
const ON_PAD: f32 = 1.0;
const BEFORE_PAD: f32 = 8.0;
/// Who only clips a pad is on it for so many metres, and its middle so far inside the edge.
const CLIP: f32 = 6.0;
const ON_EDGE: f32 = build::TRACK + 0.35;
/// A pad at the side has to be worth this much (seconds): less is not sure.
const WORTH: f32 = 0.05;
/// Less grip than this is ice, with what everybody leaves on it.
const SLICK: f32 = 0.5;

/// Whether the road lies level across there.
fn level(place: &Place) -> bool {
    place.right.1.abs() < 0.12
}

impl Line {
    /// The line of `skill` over `course`, for a car that comes to its start at `speed`.
    #[must_use]
    pub fn new(course: &Course, skill: &Skill, speed: f32) -> Self {
        let pads = course.pads();
        let aims = pads.iter().map(|&(_, side)| match side {
            Side::Middle => Aim::Take,
            Side::Left | Side::Right => Aim::Pass,
        });
        let mut aims: Vec<Aim> = aims.collect();
        let mut best = Self::varied(course, &|_| *skill, &aims, speed);
        if !skill.brave {
            return best;
        }
        for i in 0..pads.len() {
            let before = aims[i];
            aims[i] = match before {
                Aim::Pass => Aim::Take,
                _ => Aim::Pass,
            };
            let line = Self::varied(course, &|_| *skill, &aims, speed);
            if line.too_slow().is_none() && line.time() + WORTH < best.time() {
                best = line;
            } else {
                aims[i] = before;
            }
        }
        best
    }

    /// The line of somebody who drives as well as `skill` says at each metre along the course: how a
    /// search tries a braver or a more careful way through one place.
    #[must_use]
    pub fn varied(course: &Course, skill: &dyn Fn(f32) -> Skill, aims: &[Aim], speed: f32) -> Self {
        let pads = course.pads();
        let count = (course.length / SPACING) as usize + 1;
        let mut places = Vec::with_capacity(count);
        // Between which offsets the car's middle may be.
        let mut room = Vec::with_capacity(count);
        let skills: Vec<Skill> = (0..count).map(|i| skill(i as f32 * SPACING)).collect();
        for (i, skill) in skills.iter().enumerate() {
            let along = i as f32 * SPACING;
            let frame = course.at(along);
            let (index, inside) = course.find(along);
            let part = &course.parts[index];
            let piece = part.piece();
            let mut most = ((frame.half - 1.25) * skill.width).max(0.0);
            // Where the road turns over to a bank, its edges rise and fall under a car.
            let lean = |along: f32| course.at(along.clamp(0.0, course.length)).right().1;
            let turns = (lean(along + 8.0) - lean(along - 8.0)).abs();
            most /= 1.0 + 3.5 * turns;
            if piece.deck.len() > 1 || !piece.paved(inside) {
                most = most.min(1.0);
            }
            let mut sides = [-most, most];
            for block in &piece.blocks {
                let [x, y, z] = block.centre;
                let own = piece.beside(Vector(x, y, z), inside);
                let reach = block.size[2].max(block.size[0]) / 2.0 + 5.0;
                if (own.along - inside).abs() > reach || piece.role == Role::Finish {
                    continue;
                }
                let side = (Vector(x, y, z) - own.at).dot(own.right());
                let half = block.size[0] / 2.0 + 1.8;
                if side > 0.0 {
                    sides[1] = sides[1].min(side - half);
                } else {
                    sides[0] = sides[0].max(side + half);
                }
            }
            if sides[0] > sides[1] {
                // One end is the block's: that one counts.
                let hard = if sides[0] > -most { sides[0] } else { sides[1] };
                sides = [hard; 2];
            }
            let free = (sides[1] - sides[0]) * skill.lean.abs();
            if skill.lean > 0.0 {
                sides[0] += free;
            } else if skill.lean < 0.0 {
                sides[1] -= free;
            }
            let near = pads.iter().zip(aims).find_map(|((pad, _), aim)| {
                let (from, to, off) = match aim {
                    Aim::Pass => return None,
                    Aim::Take => (pad.from - BEFORE_PAD, pad.to + 2.0, ON_PAD),
                    Aim::ClipIn => (pad.from - 2.0, pad.from + CLIP, pad.half - ON_EDGE),
                    Aim::ClipOut => (pad.to - CLIP, pad.to + 2.0, pad.half - ON_EDGE),
                };
                (from..to).contains(&along).then_some((pad, off))
            });
            if let Some((pad, off)) = near {
                sides = [pad.middle - off, pad.middle + off];
            }
            room.push(sides);
            places.push(Place {
                at: frame.at,
                right: frame.right(),
                up: frame.up,
                offset: 0.0,
                bend: 0.0,
                lift: 0.0,
                most: 100.0,
                least: 0.0,
                expected: 0.0,
                paved: piece.paved(inside),
                // On loose ground everybody leaves a little more, and on ice more still.
                mu: part.surface.grip().mu
                    * match part.surface {
                        Surface::Tarmac => 1.0,
                        Surface::Dirt => 0.8,
                        Surface::Ice => 0.7,
                    },
                pushed: false,
            });
        }
        let mut line = Self {
            places,
            aims: aims.to_vec(),
        };
        line.smooth(&room);
        line.bends();
        // A pad pushes on for a while.
        let push = (build::BOOST_TIME * 60.0 / SPACING) as usize;
        for ((pad, _), aim) in pads.iter().zip(aims) {
            // Whoever clips a pad uses more of the angle at which it still pushes.
            let askew = if matches!(aim, Aim::ClipIn | Aim::ClipOut) {
                0.125
            } else {
                0.10
            };
            let (from, to) = ((pad.from / SPACING) as usize, (pad.to / SPACING) as usize);
            let caught = (from..to.min(line.places.len())).find(|&i| line.meets(i, pad, askew));
            for place in line
                .places
                .iter_mut()
                .take(to + push)
                .skip(caught.unwrap_or(to + push))
            {
                place.pushed = true;
            }
        }
        line.limits(&skills);
        line.expect(speed, &skills);
        line
    }

    /// Moves every place to where the line would bend as its neighbours do, in the road only; far
    /// neighbours first, for the long sweeps.
    fn smooth(&mut self, room: &[[f32; 2]]) {
        let places = &mut self.places;
        let middles: Vec<Vector> = places.iter().map(|place| place.at).collect();
        for (stride, rounds) in [(12, 50), (6, 50), (3, 50), (1, 30)] {
            for _ in 0..rounds {
                for i in 2 * stride..places.len().saturating_sub(2 * stride) {
                    let (a, b) = (places[i - 2 * stride].at, places[i - stride].at);
                    let (c, d) = (places[i + stride].at, places[i + 2 * stride].at);
                    let to = ((b + c) * 4.0 - a - d) * (1.0 / 6.0);
                    let place = &mut places[i];
                    let wanted = place.offset + (to - place.at).dot(place.right) * 0.7;
                    place.offset = wanted.clamp(room[i][0], room[i][1]);
                    place.at = middles[i] + place.right * place.offset;
                }
            }
        }
    }

    fn bends(&mut self) {
        const REACH: usize = 2;
        for i in REACH..self.places.len().saturating_sub(REACH) {
            let (a, b, c) = (
                self.places[i - REACH].at,
                self.places[i].at,
                self.places[i + REACH].at,
            );
            let (into, out) = (b - a, c - b);
            let bent = (out.unit() - into.unit()) * (2.0 / (into.length() + out.length()));
            let place = &mut self.places[i];
            place.bend = bent.dot(place.right);
            place.lift = bent.dot(place.up);
        }
    }

    /// Whether a car on the line at `i` meets `pad` as the pad wants it, with something to spare.
    fn meets(&self, i: usize, pad: &Push, most: f32) -> bool {
        const TRACK: f32 = build::TRACK;
        let place = &self.places[i];
        // The line's way out of the road's own: by how much the offset grows along it.
        let next = &self.places[(i + 1).min(self.places.len() - 1)];
        let askew = (next.offset - place.offset) / SPACING;
        pad.under(place.offset - TRACK) && pad.under(place.offset + TRACK) && askew.abs() < most
    }

    /// The way the line goes at `i`.
    fn ahead(&self, i: usize) -> Vector {
        let i = i.min(self.places.len() - 2);
        (self.places[i + 1].at - self.places[i].at).unit()
    }

    fn limits(&mut self, skills: &[Skill]) {
        let count = self.places.len();
        for i in 0..count {
            let (place, skill) = (self.places[i], skills[i]);
            if !place.paved {
                continue;
            }
            // What the road carries, and what the tyres have to hold sideways.
            let press = |v: f32| v * v * (place.lift + build::DOWNFORCE) + G * place.up.1;
            let aside = |v: f32| (v * v * place.bend + G * place.right.1).abs();
            // Steeper than a wall: there it takes speed.
            if place.up.1 < 0.6 {
                let mut v: f32 = 8.0;
                while v < 90.0 && aside(v) > 0.75 * place.mu * press(v) - 1.0 {
                    v += 1.0;
                }
                self.places[i].least = v;
            }
            // Before a gap: fast enough to come over it, and not farther than the road goes.
            let gap = (i + 1..count.min(i + 4)).find(|&next| !self.places[next].paved);
            if let Some(gap) = gap {
                let lip = gap - 1;
                let lands = |v: f32| self.lands(lip, v, &skill).is_some();
                let mut speeds = (10..100).map(|v| v as f32);
                let first = speeds.find(|&v| lands(v)).unwrap_or(90.0);
                // From there on up, but not over a speed that comes down where nobody can go on.
                let most = speeds.take_while(|&v| lands(v)).last().unwrap_or(first);
                let least = first + 2.0;
                let place = &mut self.places[i];
                place.least = least;
                place.most = most.max(least);
                continue;
            }
            let mut v = 100.0;
            while v > 8.0 {
                let holds = aside(v) <= skill.grip * place.mu * press(v);
                // Harder than this the car sits down on its belly.
                let holds = holds && press(v) < 240.0;
                let flies = press(v) <= 0.5;
                if holds && !flies || flies && self.lands(i, v, &skill).is_some() {
                    break;
                }
                v *= 0.97;
            }
            self.places[i].most = v;
        }
        // Up to speed before a loop, and braking in time for a bend.
        for i in (0..count - 1).rev() {
            let (here, next) = (self.places[i], self.places[i + 1]);
            let slope = self.ahead(i).1;
            let gain = |v: f32| build::PUSH.min(build::POWER / v.max(1.0)) - build::DRAG * v * v;
            let v = next.least;
            let before = v * v - 2.0 * (gain(v) * 0.9 - slope * G) * SPACING;
            let least = here.least.max(before.max(0.0).sqrt() - 0.002);
            let v = next.most;
            let press = v * v * (here.lift + build::DOWNFORCE) + G * here.up.1;
            let held = v * v * here.bend.abs();
            let grip = here.mu * press.max(0.0) * skills[i].grip;
            let left = (grip * grip - held * held).max(0.0).sqrt();
            // Just down from a jump the wheels still dance.
            let down = self.places[i.saturating_sub(12)..i]
                .iter()
                .any(|place| !place.paved);
            // Too fast onto ice cannot be made good there, so the last stretch before it keeps some
            // of the brakes in hand.
            let slick = |place: &Place| place.mu < SLICK;
            let ice = !slick(&here) && self.places[i..count.min(i + 12)].iter().any(slick);
            let share = if ice { 0.6 } else { 0.82 };
            let brake = if here.paved && next.paved && !down {
                let pushed = if here.pushed { build::BOOST } else { 0.0 };
                left.min(build::BRAKES * share) - pushed
            } else {
                0.0
            };
            let most = (v * v + 2.0 * (brake + slope * G).max(-20.0) * SPACING)
                .max(16.0)
                .sqrt();
            let place = &mut self.places[i];
            place.least = least;
            place.most = place.most.min(most);
        }
        // Nobody dares more than they dare, but for what cannot be done slower.
        // After it they slow down again, on the road and not on the ramp.
        let mut dared: f32 = 0.0;
        for (place, skill) in self.places.iter_mut().zip(skills) {
            let slower = if place.paved { dared - 0.6 } else { dared };
            dared = skill.most.max(place.least + 2.0).max(slower);
            place.most = place.most.min(dared);
        }
    }

    /// Where a car that leaves the road at `i` with `speed` comes down, if that is on a road that goes
    /// on straight: as early as somebody who flies can, or with the foot on the gas.
    fn lands(&self, i: usize, speed: f32, skill: &Skill) -> Option<Down> {
        // Off a banked road it would come down askew.
        if !level(&self.places[i]) {
            return None;
        }
        let velocity = self.ahead(i) * speed;
        let nose = velocity.unit().1;
        let (_, down) = self.hand(i, self.places[i].at, velocity, nose, skill)?;
        down.clear.then_some(down)
    }

    /// The hand that brings a car down soonest where it can go on, or on a road at least, and where
    /// that is.
    fn hand(
        &self,
        i: usize,
        at: Vector,
        velocity: Vector,
        nose: f32,
        skill: &Skill,
    ) -> Option<(Hand, Down)> {
        let hands = [Hand::Dive, Hand::Still, Hand::Glide];
        let hands = &hands[if skill.flies { 0 } else { 2 }..];
        let mut any = None;
        for &hand in hands {
            if let Some(down) = self.fly(i, at, velocity, (nose, hand), skill.clear) {
                if down.clear {
                    return Some((hand, down));
                }
                any = any.or(Some((hand, down)));
            }
        }
        any
    }

    /// Follows a car through the air from `at`, near the place `i`, its nose `nose` above level
    /// (radians).
    fn fly(
        &self,
        i: usize,
        mut at: Vector,
        mut velocity: Vector,
        (mut nose, hand): (f32, Hand),
        clear: f32,
    ) -> Option<Down> {
        const DT: f32 = 0.04;
        let from = at;
        let mut under = i;
        let mut over_nothing = false;
        for step in 1..=100 {
            let speed = velocity.length();
            let flight = velocity.1 / speed.max(1.0);
            nose += build::NOSE_RATE * (flight + hand.nose() - nose) * DT;
            let carried = build::GLIDE * speed * speed * libm::sinf(nose - flight);
            velocity = velocity * (1.0 - build::DRAG * speed * DT);
            velocity.1 += (carried - G) * DT;
            at += velocity * DT;
            while under + 1 < self.places.len()
                && (at - self.places[under].at).dot(self.ahead(under)) > SPACING
            {
                under += 1;
            }
            if under < i + 2 && (at - from).length() < 2.0 * SPACING {
                continue;
            }
            let place = &self.places[under];
            let off = at - place.at;
            if off.dot(place.right).abs() > 2.5 {
                return None;
            }
            if !place.paved {
                over_nothing = true;
                continue;
            }
            let over = off.dot(place.up);
            if std::mem::take(&mut over_nothing) && over < 0.1 {
                // Against the edge on the other side.
                return None;
            }
            if over >= 0.0 {
                continue;
            }
            let falls = -velocity.dot(place.up);
            // Beyond the end there is no road, and none can be met that steeply.
            if under + 1 == self.places.len() || falls > 0.42 * speed {
                return None;
            }
            let clear = under + (speed * clear / SPACING) as usize;
            let clear = &self.places[under..clear.min(self.places.len())];
            let beside = self.places[i].offset;
            let clear = clear.iter().all(|p| {
                let ahead = (p.offset - beside).abs() < 1.0;
                p.paved && level(p) && ahead && (p.bend * speed * speed).abs() < 9.0
            });
            let road = self.ahead(under).1;
            return Some(Down {
                place: under,
                after: step as f32 * DT,
                flight: velocity.1 / speed.max(1.0),
                road,
                lost: falls * build::slap(nose - road),
                clear,
            });
        }
        None
    }

    /// How fast a car gets along the line.
    fn expect(&mut self, speed: f32, skills: &[Skill]) {
        let mut v = speed;
        // It is in the air up to here: no engine, no pad.
        let mut down = 0;
        // What the landing will cost (m/s).
        let mut lost = 0.0;
        // It flew over the pad whose push would be felt here.
        let mut missed = false;
        for i in 0..self.places.len() {
            let slope = self.ahead(i).1;
            let place = self.places[i];
            let crest =
                place.paved && v * v * (place.lift + build::DOWNFORCE) + G * place.up.1 < 0.0;
            let edge = place.paved && self.places.get(i + 1).is_some_and(|next| !next.paved);
            if i >= down && (crest || edge) {
                let skill = &skills[i];
                if let Some(new) = self.lands(i, v, skill) {
                    down = new.place;
                    lost = if skill.flies { 0.0 } else { new.lost };
                }
            }
            if i >= down {
                v = (v - std::mem::take(&mut lost)).max(1.0);
            }
            let place = &mut self.places[i];
            missed = place.pushed && (missed || i < down);
            place.pushed &= !missed;
            let push = if place.paved && i >= down {
                let boost = if place.pushed { build::BOOST } else { 0.0 };
                (place.mu * 9.0).min(build::PUSH.min(build::POWER / v.max(1.0))) * 0.95 + boost
            } else {
                0.0
            };
            let gain = push - build::DRAG * v * v - slope * G;
            v = (v * v + 2.0 * gain * SPACING)
                .max(1.0)
                .sqrt()
                .min(place.most);
            place.expected = v;
        }
    }

    /// The first place the car would reach too slowly, in metres along the course.
    #[must_use]
    pub fn too_slow(&self) -> Option<f32> {
        let short = |place: &Place| place.expected < place.least - 0.5;
        let i = self.places.iter().position(short)?;
        Some(i as f32 * SPACING)
    }

    /// How fast the car will be at `along`.
    #[must_use]
    pub fn expected(&self, along: f32) -> f32 {
        self.places[self.at(along).0].expected
    }

    /// Seconds to `along` as expected.
    #[must_use]
    pub fn time(&self) -> f32 {
        self.places
            .iter()
            .map(|place| SPACING / place.expected.max(3.0))
            .sum()
    }

    fn at(&self, along: f32) -> (usize, f32) {
        let at = (along / SPACING).clamp(0.0, (self.places.len() - 2) as f32);
        (at as usize, at - (at as usize) as f32)
    }

    #[must_use]
    pub fn place(&self, along: f32) -> Vector {
        let (i, share) = self.at(along);
        between(self.places[i].at, self.places[i + 1].at, share)
    }

    #[must_use]
    pub fn speed(&self, along: f32) -> f32 {
        self.places[self.at(along).0].most
    }
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Driver {
    pub line: Line,
    pub skill: Skill,
}

impl Driver {
    #[must_use]
    pub fn new(course: &Course, skill: Skill) -> Self {
        Self {
            line: Line::new(course, &skill, 0.0),
            skill,
        }
    }

    /// What it does this tick.
    #[must_use]
    pub fn drive(&self, car: &Car, motion: &Motion) -> Controls {
        let speed = motion.speed();
        if car.flying() {
            return self.flight(car, motion);
        }
        let along = car.along;
        let to = self.line.place(along + 4.0 + speed * 0.22) - motion.position;
        let (ahead, right) = (to.dot(motion.ahead()), to.dot(motion.right()));
        // The bend that leads from the way it goes to the place ahead.
        let off = libm::atan2f(right, ahead) - if speed > 3.0 { motion.drift() } else { 0.0 };
        let flat = (ahead * ahead + right * right).sqrt().max(2.0);
        let bend = 2.0 * libm::sinf(off.clamp(-1.4, 1.4)) / flat;
        let steer = car.asks(motion, bend);

        let wanted = self.line.speed(along + 1.0 + speed * 0.06);
        let over = speed - wanted;
        let mut throttle = (0.5 - over * 0.6).clamp(0.0, 1.0);
        // Sideways it does not floor it.
        let sideways = (motion.drift().abs() - 0.25).max(0.0);
        throttle *= (1.0 - sideways * 1.5).clamp(0.3, 1.0);
        let brake = ((over - 0.5) * 0.35).clamp(0.0, 1.0);
        if brake > 0.0 {
            throttle = 0.0;
        }
        Controls::new(steer, throttle, brake)
    }

    /// What it does in the air: comes down as soon as the road allows, and brings the nose to the
    /// road's angle just in time.
    fn flight(&self, car: &Car, motion: &Motion) -> Controls {
        let foot = |nose: f32| {
            let (up, down) = (nose / build::NOSE_UP, -nose / build::NOSE_DOWN);
            Controls::new(0.0, up, down)
        };
        if !self.skill.flies {
            return foot(build::NOSE_UP);
        }
        let line = &self.line;
        let (mut i, _) = line.at(car.along);
        while i + 2 < line.places.len()
            && (motion.position - line.places[i].at).dot(line.ahead(i)) > SPACING
        {
            i += 1;
        }
        let (nose, flight) = (motion.ahead().1, motion.velocity.unit().1);
        let Some((hand, down)) = line.hand(i, motion.position, motion.velocity, nose, &self.skill)
        else {
            return foot(build::NOSE_UP);
        };
        // The nose nears where it is held by the same share in every moment, and lags behind a flight
        // that sinks: held there from now on, it is at the road's angle in time.
        let left = libm::expf(-build::NOSE_RATE * down.after);
        let lag = G / (motion.speed().max(8.0) * build::NOSE_RATE);
        let hold =
            (down.road - down.flight - (nose - flight) * left) / (1.0 - left).max(0.05) - lag;
        let late = hold > 0.85 * build::NOSE_UP || hold < -0.85 * build::NOSE_DOWN;
        if late || hand == Hand::Still && down.after < 0.5 || down.after < 0.2 {
            foot(hold)
        } else {
            foot(hand.nose())
        }
    }
}
