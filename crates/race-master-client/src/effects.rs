//! Dust, smoke and spray: puffs that drift and fade, as instances that turn with the tilted world
//! (particles of the engine live in an upright one).

use crate::shape::{Dice, Shaper};
use render_engine::glam::{Mat4, Vec3};
use render_engine::material::StandardMaterial;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};

const MOST: usize = 72;

#[derive(Clone, Copy)]
struct Puff {
    at: Vec3,
    way: Vec3,
    age: f32,
    lasts: f32,
    size: f32,
    color: Vec3,
}

pub struct Effects {
    mesh: MeshId,
    material: MaterialId,
    puffs: Vec<Puff>,
    shown: Vec<InstanceId>,
    dice: Dice,
}

impl Effects {
    pub fn new(world: &mut World) -> Self {
        let mut shaper = Shaper::new(1.0);
        shaper.tint(Vec3::ONE);
        const SIDES: u32 = 9;
        for ring in 0..5u32 {
            let circle = |ring: u32| {
                let angle = ring as f32 / 5.0 * std::f32::consts::PI;
                (angle.sin(), -angle.cos())
            };
            let ((from, low), (to, high)) = (circle(ring), circle(ring + 1));
            shaper.bar(
                Vec3::Y * low,
                Vec3::Y * high,
                (from.max(0.01), to.max(0.01)),
                SIDES,
            );
        }
        let material = StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..StandardMaterial::default()
        };
        Self {
            mesh: world.add_mesh(&shaper.finish()),
            material: world.add_material(&material),
            puffs: Vec::new(),
            shown: Vec::new(),
            dice: Dice::new(5),
        }
    }

    pub fn clear(&mut self) {
        self.puffs.clear();
    }

    pub fn puff(&mut self, at: Vec3, way: Vec3, size: f32, lasts: f32, color: Vec3) {
        let mut off = || self.dice.between(-1.0, 1.0);
        let off = Vec3::new(off(), off(), off());
        if self.puffs.len() == MOST {
            self.puffs.remove(0);
        }
        self.puffs.push(Puff {
            at: at + off * size * 0.4,
            way: way + off * 1.2,
            age: 0.0,
            lasts,
            size,
            color,
        });
    }

    pub fn show(&mut self, world: &mut World, seconds: f32, tilt: Mat4) {
        for puff in &mut self.puffs {
            puff.age += seconds / puff.lasts;
            puff.at += puff.way * seconds;
            puff.way *= (-2.5 * seconds).exp();
        }
        self.puffs.retain(|puff| puff.age < 1.0);
        while self.shown.len() > self.puffs.len() {
            world.remove_instance(self.shown.pop().expect("a puff"));
        }
        for (i, puff) in self.puffs.iter().enumerate() {
            let size = puff.size * (0.5 + 1.6 * puff.age);
            let place =
                tilt * Mat4::from_translation(puff.at) * Mat4::from_scale(Vec3::splat(size));
            let instance = Instance {
                mesh: self.mesh,
                material: self.material,
                world_from_local: place,
                skin: None,
                shadow: ShadowCasting::NONE,
                appearance: Appearance {
                    tint: puff.color,
                    fade: 0.45 * (1.0 - puff.age),
                },
                previous_world_from_local: None,
            };
            if let Some(&id) = self.shown.get(i) {
                world.set_instance(id, instance);
            } else {
                self.shown.push(world.add_instance(instance));
            }
        }
    }
}
