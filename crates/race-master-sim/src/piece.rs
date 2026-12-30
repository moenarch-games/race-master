//! The pieces a track is built from.
//!
//! A piece is a road swept along a row of frames. `pieces.json` holds those of the kit that also makes
//! the drawn models, so what is seen, what is hit and where the next piece joins have one source.
//! `own-pieces.json` holds those that the kit has no model of yet: `scripts/gen-pieces.py` makes them
//! by the kit's rules, and the client draws them from the same frames.
//!
//! The road is smooth, the frames are not many: between two of them it is a cubic that has both
//! their places and directions. The mesh the physics gets ([`Piece::mesh`]) is only there to find
//! which piece is under a wheel; how high the road is and which way it faces is asked of the
//! cubic. That is why neither the facets of a loop nor the joins between pieces can be felt.

use crate::hash::Hasher;
use crate::math::{Vector, between, mix};
use serde::Deserialize;
use std::sync::LazyLock;

/// The pieces by their numbers. A number is part of every stored track: new ones go to the end.
pub static PIECES: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    let read = |text: &str| {
        let kit: Kit = serde_json::from_str(text).expect("pieces");
        assert_eq!((kit.cell, kit.level), (CELL, LEVEL), "the grid");
        kit.pieces.into_iter().map(Piece::new)
    };
    let pieces: Vec<Piece> = read(KIT).chain(read(OWN)).collect();
    assert_eq!(pieces[KIT_PIECES].id, "rise", "the first of the own pieces");
    pieces
});

const KIT: &str = include_str!("pieces.json");
const OWN: &str = include_str!("own-pieces.json");
/// So many pieces are the kit's, the first ones.
pub const KIT_PIECES: usize = 42;

/// Names the kit's pieces: a run holds only on the pieces it was driven on. The own ones are not in
/// it, so that a new one costs nobody a time: a track that has one says so itself
/// ([`crate::track::Track::fingerprint`]).
#[must_use]
pub fn fingerprint() -> u32 {
    static PRINT: LazyLock<u32> = LazyLock::new(|| {
        let mut hasher = Hasher::default();
        hasher.bytes(KIT.as_bytes());
        hasher.finish() as u32
    });
    *PRINT
}

/// Side of a grid cell and height of a level (metres).
pub const CELL: f32 = 32.0;
pub const LEVEL: f32 = 4.0;
/// Height of a rail over the road and of a gate's opening (metres).
pub const RAIL: f32 = 0.9;
pub const GATE: f32 = 6.5;

#[derive(Deserialize)]
struct Kit {
    cell: f32,
    level: f32,
    pieces: Vec<Raw>,
}

#[derive(Deserialize)]
struct Raw {
    id: String,
    enters: Join,
    leaves: Join,
    turn: u8,
    deck: Vec<[f32; 2]>,
    dirt: bool,
    rails: bool,
    pads: Vec<Pad>,
    gate: Option<f32>,
    blocks: Vec<Block>,
    #[serde(default)]
    role: Role,
    #[serde(default)]
    spawn: f32,
    length: f32,
    frames: Vec<[f32; 11]>,
    exit: [i32; 3],
    cells: Vec<[i32; 4]>,
}

/// How steep the road is where two pieces meet; both have to agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Join {
    Flat,
    Up,
    Down,
}

/// What a piece means to a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    Road,
    Start,
    /// A checkpoint.
    Gate,
    Finish,
}

/// A stretch of road that pushes a car on, `half` metres to either side of the middle.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Pad {
    pub from: f32,
    pub to: f32,
    pub half: f32,
}

/// Something solid on the road.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Block {
    pub centre: [f32; 3],
    pub size: [f32; 3],
}

/// The road at one place along a piece.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Metres from the way in.
    pub along: f32,
    pub at: Vector,
    pub ahead: Vector,
    pub up: Vector,
    /// Half the road's width.
    pub half: f32,
}

impl Frame {
    #[must_use]
    pub fn right(&self) -> Vector {
        self.ahead.cross(self.up)
    }
}

/// See the module. Everything is in the piece's own space.
#[derive(Clone, Debug)]
pub struct Piece {
    pub id: String,
    pub enters: Join,
    pub leaves: Join,
    /// Right quarter turns from the way in to the way out.
    pub turn: u8,
    pub role: Role,
    /// Whether it exists in dirt, and with rails.
    pub dirt: bool,
    pub rails: bool,
    pub pads: Vec<Pad>,
    /// Where its gate stands along it.
    pub gate: Option<f32>,
    /// Where a car starts.
    pub spawn: f32,
    pub blocks: Vec<Block>,
    pub length: f32,
    pub frames: Vec<Frame>,
    /// Where there is road at all, in metres along it.
    pub deck: Vec<[f32; 2]>,
    /// The way out: half cells to the right, levels up, half cells ahead.
    pub exit: [i32; 3],
    /// What it fills: cells to the right and ahead, levels from and to.
    pub cells: Vec<[i32; 4]>,
}

impl Piece {
    fn new(raw: Raw) -> Self {
        let vector = |row: &[f32; 11], i: usize| Vector(row[i], row[i + 1], row[i + 2]);
        let frames = raw.frames.iter().map(|row| Frame {
            along: row[0],
            at: vector(row, 1),
            ahead: vector(row, 4).unit(),
            up: vector(row, 7).unit(),
            half: row[10],
        });
        Self {
            enters: raw.enters,
            leaves: raw.leaves,
            turn: raw.turn,
            role: if raw.id == "gate" {
                Role::Gate
            } else {
                raw.role
            },
            id: raw.id,
            dirt: raw.dirt,
            rails: raw.rails,
            pads: raw.pads,
            gate: raw.gate,
            spawn: raw.spawn,
            blocks: raw.blocks,
            length: raw.length,
            frames: frames.collect(),
            deck: raw
                .deck
                .iter()
                .map(|part| part.map(|share| share * raw.length))
                .collect(),
            exit: raw.exit,
            cells: raw.cells,
        }
    }

    /// Folds its shape and what is on it into `hasher`.
    pub fn hash_into(&self, hasher: &mut Hasher) {
        for frame in &self.frames {
            hasher.vector(frame.at);
            hasher.vector(frame.ahead);
            hasher.vector(frame.up);
            hasher.real(frame.half);
        }
        for part in &self.deck {
            part.iter().for_each(|&end| hasher.real(end));
        }
        for pad in &self.pads {
            hasher.vector(Vector(pad.from, pad.to, pad.half));
        }
        for block in &self.blocks {
            let [centre, size] = [block.centre, block.size].map(|[x, y, z]| Vector(x, y, z));
            hasher.vector(centre);
            hasher.vector(size);
        }
        hasher.real(self.gate.unwrap_or(-1.0));
    }

    /// The number of the piece called `id`.
    #[must_use]
    pub fn number(id: &str) -> Option<u8> {
        let found = PIECES.iter().position(|piece| piece.id == id)?;
        u8::try_from(found).ok()
    }

    /// Whether there is road at `along`.
    #[must_use]
    pub fn paved(&self, along: f32) -> bool {
        self.deck
            .iter()
            .any(|part| (part[0]..=part[1]).contains(&along))
    }

    /// The frames before and after `along`.
    fn interval(&self, along: f32) -> usize {
        let last = self.frames.len() - 2;
        // They are evenly spaced.
        let guess = (along / self.length * (last + 1) as f32).max(0.0) as usize;
        guess.min(last)
    }

    /// The road at `along`, smooth; beyond its ends it goes straight on.
    #[must_use]
    pub fn at(&self, along: f32) -> Frame {
        let i = self.interval(along);
        let (a, b) = (&self.frames[i], &self.frames[i + 1]);
        let span = b.along - a.along;
        let t = (along - a.along) / span;
        if !(0.0..=1.0).contains(&t) {
            let end = if t < 0.0 { a } else { b };
            return Frame {
                along,
                at: end.at + end.ahead * (along - end.along),
                ..*end
            };
        }
        // Hermite's cubic through both places in both directions.
        let (t2, t3) = (t * t, t * t * t);
        let at = a.at * (2.0 * t3 - 3.0 * t2 + 1.0)
            + a.ahead * ((t3 - 2.0 * t2 + t) * span)
            + b.at * (3.0 * t2 - 2.0 * t3)
            + b.ahead * ((t3 - t2) * span);
        let slope = (b.at - a.at) * ((6.0 * t - 6.0 * t2) / span)
            + a.ahead * (3.0 * t2 - 4.0 * t + 1.0)
            + b.ahead * (3.0 * t2 - 2.0 * t);
        let ahead = slope.unit();
        let up = between(a.up, b.up, t);
        Frame {
            along,
            at,
            ahead,
            up: (up - ahead * up.dot(ahead)).unit(),
            half: mix(a.half, b.half, t),
        }
    }

    /// The road where `point` is beside, above or below it, looked for from `near` on.
    #[must_use]
    pub fn beside(&self, point: Vector, near: f32) -> Frame {
        let mut frame = self.at(near);
        for _ in 0..4 {
            let off = (point - frame.at).dot(frame.ahead);
            if off.abs() < 1e-4 {
                break;
            }
            // Never farther than the next frames in one go: the road bends.
            frame = self.at(frame.along + off.clamp(-4.0, 4.0));
        }
        frame
    }

    /// Triangles that follow the road closely enough to be found by a ray, and for each pair of
    /// them where along the piece it lies.
    #[must_use]
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        for &[from, to] in &self.deck {
            let mut cuts: Vec<f32> = vec![from];
            let inner = self.frames.iter().map(|frame| frame.along);
            cuts.extend(inner.filter(|along| (from + 0.01..to - 0.01).contains(along)));
            cuts.push(to);
            for (i, &along) in cuts.iter().enumerate() {
                let frame = self.at(along);
                let row = mesh.vertices.len() as u32;
                for side in [-1.0, 0.0, 1.0] {
                    let across = frame.right() * (side * frame.half);
                    mesh.vertices.push(frame.at + across);
                }
                if i == 0 {
                    continue;
                }
                for column in 0..2 {
                    let (a, b) = (row - 3 + column, row + column);
                    mesh.triangles.extend([[a, a + 1, b], [a + 1, b + 1, b]]);
                }
                mesh.along.push(f32::midpoint(cuts[i - 1], along));
            }
        }
        mesh
    }
}

/// See [`Piece::mesh`].
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vector>,
    pub triangles: Vec<[u32; 3]>,
    /// For every four triangles, the metres along the piece at their middle.
    pub along: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_road_is_smooth_between_its_frames() {
        for piece in PIECES.iter() {
            let mut before = piece.at(0.0);
            let steps = (piece.length / 0.25) as u32;
            for i in 1..=steps {
                let now = piece.at(piece.length * i as f32 / steps as f32);
                // At the edge of a gap the path to the other side begins: a car is in the air there.
                let near = [-2.0, 2.0].map(|off| (now.along + off).clamp(0.0, piece.length));
                if near.iter().all(|&along| piece.paved(along)) {
                    let bent = (now.ahead - before.ahead).length();
                    let rolled = (now.up - before.up).length();
                    // At most a radius of 11 m, and never a kink.
                    assert!(bent < 0.025, "{} at {}: {bent}", piece.id, now.along);
                    assert!(rolled < 0.035, "{} at {}: {rolled}", piece.id, now.along);
                }
                before = now;
            }
        }
    }

    #[test]
    fn a_place_beside_the_road_is_found_again() {
        for piece in PIECES.iter() {
            for i in 0..=20 {
                let along = piece.length * i as f32 / 20.0;
                let frame = piece.at(along);
                let point = frame.at + frame.right() * 2.0 + frame.up * 0.5;
                let found = piece.beside(point, (along - 2.0).max(0.0));
                assert!(
                    (found.along - along).abs() < 0.05,
                    "{} at {along}",
                    piece.id
                );
            }
        }
    }
}
