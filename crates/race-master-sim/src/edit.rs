//! Building a track: operations on it as data, each of which can be taken back exactly.
//!
//! A [`Draft`] is a track somebody works on and everything that was done to it. All that can be done
//! to the road is one operation, [`Edit::Road`]: some pieces go and others come, together. Placing,
//! removing, moving, turning, copying and giving a piece another surface are all that, and so is a
//! stretch from the generator. What is there afterwards is always a track that can be written down
//! and read again, but it need not be one that can be driven: [`Track::check`] says that, and there
//! is no other rule book.

use crate::biome::Biome;
use crate::piece::{PIECES, Piece};
use crate::surface::Surface;
use crate::track::{
    FARTHEST, Fault, MOST_PIECES, MOST_PROPS, PROP_STEP, PROPS, Placed, Prop, Side, Spot, Track,
};

/// What is done to a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// The parts at `take` go and `give` comes. As many as go keep their places in the list, so that
    /// a piece that only moves stays the same one.
    Road { take: Vec<usize>, give: Vec<Placed> },
    /// The same for what stands around the track.
    Scenery { take: Vec<usize>, give: Vec<Prop> },
    /// It lies in another land; without one, where its road belongs.
    Land(Option<Biome>),
}

/// Why an edit is not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// There are as many pieces, or things around them, as a track may have.
    Full,
    /// It would lie outside of the grid, or between its cells.
    Outside,
    /// There is no such piece here to be taken away.
    Missing,
}

/// What an edit changed in a list: from `at` on, `out` went and `new` came.
#[derive(Clone, Debug)]
struct Patch<T> {
    at: usize,
    out: Vec<T>,
    new: Vec<T>,
}

impl<T: Clone + PartialEq> Patch<T> {
    fn between(before: &[T], after: &[T]) -> Self {
        let same = |(a, b): &(&T, &T)| a == b;
        let at = before.iter().zip(after).take_while(same).count();
        let tails = before[at..].iter().rev().zip(after[at..].iter().rev());
        let tail = tails.take_while(same).count();
        Self {
            at,
            out: before[at..before.len() - tail].to_vec(),
            new: after[at..after.len() - tail].to_vec(),
        }
    }

    fn back(&self, list: &mut Vec<T>) {
        list.splice(self.at..self.at + self.new.len(), self.out.iter().cloned());
    }

    fn again(&self, list: &mut Vec<T>) {
        list.splice(self.at..self.at + self.out.len(), self.new.iter().cloned());
    }
}

#[derive(Clone, Debug)]
struct Step {
    road: Patch<Placed>,
    scenery: Patch<Prop>,
    /// The land before and after.
    biome: [Option<Biome>; 2],
}

/// See the module.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    track: Track,
    done: Vec<Step>,
    undone: Vec<Step>,
}

/// `list` after the ones at `take` went and `give` came.
fn exchanged<T: Copy>(list: &[T], take: &[usize], give: &[T]) -> Vec<T> {
    let mut coming = give.iter();
    let mut result = Vec::with_capacity(list.len() + give.len());
    for (i, item) in list.iter().enumerate() {
        if take.contains(&i) {
            result.extend(coming.next());
        } else {
            result.push(*item);
        }
    }
    result.extend(coming);
    result
}

impl Draft {
    #[must_use]
    pub fn new(track: Track) -> Self {
        Self {
            track,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn track(&self) -> &Track {
        &self.track
    }

    /// Does `edit`; whether it changed anything. What stands where a new piece goes makes way for it.
    ///
    /// # Errors
    ///
    /// Why it is not done; then nothing has changed.
    pub fn apply(&mut self, edit: &Edit) -> Result<bool, No> {
        let after = self.after(edit)?;
        let step = Step {
            road: Patch::between(&self.track.parts, &after.parts),
            scenery: Patch::between(&self.track.scenery, &after.scenery),
            biome: [self.track.biome, after.biome],
        };
        if self.track == after {
            return Ok(false);
        }
        self.track = after;
        self.done.push(step);
        self.undone.clear();
        Ok(true)
    }

    /// The track as `edit` would leave it.
    ///
    /// # Errors
    ///
    /// As [`Self::apply`].
    pub fn after(&self, edit: &Edit) -> Result<Track, No> {
        let there = |take: &[usize], count: usize| take.iter().all(|&i| i < count);
        let mut after = self.track.clone();
        match edit {
            Edit::Road { take, give } => {
                if !there(take, after.parts.len()) {
                    return Err(No::Missing);
                }
                let give: Vec<Placed> = give.iter().map(|&part| fitting(part)).collect();
                for part in &give {
                    let far = part.at.x.abs().max(part.at.z.abs()) > FARTHEST;
                    if far || !part.at.on_grid() || usize::from(part.piece) >= PIECES.len() {
                        return Err(No::Outside);
                    }
                }
                after.parts = exchanged(&after.parts, take, &give);
                if after.parts.len() > MOST_PIECES && give.len() > take.len() {
                    return Err(No::Full);
                }
                after
                    .scenery
                    .retain(|prop| !give.iter().any(|part| prop.hits(part)));
            }
            Edit::Scenery { take, give } => {
                if !there(take, after.scenery.len()) {
                    return Err(No::Missing);
                }
                let most = (FARTHEST as f32 * crate::piece::CELL / 2.0 / PROP_STEP) as i32;
                let outside = |prop: &Prop| {
                    prop.x.abs().max(prop.z.abs()) > most
                        || usize::from(prop.kind) >= PROPS.len()
                        || prop.turn > 7
                };
                if give.iter().any(outside) {
                    return Err(No::Outside);
                }
                after.scenery = exchanged(&after.scenery, take, give);
                if after.scenery.len() > MOST_PROPS && give.len() > take.len() {
                    return Err(No::Full);
                }
            }
            Edit::Land(biome) => after.biome = *biome,
        }
        Ok(after)
    }

    /// Takes the last edit back; whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.done.pop() else {
            return false;
        };
        step.road.back(&mut self.track.parts);
        step.scenery.back(&mut self.track.scenery);
        self.track.biome = step.biome[0];
        self.undone.push(step);
        true
    }

    /// Does again what was taken back last; whether there was anything.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.undone.pop() else {
            return false;
        };
        step.road.again(&mut self.track.parts);
        step.scenery.again(&mut self.track.scenery);
        self.track.biome = step.biome[1];
        self.done.push(step);
        true
    }

    /// How many edits can be taken back and done again.
    #[must_use]
    pub fn history(&self) -> (usize, usize) {
        (self.done.len(), self.undone.len())
    }

    /// What would be wrong with the pieces of `give` if they came for those at `take`: the faults the
    /// check finds that are about them, but for what only says that the track is not finished yet.
    ///
    /// # Errors
    ///
    /// As [`Self::apply`].
    pub fn faults(&self, take: &[usize], give: &[Placed]) -> Result<Vec<Fault>, No> {
        let edit = Edit::Road {
            take: take.to_vec(),
            give: give.to_vec(),
        };
        let after = self.after(&edit)?;
        // Where the new ones are now: in the places of those that went, then at the end.
        let mut take = take.to_vec();
        take.sort_unstable();
        let kept = give.len().min(take.len());
        let first = after.parts.len() - (give.len() - kept);
        let new = |i: usize| take[..kept].contains(&i) || i >= first;
        let mut faults = after.check().err().unwrap_or_default();
        faults.retain(|fault| {
            let about = fault.parts().into_iter().flatten();
            // A step belongs to the piece behind the join too.
            let behind = match *fault {
                Fault::Step(i) => {
                    let next = after.parts[i].exit();
                    after.parts.iter().position(|part| part.at == next)
                }
                _ => None,
            };
            let unfinished = matches!(fault, Fault::Loose(_) | Fault::OpenEnd(_));
            !unfinished && about.chain(behind).any(new)
        });
        Ok(faults)
    }
}

/// `part` in a kind that exists: no dirt, no rails and no pad at the side where the piece has none.
#[must_use]
pub fn fitting(mut part: Placed) -> Placed {
    if let Some(piece) = PIECES.get(usize::from(part.piece)) {
        if !piece.dirt {
            part.surface = Surface::Tarmac;
        }
        part.rails &= piece.rails;
        if piece.pads.is_empty() {
            part.pad = Side::Middle;
        }
    }
    part
}

/// `parts` moved and turned as one, so that `from` comes to `to`.
#[must_use]
pub fn carried(parts: &[Placed], from: Spot, to: Spot) -> Vec<Placed> {
    let parts = parts.iter().map(|part| Placed {
        at: part.at.carried(from, to),
        ..*part
    });
    parts.collect()
}

/// The edit that puts `piece` in the place of the part `at` of `track`, and takes along what follows
/// it, so that the road stays whole.
#[must_use]
pub fn swapped(track: &Track, at: usize, piece: u8) -> Edit {
    let old = track.parts[at];
    let new = fitting(Placed { piece, ..old });
    let mut take = vec![at];
    take.extend(after(track, at));
    let rest: Vec<Placed> = take[1..].iter().map(|&i| track.parts[i]).collect();
    let mut give = vec![new];
    give.extend(carried(&rest, old.exit(), new.exit()));
    Edit::Road { take, give }
}

/// The edit that puts `piece` between the part `at` of `track` and what follows it, which moves on.
#[must_use]
pub fn inserted(track: &Track, at: usize, piece: u8) -> Edit {
    let before = track.parts[at];
    let new = fitting(Placed {
        piece,
        at: before.exit(),
        ..before
    });
    let take = after(track, at);
    let rest: Vec<Placed> = take.iter().map(|&i| track.parts[i]).collect();
    // The new one comes last, so that the others keep their places in the list.
    let mut give = carried(&rest, before.exit(), new.exit());
    give.push(new);
    Edit::Road { take, give }
}

/// The edit that takes the road from the part `first` to the part `last` out of `track` and closes
/// the gap.
#[must_use]
pub fn closed(track: &Track, first: usize, last: usize) -> Edit {
    let along = track.along(first);
    let count = 1 + along.iter().position(|&i| i == last).unwrap_or(0);
    let rest = after(track, along[count - 1]);
    let rest: Vec<usize> = rest
        .into_iter()
        .filter(|i| !along[..count].contains(i))
        .collect();
    let parts: Vec<Placed> = rest.iter().map(|&i| track.parts[i]).collect();
    let (from, to) = (track.parts[along[count - 1]].exit(), track.parts[first].at);
    // What moves takes its own places again, and the last places are free.
    let mut take = rest;
    take.extend(&along[..count]);
    take.sort_unstable();
    Edit::Road {
        take,
        give: carried(&parts, from, to),
    }
}

/// What follows the part `at`, unless the road goes round in a circle.
fn after(track: &Track, at: usize) -> Vec<usize> {
    let along = track.along(at);
    let last = track.parts[along[along.len() - 1]];
    if last.exit() == track.parts[at].at {
        return Vec::new();
    }
    along[1..].to_vec()
}

/// The piece that goes the other way round, if there is one: `bend-2-r` for `bend-2-l`.
#[must_use]
pub fn mirrored(piece: u8) -> Option<u8> {
    let id = &PIECES[usize::from(piece)].id;
    let other = (id.strip_suffix("-l").map(|stem| format!("{stem}-r")))
        .or_else(|| id.strip_suffix("-r").map(|stem| format!("{stem}-l")))?;
    Piece::number(&other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biome::BIOMES;
    use crate::hash::Chance;
    use crate::track::Builder;

    fn part(id: &str, at: Spot) -> Placed {
        Placed {
            piece: Piece::number(id).expect("a piece"),
            at,
            surface: Surface::Dirt,
            rails: true,
            pad: Side::Middle,
        }
    }

    /// Hundreds of edits, whatever they are, leave a track that can be written and read, and each is
    /// taken back and done again exactly.
    #[test]
    fn every_edit_is_undone_exactly() {
        let mut chance = Chance::new(7, 7);
        let mut draft = Draft::new(Builder::new(6).with("start").with("finish").track);
        let mut states = vec![draft.track().clone()];
        while states.len() < 400 {
            let count = draft.track().parts.len();
            let some = |chance: &mut Chance, count: usize| -> Vec<usize> {
                (0..count).filter(|_| chance.happens(0.1)).collect()
            };
            let anywhere = |chance: &mut Chance| {
                let turn = chance.below(4) as u8;
                Spot {
                    x: chance.below(60) as i32 * 2 - 60 + i32::from(turn % 2),
                    level: chance.below(30) as i32,
                    z: chance.below(60) as i32 * 2 - 60 + i32::from(turn % 2),
                    turn,
                }
            };
            let piece = |chance: &mut Chance, at| Placed {
                piece: chance.below(PIECES.len()) as u8,
                at,
                surface: Surface::ALL[chance.below(3)],
                rails: chance.happens(0.5),
                pad: [Side::Middle, Side::Left, Side::Right][chance.below(3)],
            };
            let edit = match chance.below(7) {
                0 | 1 => {
                    let at = match draft.track().ends().first() {
                        Some(&end) if chance.happens(0.7) => draft.track().parts[end].exit(),
                        _ => anywhere(&mut chance),
                    };
                    Edit::Road {
                        take: Vec::new(),
                        give: vec![piece(&mut chance, at)],
                    }
                }
                2 => Edit::Road {
                    take: some(&mut chance, count),
                    give: Vec::new(),
                },
                3 => {
                    let take = some(&mut chance, count);
                    let parts: Vec<Placed> = take.iter().map(|&i| draft.track().parts[i]).collect();
                    let from = anywhere(&mut chance);
                    let give = carried(&parts, from, from.step(2, 1, 4, 1));
                    Edit::Road { take, give }
                }
                4 if count > 0 => {
                    let other = chance.below(PIECES.len()) as u8;
                    swapped(draft.track(), chance.below(count), other)
                }
                5 => Edit::Land(BIOMES.get(chance.below(BIOMES.len() + 1)).copied()),
                _ => {
                    let take = some(&mut chance, draft.track().scenery.len());
                    let give = Prop {
                        kind: chance.below(PROPS.len()) as u8,
                        x: chance.below(200) as i32 - 100,
                        z: chance.below(200) as i32 - 100,
                        turn: chance.below(8) as u8,
                    };
                    Edit::Scenery {
                        take,
                        give: vec![give],
                    }
                }
            };
            if draft.apply(&edit) != Ok(true) {
                assert_eq!(
                    draft.track(),
                    &states[states.len() - 1],
                    "a refused edit: {edit:?}"
                );
                continue;
            }
            let track = draft.track();
            assert_eq!(Track::from_text(&track.to_text()).as_ref(), Ok(track));
            let faults = track.check().err().unwrap_or_default();
            let odd = |f: &Fault| matches!(f, Fault::Askew(_) | Fault::NoSuchKind(_));
            assert!(!faults.iter().any(odd), "{faults:?}");
            states.push(track.clone());
        }
        for state in states.iter().rev().skip(1) {
            assert!(draft.undo());
            assert_eq!(draft.track(), state);
        }
        assert!(!draft.undo());
        for state in &states[1..] {
            assert!(draft.redo());
            assert_eq!(draft.track(), state);
        }
        assert!(!draft.redo());
    }

    #[test]
    fn a_new_edit_forgets_what_was_taken_back() {
        let mut draft = Draft::new(Builder::new(6).with("start").track);
        let next = draft.track().parts[0].exit();
        let add = |id| Edit::Road {
            take: Vec::new(),
            give: vec![part(id, next)],
        };
        assert_eq!(draft.apply(&add("straight")), Ok(true));
        draft.undo();
        assert_eq!(draft.apply(&add("boost")), Ok(true));
        assert_eq!(draft.history(), (1, 0));
        // A boost comes in tarmac only.
        assert_eq!(draft.track().parts[1].surface, Surface::Tarmac);
    }

    #[test]
    fn what_does_not_fit_is_known_before_it_is_placed() {
        let track = Builder::new(6)
            .with("start")
            .with("straight-2")
            .with("climb-in")
            .track;
        let draft = Draft::new(track.clone());
        let end = track.parts[2].exit();
        let faults = |id: &str, at| draft.faults(&[], &[part(id, at)]);
        assert_eq!(faults("climb", end), Ok(vec![]));
        assert_eq!(faults("straight", end), Ok(vec![Fault::Step(2)]));
        let inside = track.parts[1].at;
        assert_eq!(faults("bend-1-r", inside), Ok(vec![Fault::Overlap(1, 3)]));
        assert_eq!(faults("climb", Spot { x: 1, ..end }), Err(No::Outside));
        // A piece that is moved is not in its own way.
        let moved = part("straight-2", inside.step(0, 0, 0, 2).step(0, 0, -2, 0));
        let found = draft.faults(&[1], &[moved]).expect("inside");
        assert!(!found.contains(&Fault::Overlap(1, 1)), "{found:?}");
    }

    #[test]
    fn another_piece_takes_along_what_follows() {
        let track = Builder::new(6)
            .with("start")
            .with("bend-2-r")
            .with("loop-l")
            .with("finish")
            .track;
        let mut draft = Draft::new(track);
        for id in ["bend-4-l", "climb-in", "straight"] {
            let edit = swapped(draft.track(), 1, Piece::number(id).expect("a piece"));
            assert_eq!(draft.apply(&edit), Ok(true));
            let parts = &draft.track().parts;
            for (part, next) in parts.iter().zip(&parts[1..]) {
                assert_eq!(part.exit(), next.at);
            }
        }
        assert!(draft.track().check().is_ok());
    }

    #[test]
    fn a_piece_goes_in_between_and_out_again() {
        let track = Builder::new(6)
            .with("start")
            .with("bend-2-r")
            .with("loop-l")
            .with("finish")
            .track;
        let print = track.fingerprint();
        let mut draft = Draft::new(track);
        let jump = Piece::number("jump-1").expect("a piece");
        assert_eq!(draft.apply(&inserted(draft.track(), 1, jump)), Ok(true));
        assert!(draft.track().check().is_ok());
        let order = draft.track().along(0);
        assert_eq!(draft.track().parts[order[2]].piece, jump);
        let edit = closed(draft.track(), order[2], order[2]);
        assert_eq!(draft.apply(&edit), Ok(true));
        assert_eq!(draft.track().fingerprint(), print);
        // Two at once, and the last one.
        let edit = closed(draft.track(), 1, 2);
        assert_eq!(draft.apply(&edit), Ok(true));
        assert!(draft.track().check().is_ok() && draft.track().parts.len() == 2);
        let edit = closed(draft.track(), 1, 1);
        assert_eq!(draft.apply(&edit), Ok(true));
        assert_eq!(draft.track().parts.len(), 1);
    }

    #[test]
    fn a_road_makes_room_for_itself() {
        let mut draft = Draft::new(Builder::new(6).with("start").track);
        let rock = Prop {
            kind: 0,
            x: 0,
            z: -14,
            turn: 0,
        };
        let bank = Prop {
            kind: 5,
            x: 0,
            z: -14,
            turn: 0,
        };
        let put = Edit::Scenery {
            take: Vec::new(),
            give: vec![rock, bank],
        };
        assert_eq!(draft.apply(&put), Ok(true));
        let next = draft.track().parts[0].exit();
        let road = Edit::Road {
            take: Vec::new(),
            give: vec![part("straight-2", next)],
        };
        assert_eq!(draft.apply(&road), Ok(true));
        // A sandbank is low enough to stay.
        assert_eq!(draft.track().scenery, [bank]);
        draft.undo();
        assert_eq!(draft.track().scenery, [rock, bank]);
    }
}
