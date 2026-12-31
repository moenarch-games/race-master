//! What people put up beside a track: stands at its start, its finish and its bends, boards along the
//! outside of bends, flags, floodlights, marshals and balloons over it all (`kits/trackside.md`). They
//! stand as high as the road does, on legs where it leaves the ground, and never in its way.

use crate::land::Stone;
use crate::models::vec3;
use crate::scatter::Room;
use crate::shape::Dice;
use race_master_sim::piece::{Frame, Role};
use race_master_sim::track::Placed;
use render_engine::glam::{Mat4, Quat, Vec2, Vec3};

/// A thing of the kit, and where it stands.
pub struct Side<'a> {
    pub stone: &'a Stone,
    pub place: Mat4,
}

/// What stands beside a track, and the feet of the legs under it: each a place on the ground and how
/// high it goes.
#[derive(Default)]
pub struct Trackside<'a> {
    pub things: Vec<Side<'a>>,
    pub legs: Vec<Vec3>,
}

/// How far beside the road's edge its rail and whatever hangs outside it begin (metres).
const EDGE: f32 = 1.3;
/// How much air a road has to itself above and below (metres).
const AIR: f32 = 9.0;

struct Crew<'a, 'b> {
    of: &'a [Stone],
    room: &'b mut Room,
    /// The whole road, 4 m by 4 m, and which piece it belongs to.
    road: Vec<(usize, Vec3)>,
    dice: Dice,
    done: Trackside<'a>,
}

impl<'a> Crew<'a, '_> {
    fn kind(&self, name: &str) -> &'a Stone {
        let all = self.of.iter();
        let key = |stone: &&Stone| stone.model.parts[0].name.strip_prefix("side.") == Some(name);
        all.clone().find(key).unwrap_or(&self.of[0])
    }

    fn any(&mut self, names: &[&str]) -> &'a Stone {
        let pick = self.dice.between(0.0, names.len() as f32) as usize;
        self.kind(names[pick.min(names.len() - 1)])
    }

    /// Whether another road than this piece's own comes so near to a place.
    fn crossed(&self, own: usize, at: Vec3, reach: f32) -> bool {
        self.road.iter().any(|(part, road)| {
            let off = *road - at;
            *part != own && off.y.abs() < AIR && Vec2::new(off.x, off.z).length() < reach + 8.0
        })
    }

    /// On the road's own edge: `aside` is −1 left and 1 right. It looks at the road.
    fn hang(&mut self, stone: &'a Stone, own: usize, frame: &Frame, aside: f32, tall: f32) {
        let out = vec3(frame.right()) * aside;
        let at = vec3(frame.at) + out * (frame.half + EDGE);
        if self.crossed(own, at, 4.0) {
            return;
        }
        let place = Mat4::from_scale_rotation_translation(
            Vec3::new(1.0, tall, 1.0),
            looking(-out),
            at - Vec3::Y * 0.3,
        );
        self.done.things.push(Side { stone, place });
    }

    /// Beside the road, `away` from its edge at the nearest, on the ground or on legs.
    fn stand(&mut self, stone: &'a Stone, frame: &Frame, aside: f32, away: f32) -> bool {
        let out = (vec3(frame.right()) * aside)
            .with_y(0.0)
            .normalize_or_zero();
        let turned = looking(-out);
        let level = (vec3(frame.at).y - 1.5).max(0.0);
        let level = (level / 4.0).floor() * 4.0;
        let deep = stone.half.y;
        for more in [0.0, 6.0, 13.0, 21.0] {
            let at = vec3(frame.at) + out * (frame.half + away + deep + more);
            let flat = Vec2::new(at.x, at.z);
            let turn = (-out.x).atan2(-out.z);
            if !self.room.beside(flat, stone.half, turn, 1.5)
                || !self.room.empty(flat, stone.half.max_element() * 0.8)
            {
                continue;
            }
            let place = Mat4::from_rotation_translation(turned, at.with_y(level));
            self.done.things.push(Side { stone, place });
            self.room.take(flat, stone.half.max_element());
            if level > 0.0 {
                let half = (stone.half - 0.8).max(Vec2::splat(0.0));
                let spans = (half.x / 6.0).ceil().max(1.0) as i32;
                for i in 0..=spans {
                    let x = -half.x + 2.0 * half.x * i as f32 / spans as f32;
                    for z in [-half.y, half.y] {
                        let foot = place.transform_point3(Vec3::new(x, 0.0, z));
                        self.done.legs.push(foot);
                    }
                }
            }
            return true;
        }
        false
    }
}

/// Turned about the upright so that its +Z goes this way.
fn looking(way: Vec3) -> Quat {
    Quat::from_rotation_y(way.x.atan2(way.z))
}

/// Puts everything up. The same track and seed give the same.
pub fn trackside<'a>(
    of: &'a [Stone],
    parts: &[Placed],
    room: &mut Room,
    seed: u32,
) -> Trackside<'a> {
    if of.is_empty() || parts.is_empty() {
        return Trackside::default();
    }
    let mut road = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let piece = part.piece();
        let mut along = 0.0;
        while along < piece.length {
            road.push((i, vec3(part.frame(piece.at(along)).at)));
            along += 4.0;
        }
    }
    let (middle, reach) = (room.middle, room.reach);
    let mut crew = Crew {
        of,
        room,
        road,
        dice: Dice::new(seed ^ 0x3c1),
        done: Trackside::default(),
    };
    // The start and the finish: a stand on both sides, and the race on a wall for whoever waits.
    for part in parts {
        let piece = part.piece();
        let along = match piece.role {
            Role::Start => piece.spawn + 4.0,
            Role::Finish => piece.gate.unwrap_or(0.0),
            _ => continue,
        };
        let frame = part.frame(piece.at(along));
        for side in [-1.0, 1.0] {
            let stone = crew.any(&["stand-1", "stand-2"]);
            crew.stand(stone, &frame, side, 7.0);
        }
        let frame = part.frame(piece.at((along + 26.0).min(piece.length)));
        let (screen, mast) = (crew.kind("screen"), crew.kind("mast"));
        crew.stand(screen, &frame, 1.0, 5.0);
        crew.stand(mast, &frame, -1.0, 5.0);
    }
    for (i, part) in parts.iter().enumerate() {
        let piece = part.piece();
        let frame = |along: f32| part.frame(piece.at(along));
        let (into, out) = (frame(0.0), frame(piece.length));
        let level = |frame: &Frame| vec3(frame.up).y > 0.97;
        let mild = piece.role == Role::Road
            && (0..=8).all(|k| vec3(frame(piece.length * k as f32 / 8.0).up).y > 0.86);
        if !mild {
            continue;
        }
        let (ahead, after) = (vec3(into.ahead).with_y(0.0), vec3(out.ahead).with_y(0.0));
        let bends = ahead.normalize_or_zero().dot(after.normalize_or_zero()) < 0.8;
        if bends {
            // The outside is where the car would go straight on.
            let aside = if ahead.cross(after).y > 0.0 {
                1.0
            } else {
                -1.0
            };
            // One kind of board all along a bend.
            let kinds = ["board-arrows", "board-1", "board-2", "board-3", "tyres"];
            let kind = crew.any(&kinds);
            let long = kind.half.x * 2.0;
            // The outer edge is longer than the middle, by which the pieces are measured.
            let turn = ahead
                .normalize_or_zero()
                .angle_between(after.normalize_or_zero());
            let outer = piece.length + turn * (into.half + EDGE);
            let count = (outer / long).floor().max(1.0);
            for k in 0..count as usize {
                let along = piece.length * (k as f32 + 0.5) / count;
                crew.hang(kind, i, &frame(along), aside, 1.0);
            }
            let (half, tower) = (frame(piece.length * 0.5), crew.kind("tower"));
            let stone = if crew.dice.next() < 0.45 {
                crew.any(&["stand-3", "stand-1"])
            } else {
                tower
            };
            crew.stand(stone, &half, aside, 6.0);
        } else if level(&into) && level(&out) {
            if crew.dice.next() < 0.6 {
                let flag = crew.any(&["flag-1", "flag-2", "flag-3"]);
                let mut along = 8.0;
                while along < piece.length {
                    for side in [-1.0, 1.0] {
                        crew.hang(flag, i, &frame(along), side, 1.0);
                    }
                    along += 16.0;
                }
            }
            if crew.dice.next() < 0.35 {
                let side = if crew.dice.next() < 0.5 { -1.0 } else { 1.0 };
                let mast = crew.kind("mast");
                crew.stand(mast, &frame(piece.length * 0.5), side, 5.0);
            }
        }
    }
    for i in 0..7 {
        let balloon = crew.any(&["balloon-1", "balloon-2", "balloon-3"]);
        let turn = i as f32 * 0.9 + crew.dice.between(-0.3, 0.3);
        let away = reach * 0.4 + crew.dice.between(60.0, 330.0);
        let at = middle + Vec2::from_angle(turn) * away;
        let place = Mat4::from_scale_rotation_translation(
            Vec3::splat(crew.dice.between(1.6, 2.2)),
            Quat::from_rotation_y(turn * 3.0),
            Vec3::new(at.x, crew.dice.between(60.0, 150.0), at.y),
        );
        crew.done.things.push(Side {
            stone: balloon,
            place,
        });
    }
    crew.done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{Model, Part};
    use race_master_sim::series::SERIES;
    use render_engine::world::World;
    use render_engine_kits::lod::{LodChain, LodPolicy};
    use std::rc::Rc;

    /// The kit's pieces as boxes: their names, half as long and as wide as they are, and their height.
    const BOXES: [(&str, f32, f32, f32); 14] = [
        ("stand-1", 10.0, 7.6, 12.7),
        ("stand-2", 15.0, 10.2, 14.0),
        ("stand-3", 7.5, 6.0, 11.8),
        ("flag-1", 0.9, 0.2, 5.2),
        ("flag-2", 0.9, 0.2, 5.2),
        ("flag-3", 0.9, 0.2, 5.2),
        ("board-1", 4.0, 1.0, 2.0),
        ("board-2", 4.0, 1.0, 2.0),
        ("board-3", 4.0, 1.0, 2.0),
        ("board-arrows", 4.0, 1.0, 2.0),
        ("tyres", 3.0, 1.1, 1.1),
        ("mast", 2.4, 1.3, 23.0),
        ("tower", 2.3, 2.1, 11.3),
        ("screen", 5.4, 2.5, 9.6),
    ];

    fn boxes() -> Vec<Stone> {
        let mut world = World::mirrored();
        let material = world.add_material(&render_engine::material::StandardMaterial::default());
        let balloons = ["balloon-1", "balloon-2", "balloon-3"].map(|name| (name, 8.6, 8.6, 21.4));
        let all = BOXES.into_iter().chain(balloons);
        all.map(|(name, long, wide, high)| Stone {
            model: Rc::new(Model {
                parts: vec![Part {
                    name: format!("side.{name}"),
                    meshes: Vec::new(),
                }],
                chain: LodChain {
                    center: Vec3::Y * high / 2.0,
                    radius: long.max(high / 2.0),
                    levels: Vec::new(),
                    max_distance: None,
                    policy: LodPolicy::default(),
                },
            }),
            radius: long.hypot(wide),
            high,
            half: Vec2::new(long, wide),
            material,
            turns: true,
        })
        .collect()
    }

    #[test]
    fn nothing_stands_in_the_road() {
        let kit = boxes();
        for entry in SERIES.iter() {
            let track = entry.track();
            let mut room = Room::of(&track.parts);
            let up = trackside(&kit, &track.parts, &mut room, 5);
            assert!(up.things.len() > 20, "{}", entry.name);
            let mut road = Vec::new();
            for part in &track.parts {
                let piece = part.piece();
                let mut along = 0.0;
                while along < piece.length {
                    let frame = part.frame(piece.at(along));
                    // The space a car needs: 2.5 m over the road, across all of it.
                    for across in [-0.9, -0.45, 0.0, 0.45, 0.9] {
                        let aside = vec3(frame.right()) * (frame.half * across);
                        road.push(vec3(frame.at) + aside + vec3(frame.up) * 1.2);
                    }
                    along += 3.0;
                }
            }
            for side in &up.things {
                let back = side.place.inverse();
                let (half, high) = (side.stone.half, side.stone.high);
                let hit = road.iter().map(|at| back.transform_point3(*at)).find(|at| {
                    at.x.abs() < half.x && at.z.abs() < half.y && (0.0..high).contains(&at.y)
                });
                let name = &side.stone.model.parts[0].name;
                assert!(hit.is_none(), "{name} stands in the road of {}", entry.name);
            }
        }
    }
}
