//! What stands in the world, as render-engine instances: the track, the coast around it and the
//! cars. It only reads the simulation.

use crate::kit::{self, BANKS, HEADS, Kit, Model, Part, ROCKS};
use crate::land::{Land, Light, Stone};
use crate::models::{self, ORANGE, SKY, TEAL, vec3};
use crate::pictures::Sheet;
use crate::sea::{Sea, Shore};
use crate::shape::Dice;
use race_master_sim::car::{Car, Motion, build};
use race_master_sim::math::Quaternion;
use race_master_sim::piece::{Frame, Piece, Role};
use race_master_sim::surface::Surface;
use race_master_sim::track::{Placed, Prop, Spot, Track};
use render_engine::glam::{EulerRot, IVec2, Mat3, Mat4, Quat, Vec2, Vec3};
use render_engine::material::StandardMaterial;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};
use render_engine_kits::lod::LodChain;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The way sunlight goes.
pub const SUN: Vec3 = Vec3::new(0.50, -0.62, -0.60);

fn quat(q: Quaternion) -> Quat {
    Quat::from_xyzw(q.0, q.1, q.2, q.3)
}

/// A car at one instant, to be drawn between two of them.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub at: Vec3,
    pub turn: Quat,
    pub velocity: Vec3,
    /// Lift (metres) and turn (radians) of each wheel.
    pub wheels: [(f32, f32); 4],
    pub steer: f32,
}

impl Shown {
    pub fn of(car: &Car, motion: &Motion) -> Self {
        Self {
            at: vec3(motion.position),
            turn: quat(motion.orientation),
            velocity: vec3(motion.velocity),
            wheels: car.wheels.map(|wheel| (wheel.lift, wheel.turned)),
            steer: car.steer,
        }
    }

    /// `share` of the way to `next`; a leap (back at a checkpoint) is not drawn between.
    pub fn toward(&self, next: &Self, share: f32) -> Self {
        if self.at.distance(next.at) > 4.0 {
            return *next;
        }
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Self {
            at: self.at.lerp(next.at, share),
            turn: self.turn.slerp(next.turn, share),
            velocity: self.velocity.lerp(next.velocity, share),
            wheels: std::array::from_fn(|i| {
                let (a, b) = (self.wheels[i], next.wheels[i]);
                (mix(a.0, b.0), mix(a.1, b.1))
            }),
            steer: mix(self.steer, next.steer),
        }
    }

    pub fn ahead(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }

    pub fn up(&self) -> Vec3 {
        self.turn * Vec3::Y
    }
}

/// What a car wears.
#[derive(Clone, Copy, Debug)]
pub enum Coat {
    /// One of the [`kit::SKINS`].
    Skin(usize),
    /// A ghost's colour; it is see-through.
    Ghost(Vec3),
}

/// Whose something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Nobody,
    /// The track's part of this number.
    Part(usize),
    /// The thing beside the track of this number.
    Prop(usize),
    /// The light of the checkpoint on the piece that lies here.
    Light(Spot),
}

/// A part of a model that shall stand somewhere.
struct Thing {
    model: Rc<Model>,
    part: usize,
    base: Instance,
    of: Of,
}

/// Which model and which part of it, and exactly where.
type Key = (*const Model, usize, [u32; 16]);

fn key(model: &Rc<Model>, part: usize, base: &Instance) -> Key {
    let place = base.world_from_local.to_cols_array().map(f32::to_bits);
    (Rc::as_ptr(model), part, place)
}

/// A part of a model that stands in the world.
struct Standing {
    id: InstanceId,
    /// As it is in an upright world.
    base: Instance,
    model: Rc<Model>,
    part: usize,
    of: Of,
    /// The colour it has while nothing else colours it.
    own: Vec3,
    /// The middle of what the model fills, and how much larger it is than made.
    middle: Vec3,
    scale: f32,
    level: usize,
}

/// No level is this one: what has it is set anew when it is shown next.
const ANEW: usize = usize::MAX;

/// Things that stand and are exchanged for others. Only what changes is touched: a piece laid on a
/// track of two hundred costs a piece.
#[derive(Default)]
struct Layer(Vec<Standing>);

impl Layer {
    fn settle(&mut self, world: &mut World, wanted: Vec<Thing>) {
        let mut old: HashMap<Key, Vec<Standing>> = HashMap::new();
        for standing in self.0.drain(..) {
            let key = key(&standing.model, standing.part, &standing.base);
            old.entry(key).or_default().push(standing);
        }
        let mut fresh = Vec::new();
        for thing in wanted {
            let key = key(&thing.model, thing.part, &thing.base);
            if let Some(mut standing) = old.get_mut(&key).and_then(Vec::pop) {
                standing.of = thing.of;
                standing.own = thing.base.appearance.tint;
                standing.wear(thing.base.appearance);
                self.0.push(standing);
            } else {
                fresh.push(thing);
            }
        }
        let mut free = old.into_values().flatten();
        for thing in fresh {
            let id = if let Some(other) = free.next() {
                world.set_instance(other.id, thing.base);
                other.id
            } else {
                world.add_instance(thing.base)
            };
            self.0.push(Standing::new(id, thing));
        }
        for standing in free {
            world.remove_instance(standing.id);
        }
    }
}

struct Rotor {
    standing: Standing,
    hub: Mat4,
    phase: f32,
}

/// Where things stand besides the track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coast {
    /// Grown from a seed around this very track.
    About(u32),
    /// The one stretch of coast on which people build. It stays as it is while a track grows, but
    /// for what is in the road's way, and is the same for whoever is sent the track.
    Open,
}

/// Drawn over a track that is being built.
#[derive(Default)]
pub struct Overlay {
    /// See-through pieces and things, in a colour.
    pub parts: Vec<(Placed, Vec3)>,
    pub props: Vec<(Prop, Vec3)>,
    /// The kit's `mark.*`: which, where, colour and how solid.
    pub marks: Vec<(&'static str, Mat4, Vec3, f32)>,
}

pub struct Stage {
    kit: Kit,
    /// Stands still and goes with the track.
    track: Layer,
    overlay: Layer,
    rotors: Vec<Rotor>,
    /// The biome the track lies in, if it is another than the sea.
    land: Option<Land>,
    /// The sky of a sea without a land; nothing under a land's own.
    sky: Option<InstanceId>,
    dome: Instance,
    sea: Sea,
    /// The parts of each car.
    cars: Vec<Vec<InstanceId>>,
}

fn instance(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: place,
        skin: None,
        shadow: ShadowCasting::ALL,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

fn unshadowed(mut instance: Instance) -> Instance {
    instance.shadow = ShadowCasting::NONE;
    instance
}

/// Where a frame of the road stands: −Z ahead.
pub fn standing(frame: &Frame) -> Mat4 {
    let turn = Mat3::from_cols(vec3(frame.right()), vec3(frame.up), -vec3(frame.ahead));
    Mat4::from_translation(vec3(frame.at)) * Mat4::from_mat3(turn)
}

/// The gate over a piece, its light, and how far along the piece it stands.
pub fn gate_over(piece: &Piece) -> Option<(&'static str, &'static str, f32)> {
    Some(match (piece.role, piece.gate) {
        (Role::Start, _) => ("gate.start", "gate.start-light", piece.spawn + 3.4),
        (Role::Finish, Some(along)) => ("gate.finish", "gate.finish-light", along),
        (_, Some(along)) => ("gate.check", "gate.check-light", along),
        _ => return None,
    })
}

/// How far along `way` from `from` a triangle is met (Möller and Trumbore).
fn pierced([a, b, c]: [Vec3; 3], from: Vec3, way: Vec3) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = way.cross(ac);
    let whole = ab.dot(p);
    if whole.abs() < 1e-7 {
        return None;
    }
    let s = from - a;
    let u = s.dot(p) / whole;
    let q = s.cross(ab);
    let v = way.dot(q) / whole;
    let far = ac.dot(q) / whole;
    (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0002 && far >= 0.0).then_some(far)
}

/// Where the piece's own space is.
fn standing_at(part: &Placed) -> Mat4 {
    let turn = Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2 * f32::from(part.at.turn));
    Mat4::from_translation(vec3(part.at.place())) * Mat4::from_mat3(turn)
}

/// How far a thing somebody put there is turned.
fn turned(prop: &Prop) -> f32 {
    -std::f32::consts::FRAC_PI_4 * f32::from(prop.turn)
}

/// On the sea at `at`, turned by `turn` and `scale` times as large.
fn afloat(at: Vec2, turn: f32, scale: f32) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::splat(scale),
        Quat::from_rotation_y(turn),
        Vec3::new(at.x, 0.0, at.y),
    )
}

impl Standing {
    fn new(id: InstanceId, thing: Thing) -> Self {
        let place = thing.base.world_from_local;
        Self {
            id,
            base: thing.base,
            middle: place.transform_point3(thing.model.middle()),
            scale: place.x_axis.length(),
            model: thing.model,
            part: thing.part,
            of: thing.of,
            own: thing.base.appearance.tint,
            level: ANEW,
        }
    }

    fn wear(&mut self, appearance: Appearance) {
        if self.base.appearance != appearance {
            self.base.appearance = appearance;
            self.level = ANEW;
        }
    }

    fn tint(&mut self, tint: Vec3) {
        self.wear(Appearance {
            tint,
            ..self.base.appearance
        });
    }

    /// Its instance as the eye sees it.
    fn seen(&mut self, eye: Vec3, fov: f32) -> Instance {
        let distance = self.middle.distance(eye);
        self.level = self.model.level(distance, self.scale, fov);
        Instance {
            mesh: self.model.parts[self.part].meshes[self.level],
            ..self.base
        }
    }
}

/// Things of the coast that stand together, their place and radius, and the sand about them.
struct Group {
    things: Vec<Thing>,
    at: Vec2,
    radius: f32,
    shore: Option<Shore>,
}

impl Group {
    /// Without sand.
    fn of(things: Vec<Thing>, at: Vec2, radius: f32) -> Self {
        Self {
            things,
            at,
            radius,
            shore: None,
        }
    }
}

/// Which cells near the road are taken, and where the track lies.
#[derive(Clone)]
struct Room {
    taken: HashSet<IVec2>,
    middle: Vec2,
    reach: f32,
}

impl Room {
    const CELL: f32 = 16.0;

    fn of(parts: &[Placed]) -> Self {
        let mut taken = HashSet::new();
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for part in parts {
            let piece = part.piece();
            let mut along = 0.0;
            while along < piece.length {
                let at = vec3(part.frame(piece.at(along)).at);
                let at = Vec2::new(at.x, at.z);
                (low, high) = (low.min(at), high.max(at));
                taken.insert((at / Self::CELL).round().as_ivec2());
                along += 8.0;
            }
        }
        if parts.is_empty() {
            return Self::open();
        }
        Self {
            taken,
            middle: (low + high) / 2.0,
            reach: ((high - low) / 2.0).length(),
        }
    }

    /// Nothing but sea, for [`Coast::Open`].
    fn open() -> Self {
        Self {
            taken: HashSet::new(),
            middle: Vec2::ZERO,
            reach: 420.0,
        }
    }

    /// Whether a thing of this radius is clear of the road.
    fn free(&self, at: Vec2, radius: f32) -> bool {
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

    /// Takes the place, so that nothing else stands there.
    fn take(&mut self, at: Vec2, radius: f32) {
        let cells = (radius / Self::CELL).ceil() as i32;
        let cell = (at / Self::CELL).round().as_ivec2();
        for x in -cells..=cells {
            for y in -cells..=cells {
                self.taken.insert(cell + IVec2::new(x, y));
            }
        }
    }

    /// A place between `from` and `to` metres from the track's middle.
    fn somewhere(&self, dice: &mut Dice, from: f32, to: f32) -> Vec2 {
        let turn = dice.between(0.0, std::f32::consts::TAU);
        self.middle + Vec2::from_angle(turn) * dice.between(from, to)
    }
}

impl Stage {
    /// # Errors
    ///
    /// If `tar` is not the kit.
    pub fn new(world: &mut World, tar: &[u8]) -> Result<Self, String> {
        let kit = Kit::new(world, tar)?;
        let air = world.add_material(&StandardMaterial {
            unlit: true,
            ..StandardMaterial::default()
        });
        let dome = world.add_mesh(&models::sky(-SUN.normalize()));
        let scale = Mat4::from_scale(Vec3::splat(SKY));
        let dome = unshadowed(instance(dome, air, scale));
        Ok(Self {
            sky: Some(world.add_instance(dome)),
            dome,
            sea: Sea::new(world),
            land: None,
            kit,
            track: Layer::default(),
            overlay: Layer::default(),
            rotors: Vec::new(),
            cars: Vec::new(),
        })
    }

    /// The chain of levels that stones take after.
    pub fn shape(&self) -> &LodChain {
        &self.kit.shape
    }

    /// The light of the biome the track lies in; nothing at sea.
    pub fn light(&self) -> Option<&Light> {
        self.land.as_ref().map(|land| &land.light)
    }

    /// Goes to another biome, or back to the sea. The track has to be built anew.
    pub fn lie(&mut self, world: &mut World, land: Option<Land>) {
        self.track.settle(world, Vec::new());
        for rotor in self.rotors.drain(..) {
            world.remove_instance(rotor.standing.id);
        }
        if let Some(land) = std::mem::replace(&mut self.land, land) {
            land.leave(world);
        }
        let water = self.land.as_ref().is_none_or(|land| land.water);
        self.sea.show(world, water);
        match (self.sky, self.land.is_none()) {
            (Some(id), false) => {
                world.remove_instance(id);
                self.sky = None;
            }
            (None, true) => self.sky = Some(world.add_instance(self.dome)),
            _ => {}
        }
    }

    /// The palette's pictures.
    pub fn pictures(&self) -> &Sheet {
        &self.kit.pictures
    }

    /// One part of a model at `place`; what shines casts no shadow.
    fn thing(&self, model: &Rc<Model>, part: usize, place: Mat4, of: Of) -> Thing {
        let Part { name, meshes } = &model.parts[part];
        let shines = name.ends_with("-light") || name.ends_with("-lamp");
        let base = if shines {
            unshadowed(instance(meshes[0], self.kit.glow, place))
        } else {
            instance(meshes[0], self.kit.lit, place)
        };
        Thing {
            model: Rc::clone(model),
            part,
            base,
            of,
        }
    }

    /// The whole model of this name at `place`.
    fn model(&self, name: &str, place: Mat4, of: Of) -> Vec<Thing> {
        let model = self.kit.get(name);
        let parts = 0..model.parts.len();
        parts
            .map(|part| self.thing(&model, part, place, of))
            .collect()
    }

    /// Puts this track and its coast up; what stood there already stays.
    pub fn build(&mut self, world: &mut World, track: &Track, coast: Coast) {
        for rotor in self.rotors.drain(..) {
            world.remove_instance(rotor.standing.id);
        }
        let mut things = Vec::new();
        let mut filled: HashMap<(i32, i32), Vec<i32>> = HashMap::new();
        for part in &track.parts {
            for (cell, low, _) in part.cells() {
                filled.entry(cell).or_default().push(low);
            }
        }
        for (i, part) in track.parts.iter().enumerate() {
            self.road(&mut things, part, Of::Part(i));
            self.gate(&mut things, part, Of::Part(i));
            self.pylons(&mut things, part, &filled);
            self.sign(&mut things, part);
        }
        let mut room = Room::of(&track.parts);
        for (i, prop) in track.scenery.iter().enumerate() {
            self.prop(&mut things, prop, Of::Prop(i));
            let at = vec3(prop.place());
            room.take(Vec2::new(at.x, at.z), prop.kind().radius);
        }
        self.seats(&mut things, &track.parts, &mut room);
        let (seed, middle) = match coast {
            Coast::About(seed) => (seed, room.middle),
            Coast::Open => (7, Vec2::ZERO),
        };
        let farthest = (room.middle - middle).length() + room.reach;
        if let Some(land) = &mut self.land {
            land.settle(world, middle, farthest);
            Self::stones(land, &mut things, &mut room, seed);
            if !land.water {
                self.track.settle(world, things);
                return;
            }
        }
        let groups = match coast {
            Coast::About(seed) => self.coast(world, &mut room, seed),
            Coast::Open => self.coast(world, &mut Room::open(), 24),
        };
        let mut shores = Vec::new();
        for prop in &track.scenery {
            let at = vec3(prop.place());
            let (at, turn) = (Vec2::new(at.x, at.z), turned(prop));
            shores.extend(Shore::of(prop.kind().id, at, turn, 1.0));
        }
        for group in groups {
            // The sand of what is in the road's way stays.
            shores.extend(group.shore);
            if coast != Coast::Open || room.free(group.at, group.radius) {
                things.extend(group.things);
            }
        }
        // In steps, so that the bed stays while a track grows.
        let farthest = (farthest / 200.0).ceil() * 200.0;
        self.sea.lay(world, shores, middle, farthest);
        self.track.settle(world, things);
    }

    fn road(&self, things: &mut Vec<Thing>, placed: &Placed, of: Of) {
        let model = self.kit.get(&format!("track.{}", placed.piece().id));
        let place = standing_at(placed);
        // Pads lie in the middle of the kit's road.
        let aside = placed.pads().next().map_or(0.0, |pad| pad.middle);
        for (i, part) in model.parts.iter().enumerate() {
            let there = match part.name.as_str() {
                "road" => placed.surface == Surface::Tarmac,
                "dirt" => placed.surface == Surface::Dirt,
                "ice" => placed.surface == Surface::Ice,
                "rail" => placed.rails,
                _ => true,
            };
            if !there {
                continue;
            }
            let place = if part.name.starts_with("pad") {
                place * Mat4::from_translation(Vec3::X * aside)
            } else {
                place
            };
            let mut thing = self.thing(&model, i, place, of);
            if part.name == "ice" {
                thing.base.material = self.kit.ice;
            }
            things.push(thing);
        }
    }

    /// Where the drawn road is under a wheel that stands at `at` on this piece: the simulation's is
    /// round, the drawn one of flat pieces.
    pub fn drawn(&self, placed: &Placed, at: Vec3, normal: Vec3) -> Option<Vec3> {
        const NEAR: f32 = 0.4;
        let here = standing_at(placed);
        let back = here.inverse();
        let from = back.transform_point3(at + normal * NEAR);
        let way = back.transform_vector3(-normal);
        let road = self
            .kit
            .roads
            .get(&format!("track.{}", placed.piece().id))?;
        let hits = road
            .iter()
            .filter_map(|&corners| pierced(corners, from, way));
        let far = hits
            .min_by(f32::total_cmp)
            .filter(|far| *far < 2.0 * NEAR)?;
        Some(here.transform_point3(from + way * far))
    }

    fn gate(&self, things: &mut Vec<Thing>, placed: &Placed, of: Of) {
        let piece = placed.piece();
        let Some((gate, light, along)) = gate_over(piece) else {
            return;
        };
        let place = standing(&placed.frame(piece.at(along)));
        things.extend(self.model(gate, place, of));
        let lights = things.len();
        things.extend(self.model(light, place, of));
        if piece.role == Role::Gate {
            for light in &mut things[lights..] {
                light.base.appearance.tint = ORANGE;
                light.of = Of::Light(placed.at);
            }
        }
    }

    /// Columns under a piece where nothing is in their way.
    fn pylons(
        &self,
        things: &mut Vec<Thing>,
        placed: &Placed,
        filled: &HashMap<(i32, i32), Vec<i32>>,
    ) {
        let piece = placed.piece();
        let count = (piece.length / 32.0).round().max(1.0);
        for i in 0..count as usize {
            let along = piece.length * (i as f32 + 0.5) / count;
            let frame = placed.frame(piece.at(along));
            let (at, up) = (vec3(frame.at), vec3(frame.up));
            if up.y < 0.94 || !piece.paved(along) {
                continue;
            }
            // Whose cell is this, and is another road below it?
            let cell = |x: f32| ((x - 16.0) / 32.0).round() as i32 * 2 + 1;
            let candidates = [
                (cell(at.x), cell(at.z)),
                ((at.x / 16.0).round() as i32, (at.z / 16.0).round() as i32),
            ];
            let level = (at.y / 4.0) as i32;
            let below = candidates.iter().filter_map(|cell| filled.get(cell));
            if below.flatten().any(|&low| low < level - 2) {
                continue;
            }
            let head = standing(&frame);
            // The column ends inside the head's collar, and is made 4 m high.
            let top = head.transform_point3(Vec3::NEG_Y * 3.8);
            let foot = Mat4::from_translation(top.with_y(0.0));
            let shaft = foot * Mat4::from_scale(Vec3::new(1.0, top.y / 4.0, 1.0));
            things.extend(self.model("pylon.head", head, Of::Nobody));
            things.extend(self.model("pylon.shaft", shaft, Of::Nobody));
            things.extend(self.model("pylon.foot", foot, Of::Nobody));
        }
    }

    /// A board outside a tight bend, looking to who comes.
    fn sign(&self, things: &mut Vec<Thing>, placed: &Placed) {
        let piece = placed.piece();
        let frame = |share: f32| placed.frame(piece.at(piece.length * share));
        let (enters, middle) = (frame(0.0), frame(0.45));
        let tight = ["bend-1", "bend-2", "bank-2"]
            .iter()
            .any(|bend| piece.id.starts_with(bend));
        if !tight || middle.up.1 < 0.8 {
            return;
        }
        let (sign, side) = if piece.turn == 1 {
            ("sign.right", -1.0)
        } else {
            ("sign.left", 1.0)
        };
        let out = vec3(middle.at) + vec3(middle.right()) * (side * (middle.half + 3.2));
        let ahead = vec3(enters.ahead)
            .with_y(0.0)
            .lerp(vec3(middle.ahead).with_y(0.0), 0.5);
        let turned = Quat::from_rotation_arc(Vec3::NEG_Z, ahead.normalize_or(Vec3::NEG_Z));
        let place = Mat4::from_rotation_translation(turned, out);
        things.extend(self.model(sign, place, Of::Nobody));
    }

    /// What somebody put beside the track.
    fn prop(&self, things: &mut Vec<Thing>, prop: &Prop, of: Of) {
        let id = prop.kind().id;
        let at = vec3(prop.place());
        let place = afloat(Vec2::new(at.x, at.z), turned(prop), 1.0);
        things.extend(self.model(id, place, of));
        if id == "tower.light" {
            things.extend(self.model("tower.light-lamp", place, of));
            things.extend(self.model(BANKS[0], place, of));
        }
    }

    /// People beside the start and the finish.
    fn seats(&self, things: &mut Vec<Thing>, parts: &[Placed], room: &mut Room) {
        const RADIUS: f32 = 15.0;
        for placed in parts {
            let piece = placed.piece();
            let along = match piece.role {
                Role::Start => piece.spawn + 4.0,
                Role::Finish => piece.gate.unwrap_or(0.0),
                _ => continue,
            };
            let frame = placed.frame(piece.at(along));
            for side in [-1.0f32, 1.0] {
                let out = vec3(frame.right()) * side;
                let place = (0..5).map(|i| vec3(frame.at) + out * (34.0 + 6.0 * i as f32));
                let mut place = place.map(|at| Vec2::new(at.x, at.z));
                if let Some(at) = place.find(|at| room.free(*at, RADIUS)) {
                    // They look at the road.
                    let place = afloat(at, (-out.x).atan2(-out.z), 1.0);
                    things.extend(self.model("stand.seats", place, Of::Nobody));
                    room.take(at, RADIUS);
                }
            }
        }
    }

    /// The rocks and plants of a land: large rocks with their rubble and bushes about them, and
    /// single ones.
    fn stones(land: &Land, things: &mut Vec<Thing>, room: &mut Room, seed: u32) {
        let mut dice = Dice::new(seed ^ 0x57a);
        let reach = room.reach;
        let mut order: Vec<&Stone> = land.stones.iter().collect();
        order.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        let (large, small) = order.split_at(order.len().div_ceil(2));
        let plants: Vec<&Stone> = land.plants.iter().collect();
        let mut put = |room: &mut Room, dice: &mut Dice, of: &[&Stone], at: Vec2, grown: f32| {
            let pick = (dice.between(0.0, of.len() as f32) as usize).min(of.len().max(1) - 1);
            let of = of.get(pick)?;
            let scale = dice.between(0.65, 1.25) * grown;
            let radius = of.radius * scale;
            if !room.free(at, radius) {
                return None;
            }
            // The light is in its picture: it is never turned.
            things.push(Thing {
                model: Rc::clone(&of.model),
                part: 0,
                base: instance(
                    of.model.parts[0].meshes[0],
                    of.material,
                    afloat(at, 0.0, scale),
                ),
                of: Of::Nobody,
            });
            Some(radius)
        };
        let beside = |dice: &mut Dice, at: Vec2, from: f32, to: f32| {
            let turn = dice.between(0.0, std::f32::consts::TAU);
            at + Vec2::from_angle(turn) * dice.between(from, to)
        };
        for i in 0..60 {
            let near = i % 3 != 0;
            let (at, grown) = if near {
                (room.somewhere(&mut dice, 0.0, reach + 60.0), 0.9)
            } else {
                (room.somewhere(&mut dice, reach, reach + 420.0), 1.3)
            };
            let Some(radius) = put(room, &mut dice, large, at, grown) else {
                continue;
            };
            for _ in 0..4 {
                let to = beside(&mut dice, at, radius * 0.85, radius * 1.5);
                put(room, &mut dice, small, to, 0.8);
            }
            room.take(at, radius * 0.8);
            for _ in 0..5 {
                let to = beside(&mut dice, at, radius, radius * 1.5 + 12.0);
                put(room, &mut dice, &plants, to, 1.0);
            }
        }
        for _ in 0..140 {
            let at = room.somewhere(&mut dice, 0.0, reach + 200.0);
            put(room, &mut dice, small, at, 0.9);
        }
        // Plants stand together.
        for _ in 0..90 {
            let at = room.somewhere(&mut dice, 0.0, reach + 260.0);
            for _ in 0..6 {
                let to = beside(&mut dice, at, 0.0, 26.0);
                put(room, &mut dice, &plants, to, 1.0);
            }
        }
    }

    /// Everything else, group by group.
    fn coast(&mut self, world: &mut World, room: &mut Room, seed: u32) -> Vec<Group> {
        const TAU: f32 = std::f32::consts::TAU;
        let mut groups = Vec::new();
        let mut dice = Dice::new(seed ^ 0x5ea);
        let (middle, reach) = (room.middle, room.reach);
        // The tall things first, while there is room: a lighthouse and a crane that can be seen from
        // the track.
        for (names, radius) in [
            (&["tower.light", "tower.light-lamp", BANKS[0]][..], 34.0),
            (&["tower.crane"][..], 26.0),
        ] {
            for _ in 0..40 {
                let at = room.somewhere(&mut dice, reach * 0.4, reach + 160.0);
                if room.free(at, radius) {
                    let turn = dice.between(0.0, TAU);
                    let place = afloat(at, turn, 1.0);
                    let things = names
                        .iter()
                        .flat_map(|name| self.model(name, place, Of::Nobody));
                    let shore = names.iter().find_map(|name| Shore::of(name, at, turn, 1.0));
                    groups.push(Group {
                        things: things.collect(),
                        at,
                        radius,
                        shore,
                    });
                    room.take(at, radius);
                    break;
                }
            }
        }
        // Rocks and banks, close to the road and farther out.
        for i in 0..150usize {
            let near = i % 2 == 0;
            let at = if near {
                room.somewhere(&mut dice, 0.0, reach)
            } else {
                room.somewhere(&mut dice, reach * 0.8, reach + 900.0)
            };
            let (name, radius) = match i % 6 {
                1 | 4 => (BANKS[i / 6 % 2], 36.0),
                5 if i % 4 == 1 => ("rock.arch", 34.0),
                _ => {
                    let rock = i / 2 % 4;
                    (ROCKS[rock], [13.0, 13.0, 19.0, 31.0][rock])
                }
            };
            let scale = dice.between(0.6, 1.3) * if near { 1.0 } else { 1.5 };
            if room.free(at, radius * scale) {
                let turn = dice.between(0.0, TAU);
                groups.push(Group {
                    things: self.model(name, afloat(at, turn, scale), Of::Nobody),
                    at,
                    radius: radius * scale,
                    shore: Shore::of(name, at, turn, scale),
                });
                room.take(at, radius * scale * 0.7);
            }
        }
        for i in 0..36 {
            let (name, radius) = if i % 3 == 0 {
                ("sea.boat", 9.0)
            } else {
                ("sea.buoy", 2.0)
            };
            let at = room.somewhere(&mut dice, 0.0, reach + 120.0);
            if room.free(at, radius) {
                let place = afloat(at, dice.between(0.0, TAU), 1.0);
                groups.push(Group::of(self.model(name, place, Of::Nobody), at, radius));
            }
        }
        // A row of turbines out at sea.
        let row = dice.between(0.0, TAU);
        let way = Vec2::from_angle(row + 1.4);
        let rotor = self.kit.get("wind.rotor");
        for i in 0..7 {
            let at =
                middle + Vec2::from_angle(row) * (reach + 420.0) + way * (i as f32 - 3.0) * 260.0;
            let tower = afloat(at, 0.6, 1.0);
            let hub = tower * Mat4::from_translation(self.kit.hub);
            let thing = self.thing(&rotor, 0, hub, Of::Nobody);
            let id = world.add_instance(thing.base);
            self.rotors.push(Rotor {
                standing: Standing::new(id, thing),
                hub,
                phase: dice.between(0.0, TAU),
            });
            // Nothing makes way for a road so far out.
            groups.push(Group::of(
                self.model("wind.tower", tower, Of::Nobody),
                at,
                0.0,
            ));
        }
        // Land far away, where the pictures have none.
        let far = if self.land.is_some() { 0 } else { 6 };
        for i in 0..far {
            let turn = i as f32 * 1.05 + dice.between(-0.3, 0.3);
            let far = dice.between(2300.0, 3000.0);
            let at = middle + Vec2::new(turn.sin(), turn.cos()) * far;
            let scale = dice.between(0.9, 1.4);
            let place = afloat(at, turn + std::f32::consts::PI, scale);
            let mut land = self.model(HEADS[i % 2], place, Of::Nobody);
            for thing in &mut land {
                thing.base.shadow = ShadowCasting::NONE;
            }
            groups.push(Group::of(land, at, 0.0));
        }
        groups
    }

    /// What is drawn over a track that is being built.
    pub fn lay_over(&mut self, world: &mut World, overlay: &Overlay) {
        let mut things = Vec::new();
        let see_through = |things: &mut [Thing], tint: Vec3| {
            for thing in things {
                thing.base.shadow = ShadowCasting::NONE;
                thing.base.appearance.tint *= tint;
                thing.base.appearance.fade = 0.62;
            }
        };
        for (part, tint) in &overlay.parts {
            let from = things.len();
            self.road(&mut things, part, Of::Nobody);
            self.gate(&mut things, part, Of::Nobody);
            see_through(&mut things[from..], *tint);
        }
        for (prop, tint) in &overlay.props {
            let from = things.len();
            self.prop(&mut things, prop, Of::Nobody);
            see_through(&mut things[from..], *tint);
        }
        for &(name, place, tint, solid) in &overlay.marks {
            for mut thing in self.model(name, place, Of::Nobody) {
                thing.base.material = self.kit.glow;
                thing.base.shadow = ShadowCasting::NONE;
                thing.base.appearance.tint = tint;
                thing.base.appearance.fade = solid;
                things.push(thing);
            }
        }
        self.overlay.settle(world, things);
    }

    /// Colours the track's parts and the things beside it by their numbers.
    pub fn paint(&mut self, part: impl Fn(usize) -> Vec3, prop: impl Fn(usize) -> Vec3) {
        for standing in &mut self.track.0 {
            match standing.of {
                Of::Part(i) => standing.tint(standing.own * part(i)),
                Of::Prop(i) => standing.tint(prop(i)),
                _ => {}
            }
        }
    }

    /// Lets the gates show which checkpoints were passed: the ones on the pieces that lie at these
    /// spots.
    pub fn passed(&mut self, gates: &[Spot]) {
        for standing in &mut self.track.0 {
            if let Of::Light(spot) = standing.of {
                let passed = gates.contains(&spot);
                standing.tint(if passed { TEAL * 1.3 } else { ORANGE });
            }
        }
    }

    /// Everything that moves, seen from `eye`. The first car is the
    /// player's.
    pub fn show(
        &mut self,
        world: &mut World,
        cars: &[(Shown, Coat)],
        (eye, fov): (Vec3, f32),
        time: f32,
    ) {
        for standing in self.track.0.iter_mut().chain(&mut self.overlay.0) {
            let before = standing.level;
            let seen = standing.seen(eye, fov);
            if standing.level != before {
                world.set_instance(standing.id, seen);
            }
        }
        for rotor in &mut self.rotors {
            let turn = Mat4::from_rotation_z(-0.9 * time - rotor.phase);
            rotor.standing.base.world_from_local = rotor.hub * turn;
            let seen = rotor.standing.seen(eye, fov);
            world.set_instance(rotor.standing.id, seen);
        }
        if let Some(land) = &mut self.land {
            land.follow(world, eye);
        }
        self.sea.follow(world, eye);
        if let Some(id) = self.sky {
            let mut moved = self.dome;
            let at = eye.with_y(eye.y * 0.2);
            moved.world_from_local = Mat4::from_translation(at) * moved.world_from_local;
            world.set_instance(id, moved);
        }
        while self.cars.len() > cars.len() {
            for id in self.cars.pop().expect("a car") {
                world.remove_instance(id);
            }
        }
        for (i, (shown, coat)) in cars.iter().enumerate() {
            let distance = shown.at.distance(eye);
            // A ghost is there to be chased: it fades where it would hide the player's car or fill
            // the view.
            let near = shown.at.distance(cars[0].0.at) / 5.0;
            let near = near.min((distance - 3.0) / 6.0).clamp(0.0, 1.0);
            let parts = self.car_parts(shown, *coat, near, (distance, fov));
            if let Some(car) = self.cars.get(i) {
                for (id, part) in car.iter().zip(parts) {
                    world.set_instance(*id, part);
                }
            } else {
                let parts = parts.into_iter().map(|part| world.add_instance(part));
                self.cars.push(parts.collect());
            }
        }
    }

    fn car_parts(
        &self,
        shown: &Shown,
        coat: Coat,
        near: f32,
        (distance, fov): (f32, f32),
    ) -> Vec<Instance> {
        let mesh = |model: &Model| model.parts[0].meshes[model.level(distance, 1.0, fov)];
        let body = Mat4::from_rotation_translation(shown.turn, shown.at);
        let (skin, tint) = match coat {
            Coat::Skin(skin) => (skin, Vec3::ONE),
            Coat::Ghost(tint) => (kit::PALE, tint),
        };
        let light = mesh(&self.kit.get("car.light"));
        let mut parts = vec![
            instance(mesh(&self.kit.body(skin)), self.kit.lit, body),
            unshadowed(instance(light, self.kit.glow, body)),
        ];
        parts[0].appearance.tint = tint;
        let wheel = mesh(&self.kit.get("car.wheel"));
        for (i, &(lift, turned)) in shown.wheels.iter().enumerate() {
            let hub = build::hub(i);
            let steer = if i < 2 { -shown.steer } else { 0.0 };
            let turn = Quat::from_euler(EulerRot::YXZ, steer, -turned, 0.0);
            let at = vec3(hub) + Vec3::Y * lift;
            let place = body * Mat4::from_rotation_translation(turn, at);
            parts.push(instance(wheel, self.kit.lit, place));
        }
        if let Coat::Ghost(_) = coat {
            for part in &mut parts {
                part.shadow = ShadowCasting::NONE;
                part.appearance.fade = near;
                if part.material == self.kit.lit {
                    part.material = self.kit.ghost;
                }
            }
        }
        parts
    }
}
