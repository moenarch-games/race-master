//! What stands in the world, as render-engine instances: the track, the coast around it and the
//! cars. It only reads the simulation.

use crate::models::{self, ORANGE, Road, SKY, TEAL, vec3};
use crate::shape::Dice;
use crate::texture::{self, Surface as Texture};
use race_master_sim::car::{Car, Motion, build};
use race_master_sim::math::Quaternion;
use race_master_sim::piece::Frame;
use race_master_sim::surface::Surface;
use race_master_sim::track::{Course, Placed};
use render_engine::glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::material::StandardMaterial;
use render_engine::mesh::MeshData;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};
use std::collections::{HashMap, HashSet};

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

/// Colours a car can have (linear).
pub const PAINTS: [(&str, Vec3); 5] = [
    ("Signal", Vec3::new(0.85, 0.16, 0.02)),
    ("Tide", Vec3::new(0.01, 0.30, 0.42)),
    ("Gorse", Vec3::new(0.90, 0.56, 0.02)),
    ("Kelp", Vec3::new(0.05, 0.22, 0.06)),
    ("Chalk", Vec3::new(0.72, 0.74, 0.74)),
];

struct Materials {
    tarmac: MaterialId,
    dirt: MaterialId,
    rail: MaterialId,
    concrete: MaterialId,
    paint: MaterialId,
    rubber: MaterialId,
    glow: MaterialId,
    sea: MaterialId,
}

/// Meshes and the materials they wear.
type Look = Vec<(MeshId, MaterialId)>;

struct CarLook {
    paint: MeshId,
    trim: MeshId,
    lights: MeshId,
    wheel: MeshId,
}

/// The instances of one car.
struct CarBody {
    parts: Vec<InstanceId>,
}

/// An arch that shows by its colour whether it was passed.
struct Arch {
    glow: InstanceId,
    base: Instance,
}

pub struct Stage {
    materials: Materials,
    car: CarLook,
    roads: HashMap<(u8, bool, bool), Look>,
    /// Stands still: with the instance as it is in an upright world.
    fixed: Vec<(InstanceId, Instance)>,
    /// Of the fixed ones, those that belong to the track and go with it.
    track: Vec<(InstanceId, Instance)>,
    arches: Vec<Arch>,
    rotors: Vec<(InstanceId, Instance, Mat4, f32)>,
    sky: (InstanceId, Instance),
    sea: (InstanceId, Instance),
    cars: Vec<CarBody>,
    tilt: Mat4,
    meshes: Vec<MeshId>,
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

impl Stage {
    pub fn new(world: &mut World) -> Self {
        let mut textured = |texture: &Texture, base: StandardMaterial| {
            let material = StandardMaterial {
                base_color_texture: Some(world.add_texture(&texture.color)),
                normal_map_texture: Some(world.add_texture(&texture.normal)),
                ..base
            };
            world.add_material(&material)
        };
        let rough = |roughness: f32| StandardMaterial {
            base_color: Vec4::ONE,
            perceptual_roughness: roughness,
            metallic: 0.0,
            reflectance: 0.4,
            ..StandardMaterial::default()
        };
        let tarmac = textured(&texture::tarmac(), rough(0.72));
        let dirt = textured(&texture::dirt(), rough(0.95));
        let rail = textured(&texture::rail(), rough(0.45));
        let concrete = textured(&texture::grain(), rough(0.85));
        let sea = textured(
            &texture::ripples(),
            StandardMaterial {
                base_color: Vec4::new(0.018, 0.115, 0.135, 1.0),
                reflectance: 0.55,
                ..rough(0.22)
            },
        );
        let paint = world.add_material(&StandardMaterial {
            reflectance: 0.6,
            ..rough(0.28)
        });
        let rubber = world.add_material(&rough(0.7));
        let glow = world.add_material(&StandardMaterial {
            unlit: true,
            ..rough(1.0)
        });
        let materials = Materials {
            tarmac,
            dirt,
            rail,
            concrete,
            paint,
            rubber,
            glow,
            sea,
        };
        let model = models::car();
        let car = CarLook {
            paint: world.add_mesh(&model.paint),
            trim: world.add_mesh(&model.trim),
            lights: world.add_mesh(&model.lights),
            wheel: world.add_mesh(&model.wheel),
        };
        let dome = world.add_mesh(&models::sky(-SUN.normalize()));
        let scale = Mat4::from_scale(Vec3::splat(SKY));
        let dome = unshadowed(instance(dome, materials.glow, scale));
        let sheet = world.add_mesh(&sea_mesh());
        let sheet = unshadowed(instance(sheet, materials.sea, Mat4::IDENTITY));
        Self {
            sky: (world.add_instance(dome), dome),
            sea: (world.add_instance(sheet), sheet),
            materials,
            car,
            roads: HashMap::new(),
            fixed: Vec::new(),
            track: Vec::new(),
            arches: Vec::new(),
            rotors: Vec::new(),
            cars: Vec::new(),
            tilt: Mat4::IDENTITY,
            meshes: Vec::new(),
        }
    }

    fn put(&mut self, world: &mut World, base: Instance) -> InstanceId {
        let id = world.add_instance(base);
        self.track.push((id, base));
        id
    }

    fn mesh(&mut self, world: &mut World, mesh: &MeshData) -> MeshId {
        let id = world.add_mesh(mesh);
        self.meshes.push(id);
        id
    }

    /// Takes the old track and its coast down and builds another.
    pub fn build(&mut self, world: &mut World, course: &Course, seed: u32) {
        for (id, _) in self.track.drain(..).chain(self.fixed.drain(..)) {
            world.remove_instance(id);
        }
        for (id, ..) in self.rotors.drain(..) {
            world.remove_instance(id);
        }
        self.arches.clear();
        for mesh in self.meshes.drain(..) {
            world.remove_mesh(mesh);
        }
        self.tilt = Mat4::IDENTITY;
        for part in &course.parts {
            let key = (part.piece, part.surface == Surface::Dirt, part.rails);
            if !self.roads.contains_key(&key) {
                let look = self.road_look(world, part);
                self.roads.insert(key, look);
            }
            let place = standing_at(part);
            for (mesh, material) in self.roads[&key].clone() {
                self.put(world, instance(mesh, material, place));
            }
        }
        self.gates(world, course);
        self.pylons(world, course);
        self.coast(world, course, seed);
    }

    fn road_look(&self, world: &mut World, part: &Placed) -> Look {
        let Road {
            deck,
            body,
            rails,
            glow,
        } = models::road(part.piece(), part.rails, 0);
        let deck_material = match part.surface {
            Surface::Tarmac => self.materials.tarmac,
            Surface::Dirt => self.materials.dirt,
        };
        let mut look = vec![
            (world.add_mesh(&deck), deck_material),
            (world.add_mesh(&body), self.materials.concrete),
        ];
        look.extend(rails.map(|mesh| (world.add_mesh(&mesh), self.materials.rail)));
        look.extend(glow.map(|mesh| (world.add_mesh(&mesh), self.materials.glow)));
        look
    }

    fn gates(&mut self, world: &mut World, course: &Course) {
        let half = course.at(0.0).half;
        let plain = models::arch(half, false);
        let chequered = models::arch(half, true);
        let [plain, chequered] = [plain, chequered]
            .map(|(frame, glow)| [frame, glow].map(|mesh| self.mesh(world, &mesh)));
        let start = course.at(course.spawn() + 3.4);
        let gates = course.gates.iter().map(|gate| gate.frame);
        let finish = course.gates.len();
        for (i, frame) in std::iter::once(start).chain(gates).enumerate() {
            let ends = i == 0 || i == finish;
            let [body, glow] = if ends { chequered } else { plain };
            let place = standing(&frame);
            let concrete = self.materials.concrete;
            self.put(world, instance(body, concrete, place));
            let mut base = unshadowed(instance(glow, self.materials.glow, place));
            base.appearance.tint = if ends { Vec3::splat(0.9) } else { ORANGE };
            let id = self.put(world, base);
            if !ends {
                self.arches.push(Arch { glow: id, base });
            }
        }
    }

    /// Columns under the road where nothing is in their way.
    fn pylons(&mut self, world: &mut World, course: &Course) {
        let shaft = models::pylon();
        let shaft = self.mesh(world, &shaft);
        let head = models::pylon_head(7.0);
        let head = self.mesh(world, &head);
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
            let concrete = self.materials.concrete;
            let foot = Vec3::new(at.x, -6.0, at.z);
            let height = at.y - 2.6 + 6.0;
            let place =
                Mat4::from_translation(foot) * Mat4::from_scale(Vec3::new(1.0, height, 1.0));
            self.put(world, instance(shaft, concrete, place));
            self.put(world, instance(head, concrete, standing(&frame)));
        }
    }

    fn coast(&mut self, world: &mut World, course: &Course, seed: u32) {
        let mut dice = Dice::new(seed ^ 0x5ea);
        let mut taken: HashSet<(i32, i32)> = HashSet::new();
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut along = 0.0;
        while along < course.length {
            let at = vec3(course.at(along).at);
            let at = Vec2::new(at.x, at.z);
            (low, high) = (low.min(at), high.max(at));
            let cell = (at / 32.0).round().as_ivec2();
            for x in -1..=1 {
                for y in -1..=1 {
                    taken.insert((cell.x + x, cell.y + y));
                }
            }
            along += 16.0;
        }
        let middle = (low + high) / 2.0;
        let reach = ((high - low) / 2.0).length();
        let free = |at: Vec2, radius: f32| {
            let cells = (radius / 32.0).ceil() as i32;
            let cell = (at / 32.0).round().as_ivec2();
            (-cells..=cells)
                .all(|x| (-cells..=cells).all(|y| !taken.contains(&(cell.x + x, cell.y + y))))
        };
        let concrete = self.materials.concrete;
        let stacks: Vec<MeshId> = (0..5)
            .map(|i| self.mesh(world, &models::stack(seed.wrapping_add(i))))
            .collect();
        let banks: Vec<MeshId> = (0..3)
            .map(|i| self.mesh(world, &models::sandbank(seed.wrapping_add(i))))
            .collect();
        // Rocks and banks, close to the road and farther out.
        for i in 0..110u32 {
            let (from, to) = if i % 2 == 0 {
                (0.0, reach)
            } else {
                (reach * 0.8, reach + 900.0)
            };
            let (turn, far) = (
                dice.between(0.0, std::f32::consts::TAU),
                dice.between(from, to),
            );
            let at = middle + Vec2::from_angle(turn) * far;
            let rock = i % 3 != 0;
            let (radius, tall) = if rock {
                let tall = dice.between(10.0, 52.0) * if far > reach { 1.5 } else { 1.0 };
                (tall * dice.between(0.5, 1.1), tall)
            } else {
                (dice.between(18.0, 60.0), dice.between(0.5, 1.4))
            };
            if !free(at, radius * 0.6) {
                continue;
            }
            let spin = Quat::from_rotation_y(dice.between(0.0, 6.0));
            let (mesh, foot) = if rock {
                (stacks[(i / 3) as usize % stacks.len()], -2.0)
            } else {
                (banks[(i / 3) as usize % banks.len()], -0.4)
            };
            let scale = Vec3::new(radius, tall, radius * dice.between(0.7, 1.2));
            let place = Vec3::new(at.x, foot, at.y);
            let place = Mat4::from_scale_rotation_translation(scale, spin, place);
            self.put(world, instance(mesh, concrete, place));
        }
        // One lighthouse on a rock where it can be seen from the track.
        for _ in 0..12 {
            let turn = dice.between(0.0, std::f32::consts::TAU);
            let at = middle + Vec2::from_angle(turn) * (reach * 0.7 + dice.between(40.0, 160.0));
            if !free(at, 24.0) {
                continue;
            }
            let (tower, lamp) = models::lighthouse();
            let [tower, lamp] = [tower, lamp].map(|mesh| self.mesh(world, &mesh));
            let rock = Mat4::from_scale_rotation_translation(
                Vec3::new(34.0, 12.0, 30.0),
                Quat::IDENTITY,
                Vec3::new(at.x, -2.0, at.y),
            );
            self.put(world, instance(stacks[0], concrete, rock));
            let foot = Mat4::from_translation(Vec3::new(at.x, 9.0, at.y));
            self.put(world, instance(tower, concrete, foot));
            let glow = self.materials.glow;
            self.put(world, unshadowed(instance(lamp, glow, foot)));
            break;
        }
        // A row of turbines out at sea.
        let (tower, blades) = models::turbine();
        let [tower, blades] = [tower, blades].map(|mesh| self.mesh(world, &mesh));
        let row = dice.between(0.0, std::f32::consts::TAU);
        let way = Vec2::from_angle(row + 1.4);
        for i in 0..7 {
            let at =
                middle + Vec2::from_angle(row) * (reach + 420.0) + way * (i as f32 - 3.0) * 260.0;
            let turned =
                Mat4::from_translation(Vec3::new(at.x, 0.0, at.y)) * Mat4::from_rotation_y(0.6);
            self.put(world, instance(tower, concrete, turned));
            let hub = turned * Mat4::from_translation(Vec3::Y * models::HUB + Vec3::NEG_Z * 2.0);
            let base = instance(blades, concrete, hub);
            self.rotors
                .push((world.add_instance(base), base, hub, dice.between(0.0, 6.0)));
        }
        // Land far away.
        for i in 0..6 {
            let mesh = models::headland(seed.wrapping_add(i));
            let mesh = self.mesh(world, &mesh);
            let turn = i as f32 * 1.05 + dice.between(-0.3, 0.3);
            let far = dice.between(2300.0, 3400.0);
            let at = Vec3::new(
                middle.x + turn.sin() * far,
                0.0,
                middle.y + turn.cos() * far,
            );
            let size = Vec3::new(
                dice.between(1500.0, 2600.0),
                dice.between(90.0, 260.0),
                1200.0,
            );
            let turned = Quat::from_rotation_y(turn + std::f32::consts::PI);
            let place = Mat4::from_scale_rotation_translation(size, turned, at);
            self.put(world, unshadowed(instance(mesh, concrete, place)));
        }
    }

    /// Lets the arches show which checkpoints were passed.
    pub fn passed(&mut self, world: &mut World, count: usize) {
        for (i, arch) in self.arches.iter_mut().enumerate() {
            let tint = if i < count { TEAL * 1.3 } else { ORANGE };
            if arch.base.appearance.tint == tint {
                continue;
            }
            arch.base.appearance.tint = tint;
            for (id, base) in &mut self.track {
                if *id == arch.glow {
                    base.appearance.tint = tint;
                }
            }
            let mut turned = arch.base;
            turned.world_from_local = self.tilt * turned.world_from_local;
            world.set_instance(arch.glow, turned);
        }
    }

    /// Everything that moves, seen from `eye` in a world turned by `tilt`. The first car is the
    /// player's; the others are ghosts and see-through.
    pub fn show(
        &mut self,
        world: &mut World,
        cars: &[(Shown, Vec3, bool)],
        eye: Vec3,
        tilt: Mat4,
        time: f32,
    ) {
        if tilt != self.tilt {
            self.tilt = tilt;
            for (id, base) in &self.track {
                let mut turned = *base;
                turned.world_from_local = tilt * base.world_from_local;
                world.set_instance(*id, turned);
            }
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
        for (id, base, hub, phase) in &self.rotors {
            let mut turned = *base;
            turned.world_from_local = tilt * *hub * Mat4::from_rotation_z(-0.9 * time - phase);
            world.set_instance(*id, turned);
        }
        while self.cars.len() > cars.len() {
            for id in self.cars.pop().expect("a car").parts {
                world.remove_instance(id);
            }
        }
        for (i, (shown, paint, ghost)) in cars.iter().enumerate() {
            // A ghost is there to be chased: it fades where it would hide the player's car or fill
            // the view.
            let near = shown.at.distance(cars[0].0.at) / 5.0;
            let near = near.min((shown.at.distance(eye) - 3.0) / 6.0);
            let whole = if *ghost {
                0.42 * near.clamp(0.0, 1.0)
            } else {
                1.0
            };
            let parts = self.car_parts(shown, *paint, whole, tilt);
            if let Some(body) = self.cars.get(i) {
                for (id, part) in body.parts.iter().zip(parts) {
                    world.set_instance(*id, part);
                }
            } else {
                let parts = parts.into_iter().map(|part| world.add_instance(part));
                let parts = parts.collect();
                self.cars.push(CarBody { parts });
            }
        }
    }

    fn car_parts(&self, shown: &Shown, paint: Vec3, whole: f32, tilt: Mat4) -> Vec<Instance> {
        let body = tilt * Mat4::from_rotation_translation(shown.turn, shown.at);
        let mut parts = vec![
            instance(self.car.paint, self.materials.paint, body),
            instance(self.car.trim, self.materials.rubber, body),
            instance(self.car.lights, self.materials.glow, body),
        ];
        parts[0].appearance.tint = paint;
        for (i, &(lift, turned)) in shown.wheels.iter().enumerate() {
            let hub = build::hub(i);
            let steer = if i < 2 { -shown.steer } else { 0.0 };
            let turn = Quat::from_euler(EulerRot::YXZ, steer, -turned, 0.0);
            let at = vec3(hub) + Vec3::Y * lift;
            let place = body * Mat4::from_rotation_translation(turn, at);
            parts.push(instance(self.car.wheel, self.materials.rubber, place));
        }
        if whole < 1.0 {
            for part in &mut parts {
                part.shadow = ShadowCasting::NONE;
                part.appearance.fade = whole;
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
