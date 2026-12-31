//! Where the rocks and plants of a land stand. Not strewn evenly: a landmark where the road turns, so
//! that a driver steers by it, great rocks with their rubble along the way, all split in the same
//! direction as one mountain's are, thick in one stretch and open in the next.

use crate::land::{Land, Stone};
use crate::models::vec3;
use crate::shape::Dice;
use noise_kernels::{Permutation, simplex2};
use race_master_sim::math::Vector;
use race_master_sim::track::Placed;
use render_engine::glam::{IVec2, Vec2};
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};

/// A stone of the land, and where it stands.
pub struct Put<'a> {
    pub stone: &'a Stone,
    pub at: Vec2,
    pub turn: f32,
    pub scale: f32,
    /// Whether it stands so near to the road that somebody sees its shadow.
    pub casts: bool,
}

/// Which cells near the road are taken, and where the track lies.
#[derive(Clone)]
pub struct Room {
    taken: HashSet<IVec2>,
    /// Places on the road, 4 m apart.
    road: Vec<Vec2>,
    /// What was put up, and how wide it is.
    stood: Vec<(Vec2, f32)>,
    pub middle: Vec2,
    pub reach: f32,
}

impl Room {
    const CELL: f32 = 16.0;

    pub fn of(parts: &[Placed]) -> Self {
        let mut taken = HashSet::new();
        let mut road = Vec::new();
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for part in parts {
            let piece = part.piece();
            let mut along = 0.0;
            while along < piece.length {
                let at = vec3(part.frame(piece.at(along)).at);
                let at = Vec2::new(at.x, at.z);
                (low, high) = (low.min(at), high.max(at));
                road.push(at);
                taken.insert((at / Self::CELL).round().as_ivec2());
                along += 4.0;
            }
        }
        if parts.is_empty() {
            return Self::open();
        }
        Self {
            taken,
            road,
            stood: Vec::new(),
            middle: (low + high) / 2.0,
            reach: ((high - low) / 2.0).length(),
        }
    }

    /// Nothing but sea, for [`Coast::Open`].
    pub fn open() -> Self {
        Self {
            taken: HashSet::new(),
            road: Vec::new(),
            stood: Vec::new(),
            middle: Vec2::ZERO,
            reach: 420.0,
        }
    }

    /// Whether a thing of this radius is clear of the road.
    pub fn free(&self, at: Vec2, radius: f32) -> bool {
        // The road is 14 m wide.
        let clear = radius + 10.0 + Self::CELL / 2.0;
        let cells = (clear / Self::CELL).ceil() as i32;
        let cell = (at / Self::CELL).round().as_ivec2();
        (-cells..=cells).all(|x| {
            (-cells..=cells).all(|y| {
                let near = cell + IVec2::new(x, y);
                let away = (near.as_vec2() * Self::CELL - at).length();
                away > clear || !self.taken.contains(&near)
            })
        })
    }

    /// Whether a thing so long and wide, turned like this, leaves the road and so much beside it free.
    pub fn beside(&self, at: Vec2, half: Vec2, turn: f32, space: f32) -> bool {
        let turn = Vec2::from_angle(turn);
        self.road.iter().all(|road| {
            let out = (turn.rotate(*road - at).abs() - half).max(Vec2::ZERO);
            out.length() > 7.0 + space
        })
    }

    /// How far it is to the middle of the road, or to that of the land without one.
    fn off(&self, at: Vec2) -> f32 {
        let far = self.road.iter().map(|road| road.distance_squared(at));
        far.reduce(f32::min)
            .map_or(self.middle.distance(at), f32::sqrt)
    }

    /// Whether nothing was put so near. The road does not count.
    pub fn empty(&self, at: Vec2, radius: f32) -> bool {
        let far = |(there, wide): &(Vec2, f32)| there.distance(at) > radius + wide;
        self.stood.iter().all(far)
    }

    /// Takes the place, so that nothing else stands there.
    pub fn take(&mut self, at: Vec2, radius: f32) {
        self.stood.push((at, radius));
        let cells = (radius / Self::CELL).ceil() as i32;
        let cell = (at / Self::CELL).round().as_ivec2();
        for x in -cells..=cells {
            for y in -cells..=cells {
                self.taken.insert(cell + IVec2::new(x, y));
            }
        }
    }

    /// A place between `from` and `to` metres from the track's middle.
    pub fn somewhere(&self, dice: &mut Dice, from: f32, to: f32) -> Vec2 {
        let turn = dice.between(0.0, std::f32::consts::TAU);
        self.middle + Vec2::from_angle(turn) * dice.between(from, to)
    }
}

/// Up to this far from the road a rock casts a shadow, for each metre of its height (metres).
const SHADOWS: f32 = 9.0;
/// A rock this high is seen from afar, and one this high still hides what is behind it.
const LANDMARK: f32 = 23.0;
const GREAT: f32 = 11.0;
/// How far from the road a great rock begins, and a small one (metres beside its foot).
const CLEAR: f32 = 9.0;
const NEAR: f32 = 3.0;

/// The land's stones by what they are for.
struct Sorts<'a> {
    landmarks: Vec<&'a Stone>,
    great: Vec<&'a Stone>,
    small: Vec<&'a Stone>,
    plants: Vec<&'a Stone>,
}

impl<'a> Sorts<'a> {
    fn of(land: &'a Land) -> Self {
        let some = |low: f32, high: f32| -> Vec<&Stone> {
            let all = land.stones.iter();
            all.filter(|stone| (low..high).contains(&stone.high))
                .collect()
        };
        Self {
            landmarks: some(LANDMARK, f32::MAX),
            great: some(GREAT, f32::MAX),
            small: some(0.0, GREAT),
            plants: land.plants.iter().collect(),
        }
    }
}

/// Puts stones down one after the other.
struct Hand<'a, 'b> {
    room: &'b mut Room,
    dice: Dice,
    /// The way the land's rock is split.
    strike: f32,
    /// The way a gorge goes, while its walls are put up.
    along: Option<f32>,
    put: Vec<Put<'a>>,
}

impl<'a> Hand<'a, '_> {
    /// One of `of` at `at`, if there is room, with so much space to the road; its radius.
    fn put(&mut self, of: &[&'a Stone], at: Vec2, grown: f32, space: f32) -> Option<f32> {
        let pick = self.dice.between(0.0, of.len() as f32) as usize;
        let scale = self.dice.between(0.75, 1.2) * grown;
        let half = if self.dice.next() < 0.5 { 0.0 } else { PI };
        let turn = self.along.unwrap_or(self.strike) + half + self.dice.between(-0.4, 0.4);
        let stone = *of.get(pick.min(of.len().max(1) - 1))?;
        let radius = stone.radius * scale;
        let fits = if self.along.is_some() {
            self.room.beside(at, stone.half * scale, turn, space)
        } else {
            self.room.free(at, radius + space)
        };
        if !fits {
            return None;
        }
        let casts = self.room.off(at) < 40.0 + SHADOWS * stone.high * scale;
        self.put.push(Put {
            stone,
            at,
            casts,
            turn: if stone.turns { turn } else { 0.0 },
            scale,
        });
        Some(radius)
    }

    fn about(&mut self, at: Vec2, from: f32, to: f32) -> Vec2 {
        let turn = self.dice.between(0.0, TAU);
        at + Vec2::from_angle(turn) * self.dice.between(from, to)
    }

    /// A great rock with what fell off it and what grows in its shade.
    fn outcrop(&mut self, sorts: &Sorts<'a>, of: &[&'a Stone], at: Vec2, grown: f32) -> bool {
        // Far out nobody sees small things.
        let far = self.room.off(at) > 260.0;
        let Some(radius) = self.put(of, at, grown, CLEAR) else {
            return false;
        };
        // Its lesser neighbours stand in line with it.
        let line = Vec2::from_angle(-self.strike);
        for side in [-1.0, 1.0] {
            if self.dice.next() < 0.55 {
                let away = radius * self.dice.between(1.25, 1.7);
                let to = at + line * side * away;
                let to = self.about(to, 0.0, radius * 0.25);
                self.put(&sorts.great, to, grown * 0.55, CLEAR);
            }
        }
        for _ in 0..if far { 1 } else { 5 } {
            let to = self.about(at, radius * 0.8, radius * 1.7);
            self.put(&sorts.small, to, 0.75, NEAR);
        }
        for _ in 0..6 {
            let to = self.about(at, radius * 0.9, radius * 1.6 + 14.0);
            self.put(&sorts.plants, to, 1.0, NEAR);
        }
        self.room.take(at, radius * 0.9);
        true
    }
}

fn level(of: Vector) -> Vec2 {
    let of = vec3(of);
    Vec2::new(of.x, of.z)
}

/// Every stone and plant about a track. The same track and seed give the same land.
pub fn scatter<'a>(land: &'a Land, parts: &[Placed], room: &mut Room, seed: u32) -> Vec<Put<'a>> {
    let sorts = Sorts::of(land);
    let mut dice = Dice::new(seed ^ 0x57a);
    let strike = dice.between(0.0, PI);
    let (middle, reach) = (room.middle, room.reach);
    let lattice = Permutation::from_seed(u64::from(seed));
    // Where the land is rough, 0 to 1.
    let rough = |at: Vec2| {
        let at = at / 330.0;
        let rough = simplex2(&lattice, f64::from(at.x), f64::from(at.y)) as f32;
        (rough * 0.9 + 0.5).clamp(0.0, 1.0)
    };
    let mut hand = Hand {
        room,
        dice,
        strike,
        along: None,
        put: Vec::new(),
    };

    // The road over the sea lies high.
    let tall = if land.water { 1.3 } else { 1.0 };
    // Straight ahead of whoever comes into a bend.
    for part in parts {
        let piece = part.piece();
        let into = part.frame(piece.at(0.0));
        let out = part.frame(piece.at(piece.length));
        let (ahead, after) = (level(into.ahead), level(out.ahead));
        if ahead.length() < 0.8 || ahead.normalize().dot(after.normalize_or_zero()) > 0.8 {
            continue;
        }
        let ahead = ahead.normalize();
        let past = level(out.at) - level(into.at);
        let from = past.dot(ahead).max(0.0) + 55.0;
        for more in [0.0, 35.0, 80.0, 140.0] {
            let aside = ahead.perp() * hand.dice.between(-18.0, 18.0);
            let at = level(into.at) + ahead * (from + more) + aside;
            if hand.outcrop(&sorts, &sorts.landmarks, at, 2.0 * tall) {
                break;
            }
        }
    }
    // Gorges: rock close on both sides of a straight, now and then.
    for part in parts {
        let piece = part.piece();
        let (into, out) = (
            part.frame(piece.at(0.0)),
            part.frame(piece.at(piece.length)),
        );
        let ahead = level(into.ahead).normalize_or_zero();
        if ahead.dot(level(out.ahead).normalize_or_zero()) < 0.98 || rough(level(into.at)) < 0.55 {
            continue;
        }
        hand.along = Some(-ahead.to_angle());
        for side in [-1.0, 1.0] {
            let mut along = hand.dice.between(0.0, 10.0);
            while along < piece.length {
                let frame = part.frame(piece.at(along));
                let aside = level(frame.right()).normalize_or_zero() * side;
                // As close as it fits.
                for away in [15.0, 19.0, 24.0, 30.0, 38.0] {
                    let to = level(frame.at) + aside * away;
                    if let Some(radius) = hand.put(&sorts.great, to, 1.25 * tall, 3.0) {
                        hand.room.take(to, radius * 0.5);
                        break;
                    }
                }
                along += 21.0;
            }
        }
        hand.along = None;
    }
    // Along the way, on both sides; at sea the water has to be seen between them.
    let often = if land.water { 0.55 } else { 1.0 };
    for part in parts {
        let piece = part.piece();
        let mut along = hand.dice.between(0.0, 24.0);
        while along < piece.length {
            let frame = part.frame(piece.at(along));
            let out = level(frame.right()).normalize_or_zero();
            let at = level(frame.at);
            let thick = rough(at);
            for side in [-1.0, 1.0] {
                if hand.dice.next() < often * (0.3 + 0.7 * thick) {
                    let to = at + out * side * hand.dice.between(34.0, 120.0);
                    hand.outcrop(&sorts, &sorts.great, to, 1.55 * tall);
                }
                for _ in 0..3 {
                    if hand.dice.next() < often * (0.4 + 0.6 * thick) {
                        let to = at + out * side * hand.dice.between(16.0, 46.0);
                        hand.put(&sorts.small, to, 0.85, NEAR);
                    }
                }
                if hand.dice.next() < 0.75 {
                    let to = at + out * side * hand.dice.between(18.0, 60.0);
                    for _ in 0..4 {
                        let to = hand.about(to, 0.0, 14.0);
                        hand.put(&sorts.plants, to, 1.0, NEAR);
                    }
                }
            }
            along += 26.0;
        }
    }
    // And over the land around, larger farther out.
    for i in 0..if land.water { 110 } else { 240 } {
        let far = i % 3 == 0;
        let (from, to) = if far {
            (reach, reach + 620.0)
        } else {
            (0.0, reach + 160.0)
        };
        let turn = hand.dice.between(0.0, TAU);
        let away = hand.dice.between(from * from, to * to).sqrt();
        let at = middle + Vec2::from_angle(turn) * away;
        if hand.dice.next() < 0.15 + 0.85 * rough(at) {
            hand.outcrop(&sorts, &sorts.great, at, tall * if far { 1.7 } else { 1.2 });
        } else {
            for _ in 0..7 {
                let to = hand.about(at, 0.0, 34.0);
                hand.put(&sorts.plants, to, 1.0, NEAR);
            }
        }
    }
    hand.put
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::series::SERIES;

    /// How far a place is from the middle of the road, seen from above.
    fn away(parts: &[Placed], at: Vec2) -> f32 {
        let mut least = f32::MAX;
        for part in parts {
            let piece = part.piece();
            let mut along = 0.0;
            while along < piece.length {
                let road = vec3(part.frame(piece.at(along)).at);
                least = least.min(Vec2::new(road.x, road.z).distance(at));
                along += 2.0;
            }
        }
        least
    }

    #[test]
    fn what_there_is_room_for_stands_clear_of_the_road() {
        let track = SERIES[0].track();
        let room = Room::of(&track.parts);
        let mut dice = Dice::new(3);
        let mut found = 0;
        for _ in 0..4000 {
            let at = room.somewhere(&mut dice, 0.0, room.reach + 80.0);
            let radius = dice.between(3.0, 30.0);
            if room.free(at, radius) {
                found += 1;
                // The road is 14 m wide.
                assert!(away(&track.parts, at) > radius + 7.0, "{at} {radius}");
            }
        }
        assert!(found > 1000);
    }

    #[test]
    fn a_wall_beside_the_road_does_not_reach_into_it() {
        let track = SERIES[7].track();
        let room = Room::of(&track.parts);
        let mut dice = Dice::new(4);
        let mut found = 0;
        for _ in 0..4000 {
            let at = room.somewhere(&mut dice, 0.0, room.reach + 40.0);
            let half = Vec2::new(dice.between(8.0, 40.0), dice.between(5.0, 12.0));
            let turn = dice.between(0.0, TAU);
            if !room.beside(at, half, turn, 3.0) {
                continue;
            }
            found += 1;
            // As the stage turns it.
            let place = render_engine::glam::Quat::from_rotation_y(turn);
            for along in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                for side in [-1.0, 1.0] {
                    let edge =
                        place * render_engine::glam::Vec3::new(half.x * along, 0.0, half.y * side);
                    let edge = at + Vec2::new(edge.x, edge.z);
                    assert!(away(&track.parts, edge) > 7.0, "{at} {half} {turn}");
                }
            }
        }
        assert!(found > 1000);
    }
}
