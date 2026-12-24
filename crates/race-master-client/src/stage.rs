//! What stands in the world, as render-engine instances: the track, the coast around it and the
//! cars. It only reads the simulation.

use crate::kit::{self, BANKS, HEADS, Kit, Model, Part, ROCKS};
use crate::models::{self, ORANGE, SKY, TEAL, vec3};
use crate::shape::Dice;
use crate::texture;
use race_master_sim::car::{Car, Motion, build};
use race_master_sim::math::Quaternion;
use race_master_sim::piece::Frame;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Course, Placed};
use render_engine::glam::{EulerRot, IVec2, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::material::StandardMaterial;
use render_engine::mesh::MeshData;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};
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

/// A part of a model that stands in the world.
struct Standing {
    id: InstanceId,
    /// As it is in an upright world.
    base: Instance,
    model: Rc<Model>,
    part: usize,
    /// The middle of what the model fills, and how much larger it is than made.
    middle: Vec3,
    scale: f32,
    level: usize,
}

struct Rotor {
    standing: Standing,
    hub: Mat4,
    phase: f32,
}

pub struct Stage {
    kit: Kit,
    /// Stands still and goes with the track.
    track: Vec<Standing>,
    /// Where the lights of the checkpoints are in `track`.
    lights: Vec<usize>,
    rotors: Vec<Rotor>,
    sky: (InstanceId, Instance),
    sea: (InstanceId, Instance),
    /// The parts of each car.
    cars: Vec<Vec<InstanceId>>,
    tilt: Mat4,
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
fn standing(frame: &Frame) -> Mat4 {
    let turn = Mat3::from_cols(vec3(frame.right()), vec3(frame.up), -vec3(frame.ahead));
    Mat4::from_translation(vec3(frame.at)) * Mat4::from_mat3(turn)
}

fn standing_at(part: &Placed) -> Mat4 {
    let turn = Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2 * f32::from(part.at.turn));
    Mat4::from_translation(vec3(part.at.place())) * Mat4::from_mat3(turn)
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
    /// Its instance as the eye sees it.
    fn seen(&mut self, eye: Vec3, fov: f32, tilt: Mat4) -> Instance {
        let distance = self.middle.distance(eye);
        self.level = self.model.level(distance, self.scale, fov);
        Instance {
            mesh: self.model.parts[self.part].meshes[self.level],
            world_from_local: tilt * self.base.world_from_local,
            ..self.base
        }
    }
}

/// Which cells near the road are taken, and where the track lies.
struct Room {
    taken: HashSet<IVec2>,
    middle: Vec2,
    reach: f32,
}

impl Room {
    const CELL: f32 = 16.0;

    fn of(course: &Course) -> Self {
        let mut taken = HashSet::new();
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut along = 0.0;
        while along < course.length {
            let at = vec3(course.at(along).at);
            let at = Vec2::new(at.x, at.z);
            (low, high) = (low.min(at), high.max(at));
            taken.insert((at / Self::CELL).round().as_ivec2());
            along += 8.0;
        }
        Self {
            taken,
            middle: (low + high) / 2.0,
            reach: ((high - low) / 2.0).length(),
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
        let ripples = texture::ripples();
        let water = StandardMaterial {
            base_color: Vec4::new(0.018, 0.115, 0.135, 1.0),
            base_color_texture: Some(world.add_texture(&ripples.color)),
            normal_map_texture: Some(world.add_texture(&ripples.normal)),
            perceptual_roughness: 0.22,
            metallic: 0.0,
            reflectance: 0.55,
            ..StandardMaterial::default()
        };
        let water = world.add_material(&water);
        let dome = world.add_mesh(&models::sky(-SUN.normalize()));
        let scale = Mat4::from_scale(Vec3::splat(SKY));
        let dome = unshadowed(instance(dome, air, scale));
        let sheet = world.add_mesh(&sea_mesh());
        let sheet = unshadowed(instance(sheet, water, Mat4::IDENTITY));
        Ok(Self {
            sky: (world.add_instance(dome), dome),
            sea: (world.add_instance(sheet), sheet),
            kit,
            track: Vec::new(),
            lights: Vec::new(),
            rotors: Vec::new(),
            cars: Vec::new(),
            tilt: Mat4::IDENTITY,
        })
    }

    /// One part of a model at `place`; what shines casts no shadow.
    fn stand(&self, world: &mut World, model: &Rc<Model>, part: usize, place: Mat4) -> Standing {
        let Part { name, meshes } = &model.parts[part];
        let shines = name.ends_with("-light") || name.ends_with("-lamp");
        let base = if shines {
            unshadowed(instance(meshes[0], self.kit.glow, place))
        } else {
            instance(meshes[0], self.kit.lit, place)
        };
        Standing {
            id: world.add_instance(base),
            base,
            part,
            middle: place.transform_point3(model.middle()),
            scale: place.x_axis.length(),
            level: 0,
            model: Rc::clone(model),
        }
    }

    /// Stands the model of this name at `place`; where its first part is in `track`.
    fn put(&mut self, world: &mut World, name: &str, place: Mat4) -> usize {
        let model = self.kit.get(name);
        let first = self.track.len();
        for part in 0..model.parts.len() {
            let standing = self.stand(world, &model, part, place);
            self.track.push(standing);
        }
        first
    }

    /// Takes the old track and its coast down and builds another.
    pub fn build(&mut self, world: &mut World, course: &Course, seed: u32) {
        let rotors = self.rotors.drain(..).map(|rotor| rotor.standing);
        for standing in self.track.drain(..).chain(rotors) {
            world.remove_instance(standing.id);
        }
        self.lights.clear();
        self.tilt = Mat4::IDENTITY;
        for part in &course.parts {
            self.road(world, part);
        }
        self.gates(world, course);
        self.pylons(world, course);
        self.signs(world, course);
        let mut room = Room::of(course);
        self.stands(world, course, &mut room);
        self.coast(world, &mut room, seed);
    }

    fn road(&mut self, world: &mut World, placed: &Placed) {
        let model = self.kit.get(&format!("track.{}", placed.piece().id));
        let dirt = placed.surface == Surface::Dirt;
        let place = standing_at(placed);
        for (i, part) in model.parts.iter().enumerate() {
            let there = match part.name.as_str() {
                "road" => !dirt,
                "dirt" => dirt,
                "rail" => placed.rails,
                _ => true,
            };
            if there {
                let standing = self.stand(world, &model, i, place);
                self.track.push(standing);
            }
        }
    }

    fn gates(&mut self, world: &mut World, course: &Course) {
        let start = course.at(course.spawn() + 3.4);
        let gates = course.gates.iter().map(|gate| gate.frame);
        let finish = course.gates.len();
        for (i, frame) in std::iter::once(start).chain(gates).enumerate() {
            let (gate, light) = if i == 0 {
                ("gate.start", "gate.start-light")
            } else if i == finish {
                ("gate.finish", "gate.finish-light")
            } else {
                ("gate.check", "gate.check-light")
            };
            let place = standing(&frame);
            self.put(world, gate, place);
            let light = self.put(world, light, place);
            if i > 0 && i < finish {
                self.track[light].base.appearance.tint = ORANGE;
                self.lights.push(light);
            }
        }
    }

    /// Columns under the road where nothing is in their way.
    fn pylons(&mut self, world: &mut World, course: &Course) {
        let mut filled: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
        for part in &course.parts {
            for (cell, low, high) in part.cells() {
                filled.entry(cell).or_default().push((low, high));
            }
        }
        let mut along = 16.0;
        while along < course.length {
            let frame = course.at(along);
            let (part, inside) = course.find(along);
            along += 32.0;
            let (at, up) = (vec3(frame.at), vec3(frame.up));
            if up.y < 0.94 || !course.parts[part].piece().paved(inside) {
                continue;
            }
            // Whose cell is this, and is another road below it?
            let cell = |x: f32| ((x - 16.0) / 32.0).round() as i32 * 2 + 1;
            let candidates = [
                (cell(at.x), cell(at.z)),
                ((at.x / 16.0).round() as i32, (at.z / 16.0).round() as i32),
            ];
            let level = (at.y / 4.0) as i32;
            let below = candidates
                .iter()
                .filter_map(|cell| filled.get(cell))
                .flatten();
            if below.into_iter().any(|&(low, _)| low < level - 2) {
                continue;
            }
            let head = standing(&frame);
            // The column ends inside the head's collar, and is made 4 m high.
            let top = head.transform_point3(Vec3::NEG_Y * 3.8);
            let foot = Mat4::from_translation(top.with_y(0.0));
            let shaft = foot * Mat4::from_scale(Vec3::new(1.0, top.y / 4.0, 1.0));
            self.put(world, "pylon.head", head);
            self.put(world, "pylon.shaft", shaft);
            self.put(world, "pylon.foot", foot);
        }
    }

    /// A board outside every tight bend, looking to who comes.
    fn signs(&mut self, world: &mut World, course: &Course) {
        for (placed, &begins) in course.parts.iter().zip(&course.begins) {
            let (enters, turn) = (course.at(begins), placed.piece().turn);
            let middle = course.at(begins + placed.piece().length * 0.45);
            let id = &placed.piece().id;
            let tight = ["bend-1", "bend-2", "bank-2"]
                .iter()
                .any(|bend| id.starts_with(bend));
            if !tight || middle.up.1 < 0.8 {
                continue;
            }
            let (sign, side) = if turn == 1 {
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
            self.put(world, sign, place);
        }
    }

    /// People beside the start and the finish.
    fn stands(&mut self, world: &mut World, course: &Course, room: &mut Room) {
        const RADIUS: f32 = 15.0;
        let finish = course.gates.last().map_or(course.length, |gate| gate.along);
        for along in [course.spawn() + 4.0, finish] {
            let frame = course.at(along);
            for side in [-1.0f32, 1.0] {
                let out = vec3(frame.right()) * side;
                let place = (0..5).map(|i| vec3(frame.at) + out * (34.0 + 6.0 * i as f32));
                let mut place = place.map(|at| Vec2::new(at.x, at.z));
                if let Some(at) = place.find(|at| room.free(*at, RADIUS)) {
                    // They look at the road.
                    self.put(
                        world,
                        "stand.seats",
                        afloat(at, (-out.x).atan2(-out.z), 1.0),
                    );
                    room.take(at, RADIUS);
                }
            }
        }
    }

    fn coast(&mut self, world: &mut World, room: &mut Room, seed: u32) {
        const TAU: f32 = std::f32::consts::TAU;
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
                    let place = afloat(at, dice.between(0.0, TAU), 1.0);
                    for name in names {
                        self.put(world, name, place);
                    }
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
                self.put(world, name, afloat(at, dice.between(0.0, TAU), scale));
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
                self.put(world, name, afloat(at, dice.between(0.0, TAU), 1.0));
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
            self.put(world, "wind.tower", tower);
            let hub = tower * Mat4::from_translation(self.kit.hub);
            let standing = self.stand(world, &rotor, 0, hub);
            let phase = dice.between(0.0, TAU);
            self.rotors.push(Rotor {
                standing,
                hub,
                phase,
            });
        }
        // Land far away.
        for i in 0..6usize {
            let turn = i as f32 * 1.05 + dice.between(-0.3, 0.3);
            let far = dice.between(2300.0, 3000.0);
            let at = middle + Vec2::new(turn.sin(), turn.cos()) * far;
            let scale = dice.between(0.9, 1.4);
            let place = afloat(at, turn + std::f32::consts::PI, scale);
            let first = self.put(world, HEADS[i % 2], place);
            self.track[first].base.shadow = ShadowCasting::NONE;
        }
    }

    /// Lets the gates show which checkpoints were passed.
    pub fn passed(&mut self, count: usize) {
        for (i, &light) in self.lights.iter().enumerate() {
            let tint = if i < count { TEAL * 1.3 } else { ORANGE };
            let light = &mut self.track[light];
            if light.base.appearance.tint != tint {
                light.base.appearance.tint = tint;
                // No level is this one: it is set anew when it is shown next.
                light.level = usize::MAX;
            }
        }
    }

    /// Everything that moves, seen from `eye` in a world turned by `tilt`. The first car is the
    /// player's.
    pub fn show(
        &mut self,
        world: &mut World,
        cars: &[(Shown, Coat)],
        (eye, fov): (Vec3, f32),
        tilt: Mat4,
        time: f32,
    ) {
        let turned = tilt != self.tilt;
        self.tilt = tilt;
        for standing in &mut self.track {
            let before = standing.level;
            let seen = standing.seen(eye, fov, tilt);
            if turned || standing.level != before {
                world.set_instance(standing.id, seen);
            }
        }
        for rotor in &mut self.rotors {
            let turn = Mat4::from_rotation_z(-0.9 * time - rotor.phase);
            rotor.standing.base.world_from_local = rotor.hub * turn;
            let seen = rotor.standing.seen(eye, fov, tilt);
            world.set_instance(rotor.standing.id, seen);
        }
        let under = Vec3::new(
            (eye.x / 64.0).round() * 64.0,
            0.0,
            (eye.z / 64.0).round() * 64.0,
        );
        for ((id, base), at) in [
            (&mut self.sea, under),
            (&mut self.sky, eye.with_y(eye.y * 0.2)),
        ] {
            let mut moved = *base;
            moved.world_from_local = tilt * Mat4::from_translation(at) * base.world_from_local;
            world.set_instance(*id, moved);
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
            let parts = self.car_parts(shown, *coat, near, (distance, fov), tilt);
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
        tilt: Mat4,
    ) -> Vec<Instance> {
        let mesh = |model: &Model| model.parts[0].meshes[model.level(distance, 1.0, fov)];
        let body = tilt * Mat4::from_rotation_translation(shown.turn, shown.at);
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
                part.appearance.fade = 0.42 * near;
            }
        }
        parts
    }
}

/// The sea about the origin, paler over the shallows near the middle of the view.
fn sea_mesh() -> MeshData {
    let mut shaper = crate::shape::Shaper::new(34.0);
    let half = SKY * 0.98;
    shaper.sheet(28, 28, |column, row| {
        // Finer near the middle.
        let bend = |i: u32| {
            let t = i as f32 / 14.0 - 1.0;
            t * t.abs() * half
        };
        let at = Vec3::new(bend(column), 0.0, bend(row));
        let far = (at.length() / SKY).min(1.0);
        let tint = Vec3::ONE.lerp(Vec3::new(9.0, 3.6, 3.6), far.sqrt() * far);
        (at, Vec2::new(at.x, at.z), tint)
    });
    shaper.finish()
}
