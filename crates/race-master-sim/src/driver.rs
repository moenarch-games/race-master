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
use crate::track::Course;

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
}

/// From the slowest to the fastest: the ghosts and the medals.
pub const SKILLS: [Skill; 3] = [
    Skill {
        name: "Bronze",
        grip: 0.42,
        width: 0.3,
        most: 44.0,
    },
    Skill {
        name: "Silver",
        grip: 0.62,
        width: 0.6,
        most: 58.0,
    },
    Skill {
        name: "Gold",
        grip: 0.82,
        width: 0.8,
        most: 100.0,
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
    /// On a pad, or just off one.
    pushed: bool,
}

/// See the module.
#[derive(Clone, Debug)]
pub struct Line {
    pub places: Vec<Place>,
}

impl Line {
    /// The line of `skill` over `course`, for a car that comes to its start at `speed`.
    #[must_use]
    pub fn new(course: &Course, skill: &Skill, speed: f32) -> Self {
        Self::varied(course, &|_| *skill, speed)
    }

    /// The line of somebody who drives as well as `skill` says at each metre along the course: how a
    /// search tries a braver or a more careful way through one place.
    #[must_use]
    pub fn varied(course: &Course, skill: &dyn Fn(f32) -> Skill, speed: f32) -> Self {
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
            let near = |pad: &&crate::piece::Pad| (pad.from - 10.0..pad.to + 2.0).contains(&inside);
            if let Some(pad) = piece.pads.iter().find(near) {
                most = most.min((pad.half - 0.6).max(0.2));
            }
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
                // On dirt everybody leaves a little more.
                mu: part.surface.grip().mu
                    * if part.surface == Surface::Dirt {
                        0.8
                    } else {
                        1.0
                    },
                pushed: false,
            });
        }
        // A pad pushes on for a while.
        let push = (build::BOOST_TIME * 60.0 / SPACING) as usize;
        for (index, part) in course.parts.iter().enumerate() {
            for pad in &part.piece().pads {
                let from = ((course.begins[index] + pad.from) / SPACING) as usize;
                let to = ((course.begins[index] + pad.to) / SPACING) as usize + push;
                for place in places.iter_mut().take(to).skip(from) {
                    place.pushed = true;
                }
            }
        }
        let mut line = Self { places };
        line.smooth(&room);
        line.bends();
        line.limits(&skills);
        line.expect(speed);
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
                let speeds = || (10..100).map(|v| v as f32);
                let least = speeds().find(|&v| self.lands(lip, v)).unwrap_or(90.0) + 2.0;
                let most = speeds().rev().find(|&v| self.lands(lip, v)).unwrap_or(90.0);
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
                if holds && press(v) > 0.5 || press(v) <= 0.5 && self.lands(i, v) {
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
            let brake = if here.paved && next.paved && !down {
                let pushed = if here.pushed { build::BOOST } else { 0.0 };
                left.min(build::BRAKES * 0.82) - pushed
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

    /// Whether a car that leaves the road at `i` with `speed` comes down on a road that goes on
    /// straight.
    fn lands(&self, i: usize, speed: f32) -> bool {
        const DT: f32 = 0.05;
        // Off a banked road and onto one it would come down askew.
        let level = |place: &Place| place.right.1.abs() < 0.12;
        if !level(&self.places[i]) {
            return false;
        }
        let mut at = self.places[i].at;
        let mut velocity = self.ahead(i) * speed;
        let mut under = i;
        let mut over_nothing = false;
        for _ in 0..80 {
            velocity.1 -= G * DT;
            at += velocity * DT;
            while under + 1 < self.places.len()
                && (at - self.places[under].at).dot(self.ahead(under)) > SPACING
            {
                under += 1;
            }
            if under < i + 2 {
                continue;
            }
            let place = &self.places[under];
            let off = at - place.at;
            if off.dot(place.right).abs() > 2.5 {
                return false;
            }
            if !place.paved {
                over_nothing = true;
                continue;
            }
            if std::mem::take(&mut over_nothing) && off.dot(place.up) < 0.1 {
                // Against the edge on the other side.
                return false;
            }
            if off.dot(place.up) < 0.0 {
                // Beyond the end there is no road.
                if under + 1 == self.places.len() {
                    return false;
                }
                if velocity.unit().dot(place.up) < -0.42 {
                    return false;
                }
                let clear = under + (speed * 0.8 / SPACING) as usize;
                let clear = &self.places[under..clear.min(self.places.len())];
                let beside = self.places[i].offset;
                return clear.iter().all(|p| {
                    let ahead = (p.offset - beside).abs() < 1.0;
                    p.paved && level(p) && ahead && (p.bend * speed * speed).abs() < 9.0
                });
            }
        }
        false
    }

    /// How fast a car gets along the line.
    fn expect(&mut self, speed: f32) {
        let mut v = speed;
        for i in 0..self.places.len() {
            let slope = self.ahead(i).1;
            let place = &mut self.places[i];
            let push = if place.paved {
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
            // Hands still: the car comes down as it left.
            return Controls::new(0.0, 1.0, 0.0);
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
}
