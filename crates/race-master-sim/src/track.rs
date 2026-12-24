//! A track: pieces on a grid, as plain data.
//!
//! [`Track`] is only a list of placed pieces and knows nothing of who made it. [`Track::check`] says
//! whether it can be driven from its start to its finish and gives the [`Course`] through it; the
//! generator, a stored track and one typed in go through the same check. [`Track::to_text`] is the
//! form in which it is stored and shared.

use crate::math::{Vector, between};
use crate::piece::{CELL, Frame, Join, LEVEL, PIECES, Piece, Role};
use crate::surface::Surface;
use std::collections::HashMap;

/// The most pieces of a track.
pub const MOST_PIECES: usize = 220;
/// The sea lies at height 0; no road comes lower than this level.
pub const LOWEST: i32 = 2;
/// A road never climbs above this level.
pub const HIGHEST: i32 = 24;

/// Where a piece joins the next: the middle of a cell's edge, on a level, seen in the way of
/// driving. `x` and `z` count half cells to the east and south.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spot {
    pub x: i32,
    pub level: i32,
    pub z: i32,
    /// Right quarter turns from north.
    pub turn: u8,
}

/// Steps on the grid to the right and ahead, by quarter turns.
const RIGHT: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const AHEAD: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl Spot {
    /// The spot `right` and `ahead` half cells and `up` levels on, turned by `turn`.
    #[must_use]
    pub fn step(self, right: i32, up: i32, ahead: i32, turn: u8) -> Self {
        let (r, a) = (RIGHT[usize::from(self.turn)], AHEAD[usize::from(self.turn)]);
        Self {
            x: self.x + r.0 * right + a.0 * ahead,
            level: self.level + up,
            z: self.z + r.1 * right + a.1 * ahead,
            turn: (self.turn + turn) % 4,
        }
    }

    #[must_use]
    pub fn place(self) -> Vector {
        Vector(
            self.x as f32 * CELL / 2.0,
            self.level as f32 * LEVEL,
            self.z as f32 * CELL / 2.0,
        )
    }

    /// A direction of a piece that enters here, in the world. Exact: quarter turns only swap.
    #[must_use]
    pub fn outward(self, v: Vector) -> Vector {
        match self.turn {
            0 => v,
            1 => Vector(-v.2, v.1, v.0),
            2 => Vector(-v.0, v.1, -v.2),
            _ => Vector(v.2, v.1, -v.0),
        }
    }

    /// The other way round.
    #[must_use]
    pub fn inward(self, v: Vector) -> Vector {
        match self.turn {
            0 => v,
            1 => Vector(v.2, v.1, -v.0),
            2 => Vector(-v.0, v.1, -v.2),
            _ => Vector(-v.2, v.1, v.0),
        }
    }
}

/// A piece on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Placed {
    /// Its number in [`PIECES`].
    pub piece: u8,
    pub at: Spot,
    pub surface: Surface,
    pub rails: bool,
}

impl Placed {
    #[must_use]
    pub fn piece(&self) -> &'static Piece {
        &PIECES[usize::from(self.piece)]
    }

    /// Where the next piece joins.
    #[must_use]
    pub fn exit(&self) -> Spot {
        let piece = self.piece();
        let [right, up, ahead] = piece.exit;
        self.at.step(right, up, ahead, piece.turn)
    }

    /// The cells it fills: each cell's middle in half cells, and its levels from and to.
    pub fn cells(&self) -> impl Iterator<Item = ((i32, i32), i32, i32)> {
        let at = self.at;
        self.piece()
            .cells
            .iter()
            .map(move |&[right, ahead, low, high]| {
                let middle = at.step(2 * right, 0, 2 * ahead + 1, 0);
                ((middle.x, middle.z), at.level + low, at.level + high)
            })
    }

    #[must_use]
    pub fn to_world(&self, point: Vector) -> Vector {
        self.at.place() + self.at.outward(point)
    }

    #[must_use]
    pub fn to_piece(&self, point: Vector) -> Vector {
        self.at.inward(point - self.at.place())
    }

    /// The road in the world.
    #[must_use]
    pub fn frame(&self, frame: Frame) -> Frame {
        Frame {
            at: self.to_world(frame.at),
            ahead: self.at.outward(frame.ahead),
            up: self.at.outward(frame.up),
            ..frame
        }
    }
}

/// See the module.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Track {
    pub parts: Vec<Placed>,
}

/// What is wrong with a track. The numbers are places in [`Track::parts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fault {
    TooManyPieces,
    /// There is not exactly one start.
    Start,
    /// The road ends after this piece without a finish.
    OpenEnd(usize),
    /// The piece that follows this one is not as steep at the join.
    Step(usize),
    /// These two fill the same place.
    Overlap(usize, usize),
    /// Not on the way from start to finish.
    Loose(usize),
    TooLow(usize),
    TooHigh(usize),
    /// The piece does not exist in this surface or with rails.
    NoSuchKind(usize),
}

/// The way through a track that [`Track::check`] found good.
#[derive(Clone, Debug)]
pub struct Course {
    /// The parts in the order they are driven, and the metres at which each begins.
    pub parts: Vec<Placed>,
    pub begins: Vec<f32>,
    pub length: f32,
    /// The checkpoints and at last the finish.
    pub gates: Vec<Gate>,
}

/// A line to be crossed.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    /// Metres along the course.
    pub along: f32,
    pub frame: Frame,
}

impl Course {
    fn new(parts: Vec<Placed>) -> Self {
        let mut begins = Vec::with_capacity(parts.len());
        let mut gates = Vec::new();
        let mut length = 0.0;
        for part in &parts {
            begins.push(length);
            let piece = part.piece();
            if let Some(gate) = piece.gate {
                gates.push(Gate {
                    along: length + gate,
                    frame: part.frame(piece.at(gate)),
                });
            }
            length += piece.length;
        }
        Self {
            parts,
            begins,
            length,
            gates,
        }
    }

    /// The part and the metres along it at `along`.
    #[must_use]
    pub fn find(&self, along: f32) -> (usize, f32) {
        let part = self.begins.partition_point(|&from| from <= along).max(1) - 1;
        (part, along - self.begins[part])
    }

    /// The road at `along`, in the world.
    #[must_use]
    pub fn at(&self, along: f32) -> Frame {
        let (part, inside) = self.find(along.clamp(0.0, self.length));
        let placed = &self.parts[part];
        Frame {
            along,
            ..placed.frame(placed.piece().at(inside))
        }
    }

    /// Where a car starts, metres along the course.
    #[must_use]
    pub fn spawn(&self) -> f32 {
        self.parts[0].piece().spawn
    }

    #[must_use]
    pub fn surface(&self, along: f32) -> Surface {
        self.parts[self.find(along).0].surface
    }
}

impl Track {
    /// The way from start to finish.
    ///
    /// # Errors
    ///
    /// Everything that is wrong with the track.
    pub fn check(&self) -> Result<Course, Vec<Fault>> {
        let mut faults = Vec::new();
        if self.parts.len() > MOST_PIECES {
            return Err(vec![Fault::TooManyPieces]);
        }
        for (i, part) in self.parts.iter().enumerate() {
            let piece = part.piece();
            if part.surface == Surface::Dirt && !piece.dirt || part.rails && !piece.rails {
                faults.push(Fault::NoSuchKind(i));
            }
            if part.cells().any(|(_, low, _)| low < LOWEST - 1) {
                faults.push(Fault::TooLow(i));
            }
            if part.at.level > HIGHEST {
                faults.push(Fault::TooHigh(i));
            }
        }
        // Who fills what.
        // From and to which level by which part.
        type Fill = (i32, i32, usize);
        let mut filled: HashMap<(i32, i32), Vec<Fill>> = HashMap::new();
        for (i, part) in self.parts.iter().enumerate() {
            for (cell, low, high) in part.cells() {
                let here = filled.entry(cell).or_default();
                for &(from, to, other) in here.iter() {
                    let fault = Fault::Overlap(other, i);
                    if low < to && from < high && other != i && !faults.contains(&fault) {
                        faults.push(fault);
                    }
                }
                here.push((low, high, i));
            }
        }
        let entries: HashMap<Spot, usize> = (self.parts.iter().enumerate())
            .map(|(i, part)| (part.at, i))
            .collect();
        let starts: Vec<usize> = (0..self.parts.len())
            .filter(|&i| self.parts[i].piece().role == Role::Start)
            .collect();
        let &[start] = &starts[..] else {
            faults.push(Fault::Start);
            return Err(faults);
        };
        let mut order = vec![start];
        loop {
            let last = order[order.len() - 1];
            let part = &self.parts[last];
            if part.piece().role == Role::Finish {
                break;
            }
            match entries.get(&part.exit()) {
                Some(&next) if !order.contains(&next) => {
                    if self.parts[next].piece().enters != part.piece().leaves {
                        faults.push(Fault::Step(last));
                    }
                    order.push(next);
                }
                _ => {
                    faults.push(Fault::OpenEnd(last));
                    break;
                }
            }
        }
        faults.extend(
            (0..self.parts.len())
                .filter(|i| !order.contains(i))
                .map(Fault::Loose),
        );
        if !faults.is_empty() {
            return Err(faults);
        }
        Ok(Course::new(order.iter().map(|&i| self.parts[i]).collect()))
    }

    /// The way through the parts in the order they are listed, without a look at the grid: for
    /// tests, where a road may cross itself.
    #[must_use]
    pub fn way(&self) -> Option<Course> {
        let last = self.parts.last()?;
        (last.piece().role == Role::Finish).then(|| Course::new(self.parts.clone()))
    }

    /// Names the track, whoever made it.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        let mut hasher = crate::hash::Hasher::default();
        hasher.bytes(self.to_text().as_bytes());
        hasher.finish()
    }

    /// The track in a few letters and digits, to be stored and shared.
    ///
    /// A piece that follows the one before it needs no place, so that most take one byte: its
    /// number, and whether a second byte with its kind (and its place, if it stands apart) comes.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut bytes = Vec::new();
        let mut follows = Spot {
            level: LOWEST,
            ..Spot::default()
        };
        let mut kind = 0;
        for part in &self.parts {
            let now = u8::from(part.surface == Surface::Dirt) | u8::from(part.rails) << 1;
            let apart = part.at != follows;
            let more = apart || now != kind;
            bytes.push(part.piece | u8::from(more) << 7);
            if more {
                bytes.push(now | u8::from(apart) << 2 | part.at.turn << 3);
            }
            if apart {
                for value in [part.at.x, part.at.level, part.at.z] {
                    bytes.extend((value.clamp(-30_000, 30_000) as i16).to_le_bytes());
                }
            }
            kind = now;
            follows = part.exit();
        }
        let sum = bytes.iter().fold(7u8, |sum, &b| sum.rotate_left(3) ^ b);
        bytes.push(sum);
        let mut text = String::from(PREFIX);
        // Five bits a letter.
        let (mut held, mut count) = (0u32, 0);
        for byte in bytes {
            held = held << 8 | u32::from(byte);
            count += 8;
            while count >= 5 {
                count -= 5;
                text.push(char::from(LETTERS[(held >> count) as usize & 31]));
            }
        }
        if count > 0 {
            text.push(char::from(LETTERS[(held << (5 - count)) as usize & 31]));
        }
        text
    }

    /// Reads what [`Self::to_text`] wrote. It may still be a track that nobody can drive.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let letters = text.trim().to_ascii_lowercase();
        let mut bytes = Vec::new();
        let (mut held, mut count) = (0u32, 0);
        for letter in letters.strip_prefix(PREFIX)?.bytes() {
            let value = LETTERS.iter().position(|&l| l == letter)?;
            held = held << 5 | value as u32;
            count += 5;
            if count >= 8 {
                count -= 8;
                bytes.push((held >> count) as u8);
            }
        }
        let sum = bytes.pop()?;
        if bytes.iter().fold(7u8, |sum, &b| sum.rotate_left(3) ^ b) != sum {
            return None;
        }
        let mut bytes = bytes.into_iter();
        let mut parts: Vec<Placed> = Vec::new();
        let mut kind = 0;
        while let Some(first) = bytes.next() {
            let piece = first & 127;
            if usize::from(piece) >= PIECES.len() || parts.len() >= MOST_PIECES {
                return None;
            }
            let mut at = parts.last().map_or(
                Spot {
                    level: LOWEST,
                    ..Spot::default()
                },
                Placed::exit,
            );
            if first & 128 != 0 {
                let second = bytes.next()?;
                kind = second & 3;
                if second & 4 != 0 {
                    let mut value = || {
                        Some(i32::from(i16::from_le_bytes([
                            bytes.next()?,
                            bytes.next()?,
                        ])))
                    };
                    at = Spot {
                        x: value()?,
                        level: value()?,
                        z: value()?,
                        turn: second >> 3 & 3,
                    };
                }
            }
            parts.push(Placed {
                piece,
                at,
                surface: if kind & 1 != 0 {
                    Surface::Dirt
                } else {
                    Surface::Tarmac
                },
                rails: kind & 2 != 0,
            });
        }
        Some(Self { parts })
    }
}

/// Names the form, not the game.
const PREFIX: &str = "t1";
/// Without i, l, o and u, which are misread.
const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Builds a track by hand, piece after piece: for tests and the proving ground.
#[derive(Clone, Debug)]
pub struct Builder {
    pub track: Track,
    pub next: Spot,
    pub surface: Surface,
    pub rails: bool,
}

impl Builder {
    #[must_use]
    pub fn new(level: i32) -> Self {
        Self {
            track: Track::default(),
            next: Spot {
                level,
                ..Spot::default()
            },
            surface: Surface::Tarmac,
            rails: false,
        }
    }

    /// Adds the piece called `id`; rails and dirt only where it has them.
    ///
    /// # Panics
    ///
    /// If there is no such piece.
    #[must_use]
    pub fn with(mut self, id: &str) -> Self {
        let number = Piece::number(id).unwrap_or_else(|| panic!("no piece {id}"));
        self.push(number);
        self
    }

    pub fn push(&mut self, number: u8) -> Placed {
        let piece = &PIECES[usize::from(number)];
        let part = Placed {
            piece: number,
            at: self.next,
            surface: if piece.dirt {
                self.surface
            } else {
                Surface::Tarmac
            },
            rails: self.rails && piece.rails,
        };
        self.next = part.exit();
        self.track.parts.push(part);
        part
    }

    /// What the road ends with now.
    #[must_use]
    pub fn leaves(&self) -> Join {
        self.track
            .parts
            .last()
            .map_or(Join::Flat, |part| part.piece().leaves)
    }
}

/// The road between two frames of a course, for whoever draws a line along it.
#[must_use]
pub fn middle(a: &Frame, b: &Frame) -> Vector {
    between(a.at, b.at, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Track {
        let mut builder = Builder::new(6)
            .with("start")
            .with("straight")
            .with("bend-2-r")
            .with("climb-in");
        builder.surface = Surface::Dirt;
        let mut builder = builder.with("climb").with("climb-out").with("bend-3-l");
        builder.surface = Surface::Tarmac;
        builder.rails = true;
        builder
            .with("gate")
            .with("wall-bend-l")
            .with("loop-r")
            .with("jump-2")
            .with("finish")
            .track
    }

    #[test]
    fn a_track_survives_its_text() {
        let track = sample();
        let text = track.to_text();
        assert!(text.len() < 60, "{text}");
        assert_eq!(Track::from_text(&text), Some(track.clone()));
        // A piece that stands apart keeps its place.
        let mut apart = track;
        apart.parts[5].at.x += 40;
        assert_eq!(Track::from_text(&apart.to_text()), Some(apart));
        let mut damaged = text.into_bytes();
        damaged[9] = if damaged[9] == b'0' { b'1' } else { b'0' };
        let damaged = String::from_utf8(damaged).expect("letters");
        assert_eq!(Track::from_text(&damaged), None);
        assert_eq!(Track::from_text("t1"), None);
    }

    #[test]
    fn the_check_follows_the_road_and_names_every_fault() {
        let track = sample();
        let course = track.check().expect("a good track");
        assert_eq!(course.parts.len(), track.parts.len());
        assert_eq!(course.gates.len(), 2);
        // In any order of its pieces.
        let mut shuffled = track.clone();
        shuffled.parts.reverse();
        assert_eq!(
            shuffled.check().expect("the same track").parts,
            course.parts
        );

        let mut open = track.clone();
        open.parts.pop();
        let last = open.parts.len() - 1;
        assert_eq!(open.check().unwrap_err(), [Fault::OpenEnd(last)]);

        let mut stepped = track.clone();
        stepped.parts.remove(4);
        assert!(stepped.check().unwrap_err().contains(&Fault::OpenEnd(3)));

        let mut twice = track.clone();
        twice.parts.push(track.parts[1]);
        let faults = twice.check().unwrap_err();
        assert!(
            faults.contains(&Fault::Overlap(1, track.parts.len())),
            "{faults:?}"
        );

        let steep = Builder::new(4)
            .with("start")
            .with("climb")
            .with("finish")
            .track;
        assert!(steep.check().unwrap_err().contains(&Fault::Step(0)));
        assert_eq!(Track::default().check().unwrap_err(), [Fault::Start]);
        let low = Builder::new(0).with("start").with("finish").track;
        assert_eq!(
            low.check().unwrap_err(),
            [Fault::TooLow(0), Fault::TooLow(1)]
        );
    }

    /// Whatever two pieces meet, the road goes on without a step, a kink or a twist.
    #[test]
    fn every_join_is_exact() {
        for a in PIECES.iter() {
            for turn in 0..4 {
                let part = Placed {
                    piece: Piece::number(&a.id).expect("a number"),
                    at: Spot {
                        x: 3,
                        level: 5,
                        z: -8,
                        turn,
                    },
                    surface: Surface::Tarmac,
                    rails: false,
                };
                let out = part.frame(a.at(a.length));
                for b in PIECES.iter().filter(|b| b.enters == a.leaves) {
                    let next = Placed {
                        piece: Piece::number(&b.id).expect("a number"),
                        at: part.exit(),
                        ..part
                    };
                    let into = next.frame(b.at(0.0));
                    assert_eq!(out.at, into.at, "{} to {}", a.id, b.id);
                    assert!((out.ahead - into.ahead).length() < 1e-5);
                    assert!((out.up - into.up).length() < 1e-5);
                    assert!((out.half - into.half).abs() < 1e-6);
                }
            }
        }
    }
}
