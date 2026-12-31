//! A track: pieces on a grid, as plain data.
//!
//! [`Track`] is only a list of placed pieces and knows nothing of who made it. [`Track::check`] says
//! whether it can be driven from its start to its finish and gives the [`Course`] through it; the
//! generator, the editor, a stored track and one typed in go through the same check.
//! [`Track::to_text`] is the form in which it is stored and shared.
//!
//! What may never change, because stored tracks count on it: the numbers of the pieces and of the
//! [`PROPS`], the grid, and how each section of the text is read. A piece may get another shape: a
//! track that no longer fits still opens, and its check says where. Times are another matter, they
//! belong to [`crate::replay::RULES`].

use crate::biome::{BIOMES, Biome};
use crate::math::{Vector, between};
use crate::piece::{CELL, Frame, Join, KIT_PIECES, LEVEL, PIECES, Piece, Role};
use crate::surface::Surface;
use std::collections::HashMap;

/// The most pieces of a track.
pub const MOST_PIECES: usize = 220;
/// The sea lies at height 0; no road comes lower than this level.
pub const LOWEST: i32 = 2;
/// A road never climbs above this level.
pub const HIGHEST: i32 = 24;
/// Nor goes farther than this from the middle of the grid, in half cells: 3.2 km.
pub const FARTHEST: i32 = 200;
/// The most things that stand around a track.
pub const MOST_PROPS: usize = 40;
/// No track's text is longer; a longer one is not even read.
pub const LONGEST_TEXT: usize = 4_000;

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

    /// Whether a piece that enters here fills whole cells: every edge of a cell is one of a road
    /// that goes along x or along z.
    #[must_use]
    pub fn on_grid(self) -> bool {
        let across = i32::from(self.turn % 2);
        self.x.rem_euclid(2) == across && self.z.rem_euclid(2) == across
    }

    /// Where this spot comes to when everything is moved and turned so that `from` comes to `to`.
    #[must_use]
    pub fn carried(self, from: Self, to: Self) -> Self {
        let (x, z) = (self.x - from.x, self.z - from.z);
        let turn = (to.turn + 4 - from.turn) % 4;
        let (x, z) = match turn {
            0 => (x, z),
            1 => (-z, x),
            2 => (-x, -z),
            _ => (z, -x),
        };
        Self {
            x: to.x + x,
            level: to.level + self.level - from.level,
            z: to.z + z,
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

/// Where across the road a pad lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// In everybody's way.
    #[default]
    Middle,
    /// At an edge: whoever wants it has to go there.
    Left,
    Right,
}

/// A piece on the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Placed {
    /// Its number in [`PIECES`].
    pub piece: u8,
    pub at: Spot,
    pub surface: Surface,
    pub rails: bool,
    /// Where its pads lie, if it has any.
    pub pad: Side,
}

/// A pad on a road: from and to in metres along it, and its middle and half its width across.
#[derive(Clone, Copy, Debug)]
pub struct Push {
    pub from: f32,
    pub to: f32,
    pub middle: f32,
    pub half: f32,
}

impl Push {
    /// Whether a wheel `side` metres to the right of the road's middle stands on it.
    #[must_use]
    pub fn under(&self, side: f32) -> bool {
        (side - self.middle).abs() <= self.half
    }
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

    /// Its pads, in metres along the piece.
    pub fn pads(&self) -> impl Iterator<Item = Push> {
        /// Free road between a pad at the side and the edge.
        const EDGE: f32 = 0.2;
        let side = self.pad;
        let piece = self.piece();
        piece.pads.iter().map(move |pad| {
            let off = piece.at(pad.from).half - pad.half - EDGE;
            Push {
                from: pad.from,
                to: pad.to,
                middle: match side {
                    Side::Middle => 0.0,
                    Side::Left => -off,
                    Side::Right => off,
                },
                half: pad.half,
            }
        })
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

/// Something that can stand around a track. It is only looked at: no car touches it.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// The model of the kit.
    pub id: &'static str,
    /// What it is called.
    pub name: &'static str,
    /// Metres from its middle that it takes, and its height.
    pub radius: f32,
    pub height: f32,
}

/// What can stand around a track, by its number. As with the pieces, new ones go to the end.
pub const PROPS: [Kind; 12] = [
    prop("rock.stack-1", "Rock", 13.0, 26.0),
    prop("rock.stack-2", "Tall rock", 13.0, 38.0),
    prop("rock.stack-3", "Low rock", 19.0, 15.0),
    prop("rock.stack-4", "Rock island", 31.0, 21.0),
    prop("rock.arch", "Rock arch", 34.0, 40.0),
    prop("bank.sand-1", "Long sandbank", 40.0, 3.0),
    prop("bank.sand-2", "Sandbank", 34.0, 3.0),
    prop("sea.buoy", "Buoy", 3.0, 4.0),
    prop("sea.boat", "Boat", 9.0, 12.0),
    prop("stand.seats", "Seats", 15.0, 10.0),
    prop("tower.light", "Lighthouse", 10.0, 40.0),
    prop("tower.crane", "Crane", 26.0, 38.0),
];

const fn prop(id: &'static str, name: &'static str, radius: f32, height: f32) -> Kind {
    Kind {
        id,
        name,
        radius,
        height,
    }
}

/// Metres between the places where a [`Prop`] can stand.
pub const PROP_STEP: f32 = 8.0;

/// A thing on the sea.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Prop {
    /// Its number in [`PROPS`].
    pub kind: u8,
    /// To the east and south, in [`PROP_STEP`]s.
    pub x: i32,
    pub z: i32,
    /// Right turns of an eighth.
    pub turn: u8,
}

impl Prop {
    #[must_use]
    pub fn kind(&self) -> &'static Kind {
        &PROPS[usize::from(self.kind)]
    }

    #[must_use]
    pub fn place(&self) -> Vector {
        Vector(self.x as f32 * PROP_STEP, 0.0, self.z as f32 * PROP_STEP)
    }

    /// Whether `part` goes through it.
    #[must_use]
    pub fn hits(&self, part: &Placed) -> bool {
        let (at, kind) = (self.place(), self.kind());
        part.cells().any(|((x, z), low, _)| {
            let off = |middle: i32, at: f32| {
                ((middle as f32 * CELL / 2.0 - at).abs() - CELL / 2.0).max(0.0)
            };
            let (x, z) = (off(x, at.0), off(z, at.2));
            // Half of the cells beside a road are free.
            let near = x * x + z * z < (kind.radius * 0.7) * (kind.radius * 0.7);
            near && (low as f32 * LEVEL) < kind.height
        })
    }
}

/// See the module.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Track {
    pub parts: Vec<Placed>,
    /// What stands around it. It changes nothing about how it is driven.
    pub scenery: Vec<Prop>,
    /// The land somebody chose for it; without, [`Track::lies`] says where it belongs.
    pub biome: Option<Biome>,
}

/// Why a text is not taken as a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Something else altogether.
    NotATrack,
    /// A letter is wrong or missing.
    Damaged,
    TooLarge,
    /// It has something in it that this version of the game does not know.
    Newer,
}

/// What is wrong with a track. The numbers are places in [`Track::parts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fault {
    TooManyPieces,
    /// There is not exactly one start.
    Start,
    /// The road ends after this piece without a finish.
    OpenEnd(usize),
    /// The piece that begins where this one ends is not as steep there.
    Step(usize),
    /// These two fill the same place.
    Overlap(usize, usize),
    /// Not on the way from start to finish.
    Loose(usize),
    TooLow(usize),
    TooHigh(usize),
    /// The piece does not exist in this surface, with rails or with a pad at the side.
    NoSuchKind(usize),
    /// It lies between the cells of the grid.
    Askew(usize),
    TooFar(usize),
}

impl Fault {
    /// The parts it is about.
    #[must_use]
    pub fn parts(self) -> [Option<usize>; 2] {
        match self {
            Self::TooManyPieces | Self::Start => [None; 2],
            Self::Overlap(a, b) => [Some(a), Some(b)],
            Self::OpenEnd(i)
            | Self::Step(i)
            | Self::Loose(i)
            | Self::TooLow(i)
            | Self::TooHigh(i)
            | Self::NoSuchKind(i)
            | Self::Askew(i)
            | Self::TooFar(i) => [Some(i), None],
        }
    }
}

/// Why a road that ends beside another piece does not go on into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// The piece begins so many levels higher.
    Level(i32),
    /// It begins there, but goes another way.
    Facing,
}

/// Who fills which cells: at the middle of a cell, from and to which level by whom.
#[derive(Clone, Debug, Default)]
pub struct Site(HashMap<(i32, i32), Vec<Fill>>);
type Fill = (i32, i32, usize);

impl Site {
    /// Who fills some of what `part` would.
    pub fn against<'a>(&'a self, part: &'a Placed) -> impl Iterator<Item = usize> + 'a {
        part.cells().flat_map(|(cell, low, high)| {
            let here = self.0.get(&cell).map_or(&[][..], |filled| filled);
            here.iter()
                .filter(move |&&(from, to, _)| low < to && from < high)
                .map(|&(.., who)| who)
        })
    }

    pub fn fill(&mut self, part: &Placed, who: usize) {
        for (cell, low, high) in part.cells() {
            self.0.entry(cell).or_default().push((low, high, who));
        }
    }

    pub fn clear(&mut self, part: &Placed, who: usize) {
        for (cell, low, high) in part.cells() {
            if let Some(filled) = self.0.get_mut(&cell)
                && let Some(i) = filled.iter().position(|&f| f == (low, high, who))
            {
                filled.swap_remove(i);
            }
        }
    }
}

/// The way through a track that [`Track::check`] found good, or a stretch of one that is still being
/// built ([`Track::stretch`]).
#[derive(Clone, Debug)]
pub struct Course {
    /// The parts in the order they are driven, and the metres at which each begins.
    pub parts: Vec<Placed>,
    pub begins: Vec<f32>,
    pub length: f32,
    /// The checkpoints and at last the finish, if there is one.
    pub gates: Vec<Gate>,
    checkpoints: usize,
}

/// A car that starts on a piece starts this far into it (metres).
pub const ROLL_IN: f32 = 3.0;

/// A line to be crossed.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    /// Metres along the course.
    pub along: f32,
    pub frame: Frame,
}

impl Course {
    /// Every pad on the way, in metres along it, and where across.
    #[must_use]
    pub fn pads(&self) -> Vec<(Push, Side)> {
        let parts = self.parts.iter().zip(&self.begins);
        let pads = parts.flat_map(|(part, begin)| {
            part.pads().map(move |pad| {
                let (from, to) = (begin + pad.from, begin + pad.to);
                (Push { from, to, ..pad }, part.pad)
            })
        });
        pads.collect()
    }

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
        let finishes = |part: &Placed| part.piece().role == Role::Finish;
        Self {
            checkpoints: gates.len() - usize::from(parts.last().is_some_and(finishes)),
            parts,
            begins,
            length,
            gates,
        }
    }

    /// How many checkpoints there are before the finish.
    #[must_use]
    pub fn checkpoints(&self) -> usize {
        self.checkpoints
    }

    /// The finish line; a stretch of a track has none.
    #[must_use]
    pub fn finish(&self) -> Option<&Gate> {
        self.gates.get(self.checkpoints)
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
        let piece = self.parts[0].piece();
        match piece.role {
            Role::Start => piece.spawn,
            // All four wheels on the road.
            _ => ROLL_IN,
        }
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
            let loose = part.surface != Surface::Tarmac && !piece.dirt;
            let aside = part.pad != Side::Middle && piece.pads.is_empty();
            if loose || aside || part.rails && !piece.rails {
                faults.push(Fault::NoSuchKind(i));
            }
            if part.cells().any(|(_, low, _)| low < LOWEST - 1) {
                faults.push(Fault::TooLow(i));
            }
            if part.at.level > HIGHEST {
                faults.push(Fault::TooHigh(i));
            }
            if !part.at.on_grid() {
                faults.push(Fault::Askew(i));
            }
            if part.at.x.abs().max(part.at.z.abs()) > FARTHEST {
                faults.push(Fault::TooFar(i));
            }
        }
        let mut site = Site::default();
        for (i, part) in self.parts.iter().enumerate() {
            for other in site.against(part) {
                let fault = Fault::Overlap(other, i);
                if !faults.contains(&fault) {
                    faults.push(fault);
                }
            }
            site.fill(part, i);
        }
        let entries = self.entries();
        for (i, part) in self.parts.iter().enumerate() {
            let next = entries.get(&part.exit()).map(|&next| self.parts[next]);
            if next.is_some_and(|next| next.piece().enters != part.piece().leaves) {
                faults.push(Fault::Step(i));
            }
        }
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
                Some(&next) if !order.contains(&next) => order.push(next),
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

    /// Which part begins where.
    fn entries(&self) -> HashMap<Spot, usize> {
        let parts = self.parts.iter().enumerate();
        parts.map(|(i, part)| (part.at, i)).collect()
    }

    /// The parts from `first` on, as the road leads.
    #[must_use]
    pub fn along(&self, first: usize) -> Vec<usize> {
        let entries = self.entries();
        let mut order = vec![first];
        while let Some(&next) = entries.get(&self.parts[order[order.len() - 1]].exit())
            && !order.contains(&next)
        {
            order.push(next);
        }
        order
    }

    /// The parts that lead to `last`, and `last`.
    #[must_use]
    pub fn up_to(&self, last: usize) -> Vec<usize> {
        let exits: HashMap<Spot, usize> = (self.parts.iter().enumerate())
            .map(|(i, part)| (part.exit(), i))
            .collect();
        let mut order = vec![last];
        while let Some(&before) = exits.get(&self.parts[order[order.len() - 1]].at)
            && !order.contains(&before)
        {
            order.push(before);
        }
        order.reverse();
        order
    }

    #[must_use]
    pub fn start(&self) -> Option<usize> {
        let is_start = |part: &Placed| part.piece().role == Role::Start;
        self.parts.iter().position(is_start)
    }

    /// Where the road ends: every part but the finish that nothing follows.
    #[must_use]
    pub fn ends(&self) -> Vec<usize> {
        let entries = self.entries();
        let open = |&i: &usize| {
            let part = &self.parts[i];
            part.piece().role != Role::Finish && !entries.contains_key(&part.exit())
        };
        (0..self.parts.len()).filter(open).collect()
    }

    /// The piece that a road ending at `spot` almost leads into.
    #[must_use]
    pub fn miss(&self, spot: Spot) -> Option<(usize, Miss)> {
        self.parts.iter().enumerate().find_map(|(i, part)| {
            let at = part.at;
            let miss = if at.turn == spot.turn {
                Miss::Level(at.level - spot.level)
            } else if at.level == spot.level {
                Miss::Facing
            } else {
                return None;
            };
            let there = (at.x, at.z) == (spot.x, spot.z) && at != spot;
            there.then_some((i, miss))
        })
    }

    /// The road from `first` on as far as it goes, to try it while it is being built; with the
    /// faults it may have, but for steps, at which it ends.
    #[must_use]
    pub fn stretch(&self, first: usize) -> Course {
        let mut parts: Vec<Placed> = Vec::new();
        for i in self.along(first) {
            let part = self.parts[i];
            if (parts.last()).is_some_and(|last| last.piece().leaves != part.piece().enters) {
                break;
            }
            parts.push(part);
        }
        Course::new(parts)
    }

    /// The way through the parts in the order they are listed, without a look at the grid: for
    /// tests, where a road may cross itself.
    #[must_use]
    pub fn way(&self) -> Option<Course> {
        let last = self.parts.last()?;
        (last.piece().role == Role::Finish).then(|| Course::new(self.parts.clone()))
    }

    /// Names the road, whoever built it and in whatever order: what times belong to. What stands
    /// around it does not count.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        let mut order = self.start().map(|first| self.along(first));
        order = order.filter(|order| order.len() == self.parts.len());
        let parts = match order {
            Some(order) => order.iter().map(|&i| self.parts[i]).collect(),
            None => self.parts.clone(),
        };
        let mut hasher = crate::hash::Hasher::default();
        hasher.bytes(road_text(&parts).as_bytes());
        // The shape of a piece the kit does not have belongs to the road that has it.
        for part in &parts {
            if usize::from(part.piece) >= KIT_PIECES {
                part.piece().hash_into(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// The track in a few letters and digits, to be stored and shared: a section for the road, and
    /// if something stands around it, one for that, after a dot, and one for the land that was chosen
    /// for it. Each begins with its name.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = road_text(&self.parts);
        if !self.scenery.is_empty() {
            let mut bytes = Vec::new();
            for prop in &self.scenery {
                bytes.extend([prop.kind, prop.turn]);
                push(&mut bytes, prop.x);
                push(&mut bytes, prop.z);
            }
            text.push('.');
            text.push_str(SCENERY);
            letters(&sealed(bytes), &mut text);
        }
        if let Some(biome) = self.biome {
            text.push('.');
            text.push_str(BIOME);
            letters(&sealed(vec![biome.number()]), &mut text);
        }
        text
    }

    /// Reads what [`Self::to_text`] wrote, in this version or an older one. It may still be a track
    /// that nobody can drive.
    ///
    /// # Errors
    ///
    /// Why it cannot be read.
    pub fn from_text(text: &str) -> Result<Self, Unread> {
        let text = text.trim().to_ascii_lowercase();
        if !text.starts_with(ROAD) {
            // A later form of the road, perhaps.
            let later = text.strip_prefix('t').is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_digit()) && rest.len() > 4
            });
            return Err(if later {
                Unread::Newer
            } else {
                Unread::NotATrack
            });
        }
        if text.len() > LONGEST_TEXT {
            return Err(Unread::TooLarge);
        }
        let mut track = Self::default();
        for section in text.split('.') {
            if let Some(road) = section.strip_prefix(ROAD) {
                track.parts = read_road(bytes_of(road)?)?;
            } else if let Some(scenery) = section.strip_prefix(SCENERY) {
                track.scenery = read_scenery(&bytes_of(scenery)?)?;
            } else if let Some(biome) = section.strip_prefix(BIOME) {
                track.biome = Some(read_biome(&bytes_of(biome)?)?);
            } else {
                return Err(Unread::Newer);
            }
        }
        Ok(track)
    }
}

/// The names of the sections. A section that has to be read otherwise gets another name.
const ROAD: &str = "t1";
const SCENERY: &str = "s1";
const BIOME: &str = "b1";
/// Without i, l, o and u, which are misread.
const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
/// Where the road's text begins if it does not say so.
const ORIGIN: Spot = Spot {
    x: 0,
    level: 2,
    z: 0,
    turn: 0,
};

fn push(bytes: &mut Vec<u8>, value: i32) {
    bytes.extend((value.clamp(-30_000, 30_000) as i16).to_le_bytes());
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(7u8, |sum, &b| sum.rotate_left(3) ^ b)
}

fn sealed(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.push(sum(&bytes));
    bytes
}

/// Five bits a letter.
fn letters(bytes: &[u8], text: &mut String) {
    let (mut held, mut count) = (0u32, 0);
    for &byte in bytes {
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
}

fn bytes_of(text: &str) -> Result<Vec<u8>, Unread> {
    let mut bytes = Vec::new();
    let (mut held, mut count) = (0u32, 0);
    for letter in text.bytes() {
        let value = LETTERS.iter().position(|&l| l == letter);
        held = held << 5 | value.ok_or(Unread::Damaged)? as u32;
        count += 5;
        if count >= 8 {
            count -= 8;
            bytes.push((held >> count) as u8);
        }
    }
    let last = bytes.pop().ok_or(Unread::Damaged)?;
    if sum(&bytes) == last {
        Ok(bytes)
    } else {
        Err(Unread::Damaged)
    }
}

/// Dirt, rails, ice, and a pad at the left or right, each a bit of the second byte of a piece. Bits 2
/// to 4 say where it stands. Ice and the sides came later: before, their bits were always 0.
const DIRT: u8 = 1;
const RAILS: u8 = 1 << 1;
const ICE: u8 = 1 << 5;
const PAD_LEFT: u8 = 1 << 6;
const PAD_RIGHT: u8 = 1 << 7;

fn kind_of(part: &Placed) -> u8 {
    let surface = match part.surface {
        Surface::Tarmac => 0,
        Surface::Dirt => DIRT,
        Surface::Ice => ICE,
    };
    let pad = match part.pad {
        Side::Middle => 0,
        Side::Left => PAD_LEFT,
        Side::Right => PAD_RIGHT,
    };
    surface | pad | if part.rails { RAILS } else { 0 }
}

/// A piece that follows the one before it needs no place, so that most take one byte: its number,
/// and whether a second byte with its kind (and its place, if it stands apart) comes.
fn road_text(parts: &[Placed]) -> String {
    let mut bytes = Vec::new();
    let mut follows = ORIGIN;
    let mut kind = 0;
    for part in parts {
        let now = kind_of(part);
        let apart = part.at != follows;
        let more = apart || now != kind;
        bytes.push(part.piece | u8::from(more) << 7);
        if more {
            bytes.push(now | u8::from(apart) << 2 | part.at.turn << 3);
        }
        if apart {
            for value in [part.at.x, part.at.level, part.at.z] {
                push(&mut bytes, value);
            }
        }
        kind = now;
        follows = part.exit();
    }
    let mut text = String::from(ROAD);
    letters(&sealed(bytes), &mut text);
    text
}

fn read_road(bytes: Vec<u8>) -> Result<Vec<Placed>, Unread> {
    let mut bytes = bytes.into_iter();
    let mut parts: Vec<Placed> = Vec::new();
    let mut kind = 0;
    while let Some(first) = bytes.next() {
        let piece = first & 127;
        if usize::from(piece) >= PIECES.len() {
            return Err(Unread::Newer);
        }
        if parts.len() >= MOST_PIECES {
            return Err(Unread::TooLarge);
        }
        let mut at = parts.last().map_or(ORIGIN, Placed::exit);
        if first & 128 != 0 {
            let second = bytes.next().ok_or(Unread::Damaged)?;
            kind = second & (DIRT | RAILS | ICE | PAD_LEFT | PAD_RIGHT);
            if kind & (DIRT | ICE) == DIRT | ICE || kind & PAD_LEFT != 0 && kind & PAD_RIGHT != 0 {
                return Err(Unread::Newer);
            }
            if second & 4 != 0 {
                let mut value = || {
                    let mut byte = || bytes.next().ok_or(Unread::Damaged);
                    Ok(i32::from(i16::from_le_bytes([byte()?, byte()?])))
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
            surface: match kind & (DIRT | ICE) {
                DIRT => Surface::Dirt,
                ICE => Surface::Ice,
                _ => Surface::Tarmac,
            },
            rails: kind & RAILS != 0,
            pad: match kind & (PAD_LEFT | PAD_RIGHT) {
                PAD_LEFT => Side::Left,
                PAD_RIGHT => Side::Right,
                _ => Side::Middle,
            },
        });
    }
    Ok(parts)
}

fn read_biome(bytes: &[u8]) -> Result<Biome, Unread> {
    let [number] = bytes else {
        return Err(Unread::Damaged);
    };
    BIOMES
        .get(usize::from(*number))
        .copied()
        .ok_or(Unread::Newer)
}

fn read_scenery(bytes: &[u8]) -> Result<Vec<Prop>, Unread> {
    let (rows, rest) = bytes.as_chunks::<6>();
    if !rest.is_empty() {
        return Err(Unread::Damaged);
    }
    if rows.len() > MOST_PROPS {
        return Err(Unread::TooLarge);
    }
    let prop = |&[kind, turn, x0, x1, z0, z1]: &[u8; 6]| {
        if usize::from(kind) >= PROPS.len() || turn > 7 {
            return Err(Unread::Newer);
        }
        Ok(Prop {
            kind,
            x: i32::from(i16::from_le_bytes([x0, x1])),
            z: i32::from(i16::from_le_bytes([z0, z1])),
            turn,
        })
    };
    rows.iter().map(prop).collect()
}

/// Builds a track by hand, piece after piece: for tests and the proving ground.
#[derive(Clone, Debug)]
pub struct Builder {
    pub track: Track,
    pub next: Spot,
    pub surface: Surface,
    pub rails: bool,
    /// Where the pads of what comes lie.
    pub pad: Side,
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
            pad: Side::Middle,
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
            pad: if piece.pads.is_empty() {
                Side::Middle
            } else {
                self.pad
            },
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
        assert_eq!(Track::from_text(&text), Ok(track.clone()));
        // A piece that stands apart keeps its place.
        let mut apart = track.clone();
        apart.parts[5].at.x += 40;
        assert_eq!(Track::from_text(&apart.to_text()), Ok(apart));
        // What stands around it is kept, and does not make it another road.
        let mut furnished = track.clone();
        furnished.scenery = vec![
            Prop {
                kind: 4,
                x: -30,
                z: 12,
                turn: 5
            };
            3
        ];
        assert_eq!(
            Track::from_text(&furnished.to_text()),
            Ok(furnished.clone())
        );
        assert_eq!(furnished.fingerprint(), track.fingerprint());
        // So is the land somebody chose for it.
        for biome in BIOMES {
            let mut lies = furnished.clone();
            lies.biome = Some(biome);
            assert_eq!(Track::from_text(&lies.to_text()), Ok(lies.clone()));
            assert_eq!(lies.fingerprint(), track.fingerprint());
            assert_eq!(lies.lies(), biome);
        }
        // So are ice, rails on it, and where a pad lies; and they make it another road.
        let mut icy = track.clone();
        icy.parts[2].surface = Surface::Ice;
        icy.parts[2].rails = true;
        for pad in [Side::Left, Side::Right] {
            let mut builder = Builder::new(6).with("start");
            builder.pad = pad;
            icy.parts.push(builder.with("boost").track.parts[1]);
        }
        assert_eq!(Track::from_text(&icy.to_text()), Ok(icy.clone()));
        assert_ne!(icy.fingerprint(), track.fingerprint());
        let mut damaged = text.into_bytes();
        damaged[9] = if damaged[9] == b'0' { b'1' } else { b'0' };
        let damaged = String::from_utf8(damaged).expect("letters");
        assert_eq!(Track::from_text(&damaged), Err(Unread::Damaged));
        assert_eq!(Track::from_text("t1"), Err(Unread::Damaged));
    }

    #[test]
    fn a_text_that_cannot_be_read_says_why() {
        let sealed_text = |bytes: Vec<u8>| {
            let mut text = String::from(ROAD);
            letters(&sealed(bytes), &mut text);
            Track::from_text(&text)
        };
        assert_eq!(sealed_text(vec![PIECES.len() as u8]), Err(Unread::Newer));
        // Dirt and ice at once.
        assert_eq!(sealed_text(vec![3 | 128, 1 | 1 << 5]), Err(Unread::Newer));
        assert_eq!(sealed_text(vec![3; MOST_PIECES + 1]), Err(Unread::TooLarge));
        let long = format!("t1{}", "0".repeat(LONGEST_TEXT));
        assert_eq!(Track::from_text(&long), Err(Unread::TooLarge));
        assert_eq!(Track::from_text("hello"), Err(Unread::NotATrack));
        assert_eq!(Track::from_text("t2abcdefgh"), Err(Unread::Newer));
        let mut text = format!("{}.{BIOME}", sample().to_text());
        letters(&sealed(vec![BIOMES.len() as u8]), &mut text);
        assert_eq!(Track::from_text(&text), Err(Unread::Newer));
        let more = format!("{}.w1abc", sample().to_text());
        assert_eq!(Track::from_text(&more), Err(Unread::Newer));
    }

    #[test]
    fn a_road_has_one_name_in_any_order() {
        let track = sample();
        let mut shuffled = track.clone();
        shuffled.parts.reverse();
        assert_eq!(shuffled.fingerprint(), track.fingerprint());
        shuffled.parts[2].rails ^= true;
        assert_ne!(shuffled.fingerprint(), track.fingerprint());
    }

    #[test]
    fn ice_and_a_pad_at_the_side_need_a_piece_that_has_them() {
        let mut track = sample();
        track.parts[0].surface = Surface::Ice;
        track.parts[2].pad = Side::Left;
        let faults = track.check().unwrap_err();
        assert_eq!(faults, [Fault::NoSuchKind(0), Fault::NoSuchKind(2)]);
    }

    #[test]
    fn a_piece_between_the_cells_or_far_out_is_a_fault() {
        let mut track = sample();
        track.parts[3].at.x += 1;
        assert!(track.check().unwrap_err().contains(&Fault::Askew(3)));
        let mut track = sample();
        for part in &mut track.parts {
            part.at.x += 1000;
        }
        assert!(track.check().unwrap_err().contains(&Fault::TooFar(0)));
    }

    #[test]
    fn an_unfinished_road_can_be_followed() {
        let mut track = sample();
        track.parts.pop();
        let gate = track.parts.remove(7);
        let ends = track.ends();
        assert_eq!(ends, [6, track.parts.len() - 1]);
        let course = track.stretch(0);
        assert_eq!((course.parts.len(), course.checkpoints()), (7, 0));
        assert!(course.finish().is_none());
        // A piece that begins at the end but a level too high is what the road just misses.
        track.parts.push(Placed {
            at: gate.at.step(0, 2, 0, 0),
            ..gate
        });
        let miss = track.miss(track.parts[6].exit());
        assert_eq!(miss, Some((track.parts.len() - 1, Miss::Level(2))));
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
                    pad: Side::Middle,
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
