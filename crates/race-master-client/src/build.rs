//! Building a track: what is in the hand and where it would go, what is chosen, what is wrong with
//! the road, and whether it can be driven. It says what the check of the simulation says and knows no
//! rules of its own. [`crate::game`] owns it and shows it.

use crate::camera::{Crane, View};
use crate::controls::{self, Controls};
use crate::models::{ORANGE, TEAL, vec3};
use crate::palette::{self, title};
use crate::stage::Overlay;
use race_master_sim::biome::Biome;
use race_master_sim::driver::{Aim, Line, SKILLS};
use race_master_sim::edit::{
    Draft, Edit, No, carried, closed, fitting, inserted, mirrored, swapped,
};
use race_master_sim::generate::{LEVELS, Stretch, TrackId};
use race_master_sim::medals::{Medals, Trial};
use race_master_sim::piece::{Join, PIECES, Role};
use race_master_sim::run::Run;
use race_master_sim::surface::Surface;
use race_master_sim::track::{
    Course, Fault, HIGHEST, LOWEST, MOST_PIECES, Miss, PROP_STEP, PROPS, Placed, Prop, ROLL_IN,
    Side, Spot, Track,
};
use render_engine::glam::{Mat4, Vec2, Vec3};
use std::collections::BTreeSet;
use std::sync::Arc;
use web_time::{Duration, Instant};

pub const RED: Vec3 = Vec3::new(1.5, 0.10, 0.05);
const GREEN: Vec3 = Vec3::new(0.10, 1.3, 0.55);
const WHITE: Vec3 = Vec3::new(0.95, 1.0, 1.0);
/// Metres of a half cell and of a level.
const HALF: f32 = 16.0;
const HIGH: f32 = 4.0;
/// Seconds without a change after which the drivers try the track.
const CALM: f32 = 0.6;
/// How much of a frame they, or the generator, may take: this, and more only of a slow one.
const WORK: Duration = Duration::from_millis(4);

/// The time there is for work beside a frame that lasts `seconds`.
pub fn beside(seconds: f32) -> Duration {
    WORK.max(Duration::from_secs_f32(seconds.max(0.0) * 0.15))
}
/// The pointer has to go so far (layout pixels) before it aims again after a piece was laid.
const STAY: f32 = 24.0;

/// What a click lays.
#[derive(Clone, Debug, PartialEq)]
pub enum Hand {
    Piece(u8),
    /// One of [`PROPS`].
    Thing(u8),
    /// Pieces that were picked up (they still lie at `take`) or copied (`take` is empty).
    Parts {
        take: Vec<usize>,
        parts: Vec<Placed>,
    },
}

/// Something of the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Part(usize),
    Prop(usize),
}

/// What the hand holds, where it would go now.
#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    pub parts: Vec<Placed>,
    pub prop: Option<Prop>,
    pub faults: Vec<Fault>,
    pub no: Option<No>,
    /// It goes on from an open end.
    pub joined: bool,
}

impl Ghost {
    /// Why it cannot be laid. A road that does not go on smoothly can be: the next edit may mend it.
    fn refused(&self) -> bool {
        let bad = |fault: &Fault| !matches!(fault, Fault::Step(_));
        self.no.is_some() || self.faults.iter().any(bad)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Good,
    Bad,
}

/// Words at a place in the world.
#[derive(Clone, Debug)]
pub struct Note {
    pub at: Vec3,
    pub text: String,
    pub kind: Kind,
}

/// What only the game can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// From the start, or from the part under the pointer.
    Drive {
        here: bool,
    },
    Menu,
}

pub struct Builder {
    /// Its place on the shelf.
    pub id: u64,
    pub name: String,
    pub draft: Draft,
    pub crane: Crane,
    pub hand: Hand,
    surface: Surface,
    rails: bool,
    /// Where the pads of what is laid lie.
    pad: Side,
    /// Left versions of the pieces that have two.
    left: bool,
    /// For what is laid apart from the road.
    turn: u8,
    pub level: i32,
    /// The open end where the road goes on.
    end: Option<usize>,
    /// The hand goes to the open end, wherever the pointer is, until that moves away from here.
    parked: Option<Vec2>,
    pub hover: Option<Hit>,
    pub ghost: Option<Ghost>,
    pub chosen: Vec<usize>,
    pub prop: Option<usize>,
    pub faults: Vec<Fault>,
    pub course: Option<Arc<Course>>,
    /// The drivers on their way, or how they fared.
    pub trial: Option<Trial>,
    /// The road the trial is about.
    judged: u64,
    pub stretch: Option<Stretch>,
    /// How hard the generator's stretches are.
    pub hardness: u8,
    /// Counts up with every change.
    pub revision: u32,
    calm: f32,
    pub said: Option<String>,
    pointer: Vec2,
    drag: Option<Drag>,
    /// The ghost's faults are looked up again only when it goes somewhere else.
    looked: Option<(u32, Ghost)>,
    /// How the pointer looked at the world last: from where, along which ray, and whether it aims.
    sight: Option<(View, Vec3, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    Turn,
    Slide,
}

/// The hand is over the sea at `level`: the middle of the nearest cell.
fn cell(at: Vec3) -> (i32, i32) {
    let even = |v: f32| (v / HALF / 2.0).round() as i32 * 2;
    let odd = |v: f32| ((v / HALF - 1.0) / 2.0).round() as i32 * 2 + 1;
    (even(at.x), odd(at.z))
}

/// The spot at which a piece enters the cell with this middle.
fn into(cell: (i32, i32), level: i32, turn: u8) -> Spot {
    let middle = Spot {
        x: cell.0,
        level,
        z: cell.1,
        turn,
    };
    middle.step(0, 0, -1, 0)
}

fn spot(at: Spot) -> Vec3 {
    vec3(at.place())
}

/// Looking the way a road goes there.
fn facing(at: Spot) -> Mat4 {
    let turn = -std::f32::consts::FRAC_PI_2 * f32::from(at.turn);
    Mat4::from_translation(spot(at)) * Mat4::from_rotation_y(turn)
}

/// Where a ray from `eye` comes to this height.
fn level_with(eye: Vec3, ray: Vec3, height: f32) -> Option<Vec3> {
    let far = (height - eye.y) / ray.y;
    (far > 0.0 && far < 5000.0).then(|| eye + ray * far)
}

fn through(eye: Vec3, ray: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = ray.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-6 {
        return None;
    }
    let from = eye - a;
    let u = from.dot(p) / det;
    let q = from.cross(ab);
    let v = ray.dot(q) / det;
    let far = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0).then_some(far)
}

fn join(join: Join) -> &'static str {
    match join {
        Join::Flat => "level",
        Join::Up => "climbing",
        Join::Down => "falling",
    }
}

impl Builder {
    pub fn new(id: u64, name: String, mut track: Track) -> Self {
        // Another piece of dirt must not lead to another land under the builder's hands.
        track.biome = Some(track.lies());
        let mut this = Self {
            id,
            name,
            draft: Draft::new(track),
            crane: Crane::new(Vec3::ZERO, 0.0),
            hand: Hand::Piece(palette::GROUPS[0].pieces[0]),
            surface: Surface::Tarmac,
            rails: true,
            pad: Side::Middle,
            left: false,
            turn: 0,
            level: 6,
            end: None,
            parked: Some(Vec2::ZERO),
            hover: None,
            ghost: None,
            chosen: Vec::new(),
            prop: None,
            faults: Vec::new(),
            course: None,
            trial: None,
            judged: 0,
            stretch: None,
            hardness: 1,
            revision: 0,
            calm: 0.0,
            said: None,
            pointer: Vec2::ZERO,
            drag: None,
            looked: None,
            sight: None,
        };
        this.changed();
        let track = this.draft.track();
        if track.parts.len() > 3 {
            let (at, radius) = this.middle();
            this.crane.show(at, radius);
        } else if let Some(end) = this.end {
            let at = this.track().parts[end].exit();
            this.crane = Crane::new(spot(at), f32::from(at.turn) * std::f32::consts::FRAC_PI_2);
        }
        this.crane.arrive();
        this
    }

    /// A start line, and nothing else.
    pub fn fresh() -> Track {
        let start = PIECES.iter().position(|piece| piece.role == Role::Start);
        let part = Placed {
            piece: start.unwrap_or(0) as u8,
            at: Spot {
                level: 6,
                ..Spot::default()
            },
            surface: Surface::Tarmac,
            rails: true,
            pad: Side::Middle,
        };
        Track {
            parts: vec![part],
            biome: Some(Biome::Sea),
            ..Track::default()
        }
    }

    pub fn track(&self) -> &Track {
        self.draft.track()
    }

    fn middle(&self) -> (Vec3, f32) {
        let places = self.track().parts.iter();
        let places = places.flat_map(|part| [spot(part.at), spot(part.exit())]);
        let (low, high) = places.fold((Vec3::MAX, Vec3::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        if low.x > high.x {
            return (Vec3::ZERO, 60.0);
        }
        ((low + high) / 2.0, (high - low).length() / 2.0)
    }

    /// Looks at everything anew after the track changed.
    fn changed(&mut self) {
        self.revision += 1;
        self.calm = 0.0;
        let track = self.draft.track();
        (self.course, self.faults) = match track.check() {
            Ok(course) => (Some(Arc::new(course)), Vec::new()),
            Err(faults) => (None, faults),
        };
        let print = track.fingerprint();
        if print != self.judged {
            self.judged = print;
            self.trial = None;
        }
        let ends = track.ends();
        if !self.end.is_some_and(|end| ends.contains(&end)) {
            self.end = ends.last().copied();
        }
        let (parts, props) = (track.parts.len(), track.scenery.len());
        self.chosen.retain(|&i| i < parts);
        self.prop = self.prop.filter(|&i| i < props);
        self.hover = None;
        self.stretch = None;
        if let Hand::Parts { take, .. } = &self.hand
            && !take.is_empty()
        {
            self.hand = Hand::Piece(palette::GROUPS[0].pieces[0]);
        }
    }

    /// Whether nothing has changed for a moment.
    pub fn calm(&self) -> bool {
        self.calm > CALM
    }

    fn say(&mut self, what: impl Into<String>) {
        self.said = Some(what.into());
    }

    fn edit(&mut self, edit: &Edit) -> bool {
        match self.draft.apply(edit) {
            Ok(true) => {
                self.changed();
                true
            }
            Ok(false) => false,
            Err(no) => {
                self.say(refusal(no));
                false
            }
        }
    }

    /// The part whose way in is here.
    fn part_at(&self, at: Spot) -> Option<usize> {
        self.track().parts.iter().position(|part| part.at == at)
    }

    /// The medals of the track as it is, if the drivers are through; `own` is the builder's time.
    pub fn medals(&self, own: Option<u32>) -> Option<Medals> {
        self.trial.as_ref()?.medals(own)
    }

    // What the player does.

    pub fn act(&mut self, action: &str) -> Option<Order> {
        match action {
            controls::MENU => return self.let_go(),
            controls::BUILD => return Some(Order::Drive { here: false }),
            controls::HERE => return Some(Order::Drive { here: true }),
            controls::LAY => self.lay(true),
            controls::UNLAY => self.unlay(),
            controls::UNDO | controls::REDO => {
                let done = if action == controls::UNDO {
                    self.draft.undo()
                } else {
                    self.draft.redo()
                };
                if done {
                    self.chosen.clear();
                    self.prop = None;
                    self.changed();
                    self.parked = Some(self.pointer);
                }
            }
            controls::PREVIOUS => self.other(-1, 0),
            controls::FOLLOWING => self.other(1, 0),
            controls::ROW_UP | controls::ROW_DOWN => self.other(0, 1),
            controls::TURN_LEFT => self.turn(3),
            controls::TURN_RIGHT => self.turn(1),
            controls::MIRROR => self.mirror(),
            controls::RAISE => self.raise(1),
            controls::LOWER => self.raise(-1),
            controls::SURFACE => self.surface(),
            controls::RAILS => self.rails(),
            controls::REMOVE => self.remove(),
            controls::COPY => self.pick_up(true),
            controls::MOVE => self.pick_up(false),
            controls::STRETCH => self.stretch(),
            controls::NEXT_END => self.next_end(),
            controls::ABOVE => self.crane.above(),
            controls::SIDE => self.crane.side(),
            controls::TO_END => self.show_end(),
            _ => {}
        }
        None
    }

    /// Drops what is chosen or carried; with neither, the menu is wanted.
    fn let_go(&mut self) -> Option<Order> {
        if !self.chosen.is_empty() || self.prop.is_some() {
            self.chosen.clear();
            self.prop = None;
        } else if self.stretch.take().is_none() {
            if !matches!(self.hand, Hand::Parts { .. }) {
                return Some(Order::Menu);
            }
            self.hand = Hand::Piece(palette::GROUPS[0].pieces[0]);
        }
        None
    }

    /// The one with this number from the palette: into the hand, or in the place of the chosen one.
    pub fn take_piece(&mut self, piece: u8) {
        let left = PIECES[usize::from(piece)].id.ends_with("-l");
        let other = mirrored(piece).filter(|_| left != self.left);
        let piece = other.unwrap_or(piece);
        if let [one] = self.chosen[..] {
            let at = self.track().parts[one].at;
            self.edit(&swapped(self.track(), one, piece));
            self.chosen = self.part_at(at).into_iter().collect();
        } else {
            self.chosen.clear();
            self.parked = Some(self.pointer);
        }
        self.prop = None;
        self.hand = Hand::Piece(piece);
    }

    /// The track lies in another land.
    pub fn lie(&mut self, biome: Biome) {
        self.edit(&Edit::Land(Some(biome)));
    }

    pub fn take_thing(&mut self, kind: u8) {
        self.chosen.clear();
        self.prop = None;
        self.parked = None;
        self.hand = Hand::Thing(kind);
    }

    fn other(&mut self, right: i32, down: i32) {
        match (&self.hand, &self.chosen[..]) {
            (Hand::Thing(kind), []) => {
                let count = PROPS.len() as i32;
                self.take_thing((i32::from(*kind) + right).rem_euclid(count) as u8);
            }
            (hand, chosen) => {
                let now = match (hand, chosen) {
                    (_, &[one]) => self.track().parts[one].piece,
                    (Hand::Piece(piece), _) => *piece,
                    _ => palette::GROUPS[0].pieces[0],
                };
                self.take_piece(palette::beside(now, right, down));
            }
        }
    }

    /// Lays what is in the hand where its ghost is; `by_key` between the chosen piece and what
    /// follows it, if one is chosen.
    pub fn lay(&mut self, by_key: bool) {
        if let (true, &[one], Hand::Piece(piece)) = (by_key, &self.chosen[..], &self.hand) {
            let at = self.track().parts[one].exit();
            if self.edit(&inserted(self.track(), one, *piece)) {
                self.chosen = self.part_at(at).into_iter().collect();
            }
            return;
        }
        // Keys can come faster than pictures: the last piece may have been laid since.
        let (view, ray, aimed) =
            (self.sight).unwrap_or_else(|| (self.crane.view(), Vec3::NEG_Y, false));
        self.aim(&view, ray, aimed);
        let Some(ghost) = self.ghost.clone() else {
            self.say("There is no open end: point at the sea");
            return;
        };
        if ghost.refused() {
            // The same words as at the ghost, which may be out of the picture.
            let why = self.ghost_note(&ghost).text;
            self.say(why);
            return;
        }
        if let Some(prop) = ghost.prop {
            self.edit(&Edit::Scenery {
                take: Vec::new(),
                give: vec![prop],
            });
            return;
        }
        let take = match &self.hand {
            Hand::Parts { take, .. } => take.clone(),
            _ => Vec::new(),
        };
        let moved = !take.is_empty();
        let last = ghost.parts[ghost.parts.len() - 1];
        let (take, give) = numbered(&take, &ghost.parts);
        if !self.edit(&Edit::Road { take, give }) {
            return;
        }
        if moved {
            self.chosen = (ghost.parts.iter())
                .filter_map(|part| self.part_at(part.at))
                .collect();
        }
        if let Some(end) = self.part_at(last.at)
            && self.track().ends().contains(&end)
        {
            self.end = Some(end);
        }
        // The next one offers itself behind it, wherever the pointer is.
        self.parked = Some(self.pointer);
        self.level = last.exit().level;
        self.turn = last.exit().turn;
    }

    /// Takes the chosen pieces out and closes the gap; without any, the last piece of the road.
    fn unlay(&mut self) {
        if self.prop.is_some() {
            return self.remove();
        }
        let track = self.track();
        if let Some(&one) = self.chosen.first() {
            // From the first to the last of them, as the road leads.
            let whole = track.along(track.up_to(one)[0]);
            let places: Option<Vec<usize>> = (self.chosen.iter())
                .map(|i| whole.iter().position(|j| j == i))
                .collect();
            let Some((first, last)) = places.as_ref().and_then(|places| {
                let (first, last) = (*places.iter().min()?, *places.iter().max()?);
                (last - first + 1 == places.len()).then_some((first, last))
            }) else {
                return self.remove();
            };
            let edit = closed(track, whole[first], whole[last]);
            if self.edit(&edit) {
                self.chosen.clear();
            }
            return;
        }
        let end = self.end.or_else(|| {
            let start = track.start().filter(|_| !track.parts.is_empty());
            track
                .along(start.or(track.parts.len().checked_sub(1))?)
                .pop()
        });
        let Some(end) = end else { return };
        let at = track.parts[end].at;
        let take = Edit::Road {
            take: vec![end],
            give: Vec::new(),
        };
        if self.edit(&take) {
            let before = self.track().parts.iter().position(|p| p.exit() == at);
            self.end = before.or(self.end);
            self.parked = Some(self.pointer);
        }
    }

    fn remove(&mut self) {
        if let Some(prop) = self.prop.take() {
            self.edit(&Edit::Scenery {
                take: vec![prop],
                give: Vec::new(),
            });
        } else if !self.chosen.is_empty() {
            let take = std::mem::take(&mut self.chosen);
            self.edit(&Edit::Road {
                take,
                give: Vec::new(),
            });
        } else {
            self.say("Click a piece first, then take it out");
        }
    }

    /// Changes the chosen pieces; they stay chosen.
    fn change(&mut self, give: Vec<Placed>) {
        let mut take = self.chosen.clone();
        take.sort_unstable();
        if self.edit(&Edit::Road {
            take,
            give: give.clone(),
        }) {
            self.chosen = give
                .iter()
                .filter_map(|part| self.part_at(part.at))
                .collect();
        }
    }

    /// The chosen parts by their numbers.
    fn chosen_parts(&self) -> Vec<Placed> {
        let mut chosen = self.chosen.clone();
        chosen.sort_unstable();
        chosen.iter().map(|&i| self.track().parts[i]).collect()
    }

    fn change_prop(&mut self, to: impl Fn(Prop) -> Prop) {
        if let Some(i) = self.prop {
            let give = vec![to(self.track().scenery[i])];
            self.edit(&Edit::Scenery {
                take: vec![i],
                give,
            });
        }
    }

    fn turn(&mut self, by: u8) {
        if self.prop.is_some() {
            return self.change_prop(|prop| Prop {
                turn: (prop.turn + by) % 8,
                ..prop
            });
        }
        let parts = self.chosen_parts();
        if let Some(first) = parts.first().map(|part| part.at) {
            // About the middle of the first one's first cell.
            let to = first.step(0, 0, 1, by).step(0, 0, -1, 0);
            return self.change(carried(&parts, first, to));
        }
        let joined = self.ghost.as_ref().is_some_and(|ghost| ghost.joined);
        match self.hand {
            Hand::Thing(_) => self.turn = (self.turn + by) % 8,
            // At the end of a road only the way it goes on can be chosen.
            Hand::Piece(piece) if joined => {
                let left = PIECES[usize::from(piece)].id.ends_with("-l");
                if !PIECES[usize::from(piece)].pads.is_empty() {
                    self.pad = shifted(self.pad, by == 1);
                } else if left != (by == 3) || mirrored(piece).is_none() {
                    self.mirror();
                }
            }
            _ => self.turn = (self.turn + by) % 4,
        }
    }

    fn mirror(&mut self) {
        let one = match self.chosen[..] {
            [one] => Some(one),
            _ => None,
        };
        let piece = match (one, &self.hand) {
            (Some(one), _) => self.track().parts[one].piece,
            (None, Hand::Piece(piece)) => *piece,
            _ => return,
        };
        if !PIECES[usize::from(piece)].pads.is_empty() {
            // Its pad goes from the middle to the left and the right.
            let next = |pad| match pad {
                Side::Middle => Side::Left,
                Side::Left => Side::Right,
                Side::Right => Side::Middle,
            };
            match one {
                Some(one) => {
                    let part = self.track().parts[one];
                    let pad = next(part.pad);
                    self.change(vec![Placed { pad, ..part }]);
                }
                None => self.pad = next(self.pad),
            }
            return;
        }
        let Some(other) = mirrored(piece) else {
            self.say("This piece has no left and right");
            return;
        };
        self.left = PIECES[usize::from(other)].id.ends_with("-l");
        self.take_piece(other);
    }

    fn raise(&mut self, by: i32) {
        let parts = self.chosen_parts();
        if let Some(first) = parts.first().map(|part| part.at) {
            return self.change(carried(&parts, first, first.step(0, by, 0, 0)));
        }
        if self.ghost.as_ref().is_some_and(|ghost| ghost.joined) {
            self.say("The road says how high it goes on: pieces that climb and fall change it");
            return;
        }
        self.level = (self.level + by).clamp(LOWEST, HIGHEST);
    }

    fn surface(&mut self) {
        let other = |surface| match surface {
            Surface::Tarmac => Surface::Dirt,
            Surface::Dirt => Surface::Ice,
            Surface::Ice => Surface::Tarmac,
        };
        let parts = self.chosen_parts();
        let Some(first) = parts.first() else {
            self.surface = other(self.surface);
            return;
        };
        let loose = |part: &&Placed| part.surface != Surface::Tarmac;
        let surface = other(parts.iter().find(loose).unwrap_or(first).surface);
        if surface != Surface::Tarmac && !parts.iter().any(|part| part.piece().dirt) {
            self.say("This piece is made of tarmac only");
        }
        self.change(parts.iter().map(|&p| Placed { surface, ..p }).collect());
    }

    fn rails(&mut self) {
        let parts = self.chosen_parts();
        if parts.is_empty() {
            self.rails = !self.rails;
            return;
        }
        if !parts.iter().any(|part| part.piece().rails) {
            self.say("This piece has no rails");
        }
        let rails = !parts.iter().any(|part| part.rails);
        self.change(parts.iter().map(|&p| Placed { rails, ..p }).collect());
    }

    fn pick_up(&mut self, copy: bool) {
        if self.chosen.is_empty() {
            self.say("Click a piece first; hold Shift to choose more");
            return;
        }
        // In the order of the road, so that the first one leads.
        let track = self.track();
        let mut take = self.chosen.clone();
        take.sort_unstable();
        let first = take.iter().find(|&&i| {
            let enters = track.parts[i].at;
            !take.iter().any(|&j| track.parts[j].exit() == enters)
        });
        let lead = first.copied().unwrap_or(take[0]);
        let along = track.along(lead);
        take.sort_by_key(|i| along.iter().position(|j| j == i).unwrap_or(usize::MAX));
        let parts: Vec<Placed> = take.iter().map(|&i| track.parts[i]).collect();
        if copy {
            take.clear();
        }
        let at = parts[0].at;
        self.turn = at.turn;
        self.level = at.level;
        self.hand = Hand::Parts { take, parts };
        self.chosen.clear();
        self.parked = None;
    }

    /// Asks the generator to go on.
    fn stretch(&mut self) {
        if self.stretch.take().is_some() {
            return;
        }
        let Some(end) = self.end else {
            self.say("There is no open end to go on from");
            return;
        };
        if self.track().parts[end].piece().leaves != Join::Flat {
            self.say("The machine goes on from a level road only");
            return;
        }
        let id = TrackId {
            seed: crate::any_seed(),
            level: self.hardness,
        };
        self.stretch = Some(Stretch::new(self.track(), end, id));
    }

    pub fn harder(&mut self) {
        self.hardness = (self.hardness + 1) % LEVELS;
    }

    fn next_end(&mut self) {
        let ends = self.track().ends();
        let at = self.end.and_then(|end| ends.iter().position(|&e| e == end));
        self.end = ends
            .get(at.map_or(0, |at| (at + 1) % ends.len().max(1)))
            .copied();
        self.show_end();
    }

    fn show_end(&mut self) {
        self.parked = Some(self.pointer);
        if let Some(end) = self.end {
            self.crane.look_at(spot(self.track().parts[end].exit()));
        } else {
            let (at, radius) = self.middle();
            self.crane.show(at, radius);
        }
    }

    /// A click into the world; `more` adds to what is chosen.
    pub fn click(&mut self, more: bool) {
        let aims = self
            .parked
            .is_none_or(|from| from.distance(self.pointer) > STAY);
        match self.hover.filter(|_| aims || self.chosen.is_empty()) {
            Some(Hit::Prop(prop)) => {
                self.chosen.clear();
                self.prop = Some(prop);
            }
            Some(Hit::Part(part)) => {
                self.prop = None;
                if !more {
                    self.chosen = vec![part];
                } else if let Some(at) = self.chosen.iter().position(|&i| i == part) {
                    self.chosen.remove(at);
                } else {
                    // All of the road in between, if there is one.
                    let anchor = self.chosen.last().copied().unwrap_or(part);
                    let track = self.track();
                    let between = [(anchor, part), (part, anchor)].iter().find_map(|&(a, b)| {
                        let along = track.along(a);
                        let to = along.iter().position(|&i| i == b)?;
                        Some(along[..=to].to_vec())
                    });
                    for i in between.unwrap_or_else(|| vec![part]) {
                        if !self.chosen.contains(&i) {
                            self.chosen.push(i);
                        }
                    }
                }
            }
            None if !self.chosen.is_empty() || self.prop.is_some() => {
                self.chosen.clear();
                self.prop = None;
            }
            None => self.lay(false),
        }
    }

    pub fn drag(&mut self, drag: Option<Drag>) {
        self.drag = drag;
    }

    /// The pointer went here, in a picture this many pixels high.
    pub fn point(&mut self, at: Vec2, height: f32) {
        let by = (at - self.pointer) * 720.0 / height;
        self.pointer = at;
        match self.drag {
            Some(Drag::Turn) => self.crane.turn(by),
            Some(Drag::Slide) => self.crane.slide(Vec2::new(-by.x, by.y) * 0.00125),
            None => {}
        }
    }

    /// Everything that goes on by itself; `aimed` is false while the pointer is on a panel.
    pub fn play(&mut self, seconds: f32, keys: &Controls, size: Vec2, aimed: bool) {
        let held = |more, less| {
            f32::from(u8::from(keys.held(more))) - f32::from(u8::from(keys.held(less)))
        };
        let slide = Vec2::new(
            held(controls::EAST, controls::WEST) + keys.axis(0),
            held(controls::NORTH, controls::SOUTH) - keys.axis(1),
        );
        if slide != Vec2::ZERO {
            self.crane.slide(slide * seconds * 0.9);
        }
        let turn = Vec2::new(keys.axis(2), keys.axis(3));
        if turn != Vec2::ZERO {
            self.crane.turn(turn * seconds * 330.0);
        }
        self.crane.zoom(keys.trigger() * seconds * 9.0);
        self.calm += seconds;
        let view = self.crane.follow(seconds);
        if (self.parked).is_some_and(|from| from.distance(self.pointer) > STAY) && aimed {
            self.parked = None;
        }
        let ray = view.ray(self.pointer, size);
        self.hover = (aimed && self.drag.is_none())
            .then(|| self.hit(view.eye, ray))
            .flatten();
        self.sight = Some((view, ray, aimed));
        self.aim(&view, ray, aimed);
        self.work(beside(seconds));
        if let Some(end) = self.parked.and(self.end) {
            // The end the road goes on from stays in the picture.
            let at = spot(self.track().parts[end].exit());
            // The tools and the palette cover the lower part of it.
            let seen = view.project(at, size).map(|seen| seen / size);
            let (low, high) = (Vec2::new(0.19, 0.25), Vec2::new(0.81, 0.62));
            if seen.is_none_or(|at| at.cmplt(low).any() || at.cmpgt(high).any()) {
                self.crane.look_at(at);
            }
        }
    }

    /// The first thing a ray meets.
    fn hit(&self, eye: Vec3, ray: Vec3) -> Option<Hit> {
        let mut nearest = (f32::MAX, None);
        for (i, part) in self.track().parts.iter().enumerate() {
            let frames = &part.piece().frames;
            let edge = |i: usize| {
                let frame = part.frame(frames[i]);
                let (at, out) = (vec3(frame.at), vec3(frame.right()) * (frame.half + 1.0));
                [at - out, at + out]
            };
            let mut last = edge(0);
            for j in 1..frames.len() {
                let next = edge(j);
                for corners in [[last[0], last[1], next[0]], [next[0], last[1], next[1]]] {
                    if let Some(far) = through(eye, ray, corners)
                        && far < nearest.0
                    {
                        nearest = (far, Some(Hit::Part(i)));
                    }
                }
                last = next;
            }
        }
        for (i, prop) in self.track().scenery.iter().enumerate() {
            let kind = prop.kind();
            // A ball about its middle will do.
            let radius = kind.height.max(kind.radius) * 0.5;
            let middle = vec3(prop.place()) + Vec3::Y * kind.height / 2.0;
            let along = (middle - eye).dot(ray);
            let off = (eye + ray * along).distance(middle);
            if along > 0.0 && off < radius && along < nearest.0 {
                nearest = (along, Some(Hit::Prop(i)));
            }
        }
        nearest.1
    }

    /// Finds out where what is in the hand would go.
    fn aim(&mut self, view: &View, ray: Vec3, aimed: bool) {
        let aims = aimed && self.parked.is_none();
        if self.stretch.is_some() || !self.chosen.is_empty() || self.prop.is_some() {
            self.ghost = None;
            return;
        }
        if let Hand::Thing(kind) = self.hand {
            let at = level_with(view.eye, ray, 0.0).filter(|_| aims);
            self.ghost = at.map(|at| Ghost {
                parts: Vec::new(),
                prop: Some(Prop {
                    kind,
                    x: (at.x / PROP_STEP).round() as i32,
                    z: (at.z / PROP_STEP).round() as i32,
                    turn: self.turn,
                }),
                faults: Vec::new(),
                no: None,
                joined: false,
            });
            let parts = &self.draft.track().parts;
            let hits = |prop: Prop| parts.iter().any(|part| prop.hits(part));
            if let Some(ghost) = &mut self.ghost
                && ghost.prop.is_some_and(hits)
            {
                ghost.no = Some(No::Outside);
            }
            return;
        }
        let (take, parts) = match &self.hand {
            Hand::Piece(piece) => (
                Vec::new(),
                vec![Placed {
                    piece: *piece,
                    at: Spot::default(),
                    surface: self.surface,
                    rails: self.rails,
                    pad: self.pad,
                }],
            ),
            Hand::Parts { take, parts } => (take.clone(), parts.clone()),
            Hand::Thing(_) => return,
        };
        let track = self.track();
        let starts = parts[0].piece().role == Role::Start;
        let exit = |end: usize| track.parts[end].exit();
        let mut to = None;
        if aims {
            // An open end draws the hand to it.
            let near = track.ends().into_iter().filter(|end| !take.contains(end));
            let near = near.filter_map(|end| {
                let at = exit(end);
                let ahead = spot(at.step(0, 0, 1, 0));
                let there = level_with(view.eye, ray, ahead.y)?;
                Some((there.distance(ahead), end))
            });
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, end)) = near.filter(|&(far, _)| far < 40.0 && !starts) {
                to = Some((exit(end), true));
                self.end = Some(end);
            } else if self.hover.is_none() {
                let at = level_with(view.eye, ray, self.level as f32 * HIGH);
                to = at.map(|at| (into(cell(at), self.level, self.turn), false));
            }
        } else if let Some(end) = self.end.filter(|end| !take.contains(end) && !starts) {
            to = Some((exit(end), true));
        }
        let Some((to, joined)) = to else {
            self.ghost = None;
            return;
        };
        let parts: Vec<Placed> = carried(&parts, parts[0].at, to)
            .into_iter()
            .map(fitting)
            .collect();
        let mut ghost = Ghost {
            parts,
            prop: None,
            faults: Vec::new(),
            no: None,
            joined,
        };
        if let Some((revision, looked)) = &self.looked
            && *revision == self.revision
            && looked.parts == ghost.parts
        {
            ghost = Ghost {
                joined,
                ..looked.clone()
            };
        } else {
            let (take, give) = numbered(&take, &ghost.parts);
            match self.draft.faults(&take, &give) {
                Ok(faults) => ghost.faults = faults,
                Err(no) => ghost.no = Some(no),
            }
            let two = starts && self.track().start().is_some_and(|i| !take.contains(&i));
            if two && ghost.no.is_none() {
                ghost.faults.insert(0, Fault::Start);
            }
            self.looked = Some((self.revision, ghost.clone()));
        }
        self.ghost = Some(ghost);
    }

    /// The drivers need not wait: nobody changes the track while it is driven.
    pub fn hurry(&mut self) {
        self.calm = CALM * 2.0;
    }

    /// The generator or the drivers go on for `time`.
    pub fn work(&mut self, time: Duration) {
        let until = Instant::now() + time;
        if let Some(stretch) = &mut self.stretch {
            let mut new = None;
            while new.is_none() && Instant::now() < until {
                new = stretch.step();
            }
            match new {
                Some(Some(give)) => {
                    let last = give[give.len() - 1].at;
                    let edit = Edit::Road {
                        take: Vec::new(),
                        give,
                    };
                    if self.edit(&edit) {
                        self.end = self.part_at(last).or(self.end);
                        self.parked = Some(self.pointer);
                    }
                }
                Some(None) => {
                    self.stretch = None;
                    self.say("The machine finds no way on from here: there is too little room");
                }
                None => {}
            }
            return;
        }
        let Some(course) = self.course.as_ref().filter(|_| self.calm > CALM) else {
            return;
        };
        let track = self.draft.track();
        let trial = self
            .trial
            .get_or_insert_with(|| Trial::new(track.clone(), Run::new(Arc::clone(course)), None));
        while !trial.done() && Instant::now() < until {
            trial.step(40);
        }
    }

    /// A run from the start, or from the piece under the pointer or chosen. An unfinished road is
    /// driven as far as it goes.
    pub fn run(&self, here: bool) -> Option<Run> {
        let track = self.track();
        let under = match self.hover {
            Some(Hit::Part(part)) => Some(part),
            _ => None,
        };
        let from = self.chosen.first().copied().or(under).or_else(|| {
            let end = self.end?;
            // The last piece alone is a short pleasure.
            let way = track.up_to(end);
            Some(way[way.len().saturating_sub(3)])
        });
        let Some(from) = from.filter(|_| here) else {
            if let Some(course) = &self.course {
                return Some(Run::new(Arc::clone(course)));
            }
            let first = track.start().or((!track.parts.is_empty()).then_some(0))?;
            return Some(Run::new(Arc::new(track.stretch(first))));
        };
        let part = track.parts[from];
        let find = |course: &Course| course.parts.iter().position(|p| *p == part);
        let whole = self.course.clone();
        let course = whole.unwrap_or_else(|| Arc::new(track.stretch(track.up_to(from)[0])));
        let (course, at) = if let Some(at) = find(&course) {
            (course, at)
        } else {
            (Arc::new(track.stretch(from)), 0)
        };
        if at == 0 && part.piece().role == Role::Start {
            return Some(Run::new(course));
        }
        let along = course.begins[at] + ROLL_IN;
        let speed = if at == 0 {
            30.0
        } else {
            Line::new(&course, &SKILLS[1], 0.0).expected(along)
        };
        Some(Run::from(course, along, speed))
    }

    // What is shown.

    /// What is wrong, in words.
    pub fn explain(&self, fault: Fault) -> String {
        let track = self.track();
        let after = |i: usize| track.parts.get(i);
        let name = |i: usize| after(i).map_or("piece".to_owned(), |p| title(p.piece()));
        match fault {
            Fault::TooManyPieces => format!("More than {MOST_PIECES} pieces"),
            Fault::Start if track.start().is_none() => "The track has no start".to_owned(),
            Fault::Start => "A track has one start".to_owned(),
            Fault::OpenEnd(i) => match track.miss(track.parts[i].exit()) {
                Some((_, Miss::Level(up))) => {
                    let (levels, how) = (up.abs(), if up > 0 { "too low" } else { "too high" });
                    let s = if levels == 1 { "" } else { "s" };
                    format!("The road ends here, {levels} level{s} {how} for the next piece")
                }
                Some((_, Miss::Facing)) => {
                    "The road ends here: the piece it meets goes another way".to_owned()
                }
                None => "The road ends here, without a finish".to_owned(),
            },
            Fault::Step(i) => {
                let Some(part) = after(i) else {
                    return "The road has a kink here".to_owned();
                };
                let next = track.parts.iter().find(|next| next.at == part.exit());
                let enters = next.map_or(Join::Flat, |next| next.piece().enters);
                let leaves = join(part.piece().leaves);
                format!("The road is {leaves} here, but goes on {}", join(enters))
            }
            Fault::Overlap(a, b) => format!("{} and {} are in each other's way", name(a), name(b)),
            Fault::Loose(_) => "No road leads here from the start".to_owned(),
            Fault::TooLow(_) => "Too close to the water".to_owned(),
            Fault::TooHigh(_) => "Too high up".to_owned(),
            Fault::NoSuchKind(i) => format!("{} does not come like this", name(i)),
            Fault::Askew(_) => "This lies between the cells".to_owned(),
            Fault::TooFar(_) => "Too far out at sea".to_owned(),
        }
    }

    /// The faults worth a pin of their own: of pieces that are all loose together only the first,
    /// and the open end only when it is one by mistake.
    pub fn told(&self) -> Vec<Fault> {
        let track = self.track();
        let loose = |i: usize| self.faults.contains(&Fault::Loose(i));
        let mut faults = self.faults.clone();
        faults.retain(|&fault| match fault {
            Fault::Loose(i) => {
                let at = track.parts[i].at;
                let before = track.parts.iter().position(|part| part.exit() == at);
                !before.is_some_and(loose)
            }
            Fault::OpenEnd(i) => track.miss(track.parts[i].exit()).is_some(),
            _ => true,
        });
        faults
    }

    /// Where a fault is.
    fn place(&self, fault: Fault) -> Option<Vec3> {
        let track = self.track();
        let part = |i: usize| track.parts.get(i);
        let middle = |i: usize| {
            let part = part(i)?;
            let frame = part.frame(part.piece().at(part.piece().length / 2.0));
            Some(vec3(frame.at))
        };
        match fault {
            Fault::Overlap(a, b) => {
                let (a, b) = (part(a)?, part(b)?);
                let theirs: Vec<_> = b.cells().collect();
                let shared = a.cells().find_map(|(cell, low, high)| {
                    let same =
                        |&&(c, l, h): &&((i32, i32), i32, i32)| c == cell && low < h && l < high;
                    let (_, l, _) = theirs.iter().find(same)?;
                    Some((cell, low.max(*l) + 1))
                });
                let ((x, z), level) = shared?;
                Some(Vec3::new(
                    x as f32 * HALF,
                    level as f32 * HIGH,
                    z as f32 * HALF,
                ))
            }
            Fault::Step(i) | Fault::OpenEnd(i) => Some(spot(part(i)?.exit())),
            _ => middle(fault.parts()[0]?),
        }
    }

    /// The words that stand in the world.
    pub fn notes(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        for fault in self.told().into_iter().take(6) {
            if let Some(at) = self.place(fault) {
                notes.push(Note {
                    at: at + Vec3::Y * 9.0,
                    text: self.explain(fault),
                    kind: Kind::Bad,
                });
            }
        }
        if let (Some(trial), Some(course)) = (&self.trial, &self.course) {
            // Whether a pad is worth the way to it decides whether it asks for anything.
            if trial.done() {
                for ((pad, side), aim) in course.pads().iter().zip(&trial.aims) {
                    let text = match (side, aim) {
                        (Side::Middle, Aim::Pass) => "Gold is faster without this pad",
                        (Side::Middle, _) => continue,
                        (_, Aim::Pass) => "Not worth it: Gold leaves this pad",
                        _ => "Gold goes for this pad",
                    };
                    notes.push(Note {
                        at: vec3(course.at(pad.from).at) + Vec3::Y * 6.0,
                        text: text.to_owned(),
                        kind: Kind::Plain,
                    });
                }
            }
            for (skill, run) in trial.drivers.iter().enumerate() {
                if let Err(trouble) = run {
                    let at = vec3(course.at(trouble.along().min(course.length)).at);
                    notes.push(Note {
                        at: at + Vec3::Y * (9.0 + 5.0 * skill as f32),
                        text: format!("The {} driver falls here", SKILLS[skill].name),
                        kind: Kind::Plain,
                    });
                }
            }
        }
        if let Some(ghost) = &self.ghost {
            notes.push(self.ghost_note(ghost));
        }
        notes
    }

    fn ghost_note(&self, ghost: &Ghost) -> Note {
        if let Some(prop) = ghost.prop {
            let free = ghost.no.is_none();
            return Note {
                at: vec3(prop.place()) + Vec3::Y * (prop.kind().height + 6.0),
                text: if free {
                    prop.kind().name.to_owned()
                } else {
                    "The road goes through here".to_owned()
                },
                kind: if free { Kind::Good } else { Kind::Bad },
            };
        }
        let (first, last) = (ghost.parts[0], ghost.parts[ghost.parts.len() - 1]);
        let name = if ghost.parts.len() == 1 {
            title(first.piece())
        } else {
            format!("{} pieces", ghost.parts.len())
        };
        let level = first.at.level;
        let at = spot(first.at.step(0, 0, 1, 0)) + Vec3::Y * 10.0;
        // The faults are those of the track with the ghost in it, whose parts have other numbers.
        let worst = ghost.faults.iter().find(|f| !matches!(f, Fault::Step(_)));
        let worst = worst.or(ghost.faults.first());
        let why = worst.map(|&fault| match fault {
            Fault::Start => "a track has one start".to_owned(),
            Fault::Overlap(..) => "another road is in its way".to_owned(),
            Fault::Step(_) => self.kink(&first, &last),
            fault => {
                let text = self.explain(fault);
                text[..1].to_lowercase() + &text[1..]
            }
        });
        let why = ghost.no.map(|no| refusal(no).to_owned()).or(why);
        let (text, kind) = match why {
            Some(why) => (format!("{name}: {why}"), Kind::Bad),
            None => (
                format!("{name}, level {level}, {} m up", level * 4),
                if ghost.joined {
                    Kind::Good
                } else {
                    Kind::Plain
                },
            ),
        };
        Note { at, text, kind }
    }

    /// Why the road has a kink before `first` or behind `last`.
    fn kink(&self, first: &Placed, last: &Placed) -> String {
        let parts = &self.track().parts;
        let before = parts.iter().find(|part| part.exit() == first.at);
        if let Some(before) = before
            && before.piece().leaves != first.piece().enters
        {
            let (road, wants) = (join(before.piece().leaves), join(first.piece().enters));
            return format!("it wants a {wants} road, and this one is {road}");
        }
        let after = parts.iter().find(|part| part.at == last.exit());
        let after = after.map_or(Join::Flat, |part| part.piece().enters);
        let leaves = join(last.piece().leaves);
        format!("it ends {leaves}, and the road goes on {}", join(after))
    }

    /// The colour of each part of the track.
    pub fn tint(&self, part: usize) -> Vec3 {
        if self.chosen.contains(&part) {
            return Vec3::new(0.35, 1.7, 1.8);
        }
        if let Hand::Parts { take, .. } = &self.hand
            && take.contains(&part)
        {
            return Vec3::splat(0.25);
        }
        let wrong = |fault: &Fault| {
            let hurts = matches!(
                fault,
                Fault::Overlap(..)
                    | Fault::TooLow(_)
                    | Fault::TooHigh(_)
                    | Fault::TooFar(_)
                    | Fault::NoSuchKind(_)
            );
            hurts && fault.parts().contains(&Some(part))
        };
        if self.faults.iter().any(wrong) {
            return Vec3::new(2.0, 0.40, 0.30);
        }
        if self.hover == Some(Hit::Part(part)) {
            return Vec3::splat(1.6);
        }
        Vec3::ONE
    }

    pub fn tint_prop(&self, prop: usize) -> Vec3 {
        if self.prop == Some(prop) {
            Vec3::new(0.35, 1.7, 1.8)
        } else if self.hover == Some(Hit::Prop(prop)) {
            Vec3::splat(1.6)
        } else {
            Vec3::ONE
        }
    }

    /// What is drawn over the track.
    pub fn overlay(&self) -> Overlay {
        let mut over = Overlay::default();
        let track = self.track();
        let joined = self.ghost.as_ref().filter(|ghost| ghost.joined);
        let joined = joined.map(|ghost| ghost.parts[0].at);
        for end in track.ends() {
            let at = track.parts[end].exit();
            if joined != Some(at) {
                let tint = if self.end == Some(end) {
                    TEAL * 1.6
                } else {
                    ORANGE
                };
                over.marks.push(("mark.open", facing(at), tint, 1.0));
            }
        }
        if let Some(ghost) = &self.ghost {
            self.show_ghost(ghost, &mut over);
        }
        let about = Mat4::from_rotation_y(-self.crane.turned());
        let pin = |at: Vec3| Mat4::from_translation(at) * about;
        for fault in self.told() {
            if let Some(at) = self.place(fault) {
                over.marks.push(("mark.fault", pin(at), RED, 1.0));
            }
        }
        if let (Some(trial), Some(course)) = (&self.trial, &self.course) {
            for trouble in trial.drivers.iter().filter_map(|run| run.as_ref().err()) {
                let at = vec3(course.at(trouble.along().min(course.length)).at);
                over.marks.push(("mark.fault", pin(at), ORANGE, 1.0));
            }
        }
        over
    }

    fn show_ghost(&self, ghost: &Ghost, over: &mut Overlay) {
        let refused = ghost.refused();
        let kinked = !ghost.faults.is_empty();
        let tint = if refused {
            Vec3::new(2.2, 0.35, 0.25)
        } else if kinked {
            Vec3::new(2.0, 1.0, 0.3)
        } else {
            Vec3::new(0.75, 1.5, 1.4)
        };
        if let Some(prop) = ghost.prop {
            over.props.push((prop, tint));
            return;
        }
        over.parts = ghost.parts.iter().map(|&part| (part, tint)).collect();
        let line = if refused { RED } else { WHITE };
        // Its shadow on the grid: the cells it takes, on the sea.
        let cells: BTreeSet<(i32, i32)> = (ghost.parts.iter())
            .flat_map(|part| part.cells().map(|(cell, ..)| cell))
            .collect();
        let flat = |(x, z): (i32, i32), y: f32| {
            Mat4::from_translation(Vec3::new(x as f32 * HALF, y, z as f32 * HALF))
        };
        for &cell in &cells {
            over.marks.push(("mark.cell", flat(cell, 0.35), line, 0.9));
        }
        let (first, last) = (ghost.parts[0], ghost.parts[ghost.parts.len() - 1]);
        let ends = [first.at, last.exit()];
        for at in ends {
            let foot = spot(at).with_y(0.0);
            over.marks
                .push(("mark.foot", Mat4::from_translation(foot), line, 0.9));
            for level in 0..at.level.clamp(0, HIGHEST + 6) {
                let place = foot + Vec3::Y * (level as f32 * HIGH);
                over.marks
                    .push(("mark.plumb", Mat4::from_translation(place), line, 0.9));
            }
        }
        // How it joins the road behind it and before it.
        let parts = &self.track().parts;
        let before = parts.iter().find(|part| part.exit() == first.at);
        let after = parts.iter().find(|part| part.at == last.exit());
        let agree = |good: bool| if good { GREEN } else { ORANGE * 1.6 };
        let enters = before.map(|part| part.piece().leaves == first.piece().enters);
        let leaves = after.map(|part| part.piece().enters == last.piece().leaves);
        for (at, fits) in ends.into_iter().zip([enters, leaves]) {
            let tint = fits.map_or(WHITE * 0.8, agree);
            over.marks.push(("mark.join", facing(at), tint, 1.0));
        }
        if !ghost.joined {
            // The grid at the height at which it is laid.
            let (x, z) = first.cells().next().map_or((0, 1), |(cell, ..)| cell);
            for (i, j) in (-3..=3).flat_map(|i| (-3..=3).map(move |j| (i, j))) {
                let near: f32 = 1.0 - (i * i + j * j) as f32 / 20.0;
                if near > 0.0 {
                    let cell = (x + 2 * i, z + 2 * j);
                    let place = flat(cell, first.at.level as f32 * HIGH - 0.6);
                    over.marks.push(("mark.cell", place, WHITE, 0.45 * near));
                }
            }
        }
    }

    /// How the hand and the tools are set: the surface, rails, left.
    pub fn set(&self) -> (Surface, bool, bool) {
        let one = self.chosen.first().map(|&i| self.track().parts[i]);
        one.map_or((self.surface, self.rails, self.left), |part| {
            let left = part.piece().id.ends_with("-l");
            (part.surface, part.rails, left)
        })
    }

    /// Where the pads of the chosen piece or of the one in the hand lie, if it has any.
    pub fn pad(&self) -> Option<Side> {
        let (piece, pad) = match (&self.chosen[..], &self.hand) {
            (&[one, ..], _) => {
                let part = self.track().parts[one];
                (part.piece, part.pad)
            }
            ([], &Hand::Piece(piece)) => (piece, self.pad),
            _ => return None,
        };
        let has = !PIECES[usize::from(piece)].pads.is_empty();
        has.then_some(pad)
    }

    #[cfg(test)]
    fn has_end(&self) -> bool {
        self.end.is_some()
    }
}

/// A pad one place further to the right or left.
fn shifted(pad: Side, right: bool) -> Side {
    match (pad, right) {
        (Side::Left, true) | (Side::Right, false) => Side::Middle,
        (_, true) => Side::Right,
        (_, false) => Side::Left,
    }
}

/// The parts at `take` with what comes for each, by their numbers, as an edit wants them.
fn numbered(take: &[usize], give: &[Placed]) -> (Vec<usize>, Vec<Placed>) {
    if take.is_empty() {
        return (Vec::new(), give.to_vec());
    }
    let mut pairs: Vec<(usize, Placed)> = take.iter().copied().zip(give.iter().copied()).collect();
    pairs.sort_unstable_by_key(|pair| pair.0);
    pairs.into_iter().unzip()
}

fn refusal(no: No) -> &'static str {
    match no {
        No::Full => "That is as much as a track may have",
        No::Outside => "Nothing can lie here",
        No::Missing => "That piece is gone",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::BUILDING;
    use race_master_sim::piece::Piece;

    const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

    fn number(id: &str) -> u8 {
        Piece::number(id).unwrap()
    }

    fn new() -> (Builder, Controls) {
        let builder = Builder::new(1, "Test".to_owned(), Builder::fresh());
        (builder, Controls::new(&BUILDING, None))
    }

    /// Lets the hand look where it is.
    fn look(builder: &mut Builder, keys: &Controls) {
        builder.play(0.01, keys, SIZE, true);
    }

    fn lay(builder: &mut Builder, keys: &Controls, id: &str) {
        builder.take_piece(number(id));
        look(builder, keys);
        builder.act(controls::LAY);
        look(builder, keys);
    }

    #[test]
    fn a_track_is_built_by_keys_alone_and_driven() {
        let (mut builder, keys) = new();
        let count = |builder: &Builder| builder.track().parts.len();
        for id in ["straight-2", "loop-r", "bend-3-r", "straight-2", "jump-1"] {
            lay(&mut builder, &keys, id);
            assert!(builder.course.is_none());
        }
        assert_eq!(count(&builder), 6);
        // The unfinished road can be driven already, and from the middle.
        let run = builder.run(false).unwrap();
        assert!(run.whole() && run.course.finish().is_none());
        assert!(!builder.run(true).unwrap().whole());
        lay(&mut builder, &keys, "finish");
        assert!(builder.course.is_some() && builder.faults.is_empty());
        assert!(!builder.has_end() && builder.ghost.is_none());
        for _ in 0..4000 {
            builder.play(0.02, &keys, SIZE, true);
            if builder.medals(None).is_some() {
                break;
            }
        }
        assert_eq!(builder.trial.as_ref().unwrap().drivers.len(), 3);
        // Backspace takes the last one off, and undo brings it back.
        builder.act(controls::UNLAY);
        assert!(count(&builder) == 6 && builder.has_end() && builder.trial.is_none());
        builder.act(controls::UNDO);
        assert!(builder.course.is_some());
    }

    #[test]
    fn the_hand_goes_where_the_pointer_is() {
        let (mut builder, keys) = new();
        look(&mut builder, &keys);
        assert!(builder.ghost.as_ref().unwrap().joined);
        // Far off the road it lies on the grid, at the level that is set.
        builder.point(Vec2::new(200.0, 600.0), SIZE.y);
        look(&mut builder, &keys);
        builder.act(controls::RAISE);
        look(&mut builder, &keys);
        let ghost = builder.ghost.clone().unwrap();
        assert!(!ghost.joined && ghost.parts[0].at.on_grid());
        assert_eq!(ghost.parts[0].at.level, 7);
        let seen = builder
            .crane
            .view()
            .project(spot(ghost.parts[0].at.step(0, 0, 1, 0)), SIZE);
        assert!(seen.unwrap().distance(Vec2::new(200.0, 600.0)) < 90.0);
        builder.click(false);
        assert_eq!(builder.track().parts.len(), 2);
        // No road leads there: that is said once, in the track.
        assert!(builder.told().contains(&Fault::Loose(1)));
        assert!(!builder.notes().is_empty());
        // The next piece goes on from it.
        look(&mut builder, &keys);
        let next = builder.ghost.clone().unwrap();
        assert!(next.joined && next.parts[0].at == ghost.parts[0].exit());
    }

    #[test]
    fn a_piece_is_chosen_changed_moved_and_copied() {
        let (mut builder, keys) = new();
        for id in ["straight", "bend-2-r", "straight"] {
            lay(&mut builder, &keys, id);
        }
        let part = builder.track().parts[2];
        let at = vec3(part.frame(part.piece().at(30.0)).at);
        builder.crane.look_at(at);
        builder.crane.arrive();
        let seen = builder.crane.view().project(at, SIZE).unwrap();
        builder.point(Vec2::ZERO, SIZE.y);
        builder.point(seen, SIZE.y);
        look(&mut builder, &keys);
        assert_eq!(builder.hover, Some(Hit::Part(2)));
        builder.click(false);
        assert_eq!(builder.chosen, [2]);
        // What follows comes along.
        builder.act(controls::MIRROR);
        let parts = &builder.track().parts;
        assert_eq!(parts[2].piece, number("bend-2-l"));
        assert_eq!(parts[2].exit(), parts[3].at);
        builder.act(controls::SURFACE);
        assert_eq!(builder.track().parts[2].surface, Surface::Dirt);
        builder.act(controls::RAISE);
        assert_eq!(builder.track().parts[2].at.level, 7);
        let [before, now] = [part.at, builder.track().parts[2].at];
        assert_eq!(now, before.step(0, 1, 0, 0));
        // A copy goes to the open end like any piece.
        builder.act(controls::COPY);
        // There are three open ends now, and not at each of them is there room.
        for _ in 0..3 {
            builder.act(controls::NEXT_END);
            look(&mut builder, &keys);
            if !builder.ghost.as_ref().unwrap().refused() {
                break;
            }
        }
        let count = builder.track().parts.len();
        assert!(builder.ghost.as_ref().unwrap().joined);
        builder.lay(false);
        assert_eq!(builder.track().parts.len(), count + 1);
        let history = builder.draft.history().0;
        for _ in 0..history {
            builder.act(controls::UNDO);
        }
        assert_eq!(builder.track(), &Builder::fresh());
    }

    #[test]
    fn a_pad_is_laid_at_a_side_and_moved_across() {
        let (mut builder, keys) = new();
        builder.take_piece(number("boost"));
        assert_eq!(builder.pad(), Some(Side::Middle));
        builder.act(controls::MIRROR);
        lay(&mut builder, &keys, "boost");
        assert_eq!(builder.track().parts[1].pad, Side::Left);
        // A piece without a pad knows nothing of it.
        lay(&mut builder, &keys, "straight");
        assert_eq!(builder.track().parts[2].pad, Side::Middle);
        assert_eq!(builder.pad(), None);
        builder.chosen = vec![1];
        builder.act(controls::MIRROR);
        assert_eq!(builder.track().parts[1].pad, Side::Right);
    }

    #[test]
    fn what_does_not_fit_is_said_and_not_laid() {
        let (mut builder, keys) = new();
        lay(&mut builder, &keys, "climb-in");
        lay(&mut builder, &keys, "straight");
        // A kink is allowed, and pointed at.
        assert_eq!(builder.track().parts.len(), 3);
        assert!(builder.told().contains(&Fault::Step(1)));
        assert!(builder.explain(Fault::Step(1)).contains("climbing"));
        builder.act(controls::UNLAY);
        builder.act(controls::UNLAY);
        for _ in 0..3 {
            lay(&mut builder, &keys, "bend-2-r");
        }
        lay(&mut builder, &keys, "straight-2");
        let count = builder.track().parts.len();
        lay(&mut builder, &keys, "straight-2");
        assert_eq!(builder.track().parts.len(), count, "through the start");
        assert!(builder.said.take().unwrap().contains("way"));
        // A second start is refused as well.
        builder.point(Vec2::new(200.0, 600.0), SIZE.y);
        builder.take_piece(number("start"));
        builder.point(Vec2::new(300.0, 600.0), SIZE.y);
        look(&mut builder, &keys);
        builder.click(false);
        assert!(builder.said.take().unwrap().contains("one start"));
    }

    #[test]
    fn the_machine_goes_on_from_the_open_end() {
        let (mut builder, keys) = new();
        lay(&mut builder, &keys, "straight-2");
        builder.act(controls::STRETCH);
        for _ in 0..4000 {
            look(&mut builder, &keys);
            if builder.stretch.is_none() {
                break;
            }
        }
        assert!(builder.track().parts.len() > 2, "{:?}", builder.said);
        builder.act(controls::UNDO);
        assert_eq!(builder.track().parts.len(), 2);
    }
}
