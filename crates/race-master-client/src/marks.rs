//! What the player's tyres leave on the road: rubber on tarmac, ruts in dirt, scratches on ice. They
//! stay through every new try until as many newer ones have come.

use crate::models::vec3;
use race_master_sim::car::{Wheel, build};
use race_master_sim::surface::Surface;
use render_engine::glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::material::{AlphaMode, DepthBias, Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::wgpu::TextureFormat;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};

/// Pieces of marks, and the steps in each: only the piece that grows is sent to the GPU.
const PIECES: usize = 28;
const STEPS: usize = 64;
/// A step this long at least (metres).
const STEP: f32 = 0.35;
/// How far above the drawn road.
const OVER: f32 = 0.02;

/// One side to the other of a mark, and how much it shows.
#[derive(Clone, Copy)]
struct Edge {
    left: Vec3,
    right: Vec3,
    normal: Vec3,
    /// Metres since the mark began.
    along: f32,
    color: Vec4,
}

struct Piece {
    data: MeshData,
    from: Vec3,
    /// Not yet as the GPU has it.
    changed: bool,
    shown: Option<(MeshId, InstanceId)>,
}

pub struct Marks {
    pieces: Vec<Piece>,
    material: MaterialId,
    /// Where the next step goes.
    piece: usize,
    step: usize,
    last: [Option<Edge>; 4],
}

/// A mark's colour and strength under this wheel.
fn left_by(wheel: &Wheel, speed: f32) -> Vec4 {
    let most = |value: f32, from: f32, to: f32| ((value - from) / (to - from)).clamp(0.0, 1.0);
    match wheel.surface {
        Surface::Tarmac => {
            let slides = most(wheel.slip, 0.6, 1.2) * most(wheel.scrub, 0.8, 4.0);
            Vec4::new(0.006, 0.006, 0.007, 0.85 * slides)
        }
        Surface::Dirt => {
            let digs = 0.55 * most(speed, 1.0, 8.0) + 0.35 * most(wheel.scrub, 1.0, 8.0);
            Vec4::new(0.045, 0.022, 0.009, digs)
        }
        Surface::Ice => {
            let cuts = 0.35 * most(speed, 1.0, 8.0) + 0.5 * most(wheel.scrub, 0.8, 6.0);
            Vec4::new(0.86, 0.94, 1.0, cuts)
        }
    }
}

/// Fades to both sides and is streaked along, as a tread leaves it.
fn tread() -> TextureData {
    const SIDE: usize = 32;
    let mut dice = crate::shape::Dice::new(9);
    let streaks: Vec<f32> = (0..SIDE).map(|_| dice.between(0.62, 1.0)).collect();
    let texels = (0..SIDE * SIDE).flat_map(|i| {
        let (x, y) = (i % SIDE, i / SIDE);
        let side = ((x as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0).abs();
        let edge = ((1.0 - side) / 0.3).min(1.0);
        let block = if (y / 4) % 2 == 0 { 1.0 } else { 0.86 };
        let alpha = edge * edge * (3.0 - 2.0 * edge) * streaks[x] * block;
        [255, 255, 255, (alpha * 255.0) as u8]
    });
    TextureData {
        width: SIDE as u32,
        height: SIDE as u32,
        format: TextureFormat::Rgba8UnormSrgb,
        levels: crate::land::levels(texels.collect(), SIDE),
        sampler: Sampler {
            anisotropy_clamp: Some(8),
            ..Sampler::default()
        },
    }
}

impl Marks {
    pub fn new(world: &mut World) -> Self {
        let material = StandardMaterial {
            base_color_texture: Some(world.add_texture(&tread())),
            perceptual_roughness: 0.9,
            reflectance: 0.2,
            alpha_mode: AlphaMode::Blend,
            depth_bias: DepthBias::DECAL,
            ..StandardMaterial::default()
        };
        Self {
            pieces: Vec::new(),
            material: world.add_material(&material),
            piece: 0,
            step: 0,
            last: [None; 4],
        }
    }

    /// Takes them all away.
    pub fn clear(&mut self) {
        for piece in &mut self.pieces {
            piece.data.positions.fill(Vec3::ZERO);
            piece.changed = true;
        }
        (self.piece, self.step) = (0, 0);
        self.lift();
    }

    /// What comes next begins a mark of its own.
    pub fn lift(&mut self) {
        self.last = [None; 4];
    }

    /// The wheels stand here now, and the car goes this way. `drawn` is where the picture's road is
    /// under a point of the simulation's, along its normal.
    pub fn roll(
        &mut self,
        wheels: &[Wheel; 4],
        velocity: Vec3,
        drawn: impl Fn(Vec3, Vec3) -> Option<Vec3>,
    ) {
        for (i, wheel) in wheels.iter().enumerate() {
            // The rear wheels run in the front ones' ruts.
            let rolls = i < 2 && wheel.surface != Surface::Tarmac;
            if !wheel.grounded() || rolls {
                self.last[i] = None;
                continue;
            }
            let (at, normal) = (vec3(wheel.contact), vec3(wheel.normal));
            let across = velocity.cross(normal);
            let Some(across) = across.try_normalize().filter(|_| velocity.length() > 0.5) else {
                continue;
            };
            let half = across * (build::WHEEL_WIDTH * 0.52);
            let lying = |at| drawn(at, normal).unwrap_or(at) + normal * OVER;
            let (left, right) = (lying(at - half), lying(at + half));
            let edge = |along| Edge {
                left,
                right,
                normal,
                along,
                color: left_by(wheel, velocity.length()),
            };
            let Some(last) = self.last[i] else {
                self.last[i] = Some(edge(0.0));
                continue;
            };
            let gone = ((left + right) / 2.0).distance((last.left + last.right) / 2.0);
            if gone < STEP {
                continue;
            }
            let edge = edge(last.along + gone);
            if gone < 4.0 && last.color.w + edge.color.w > 0.02 {
                self.draw(&last, &edge);
            }
            self.last[i] = Some(edge);
        }
    }

    fn draw(&mut self, from: &Edge, to: &Edge) {
        if self.step == STEPS {
            (self.piece, self.step) = ((self.piece + 1) % PIECES, 0);
        }
        if self.piece == self.pieces.len() {
            let data = MeshData {
                positions: vec![Vec3::ZERO; STEPS * 4],
                normals: vec![Vec3::Y; STEPS * 4],
                uvs: vec![Vec2::ZERO; STEPS * 4],
                colors: vec![Vec4::ZERO; STEPS * 4],
                indices: (0..STEPS as u32 * 4)
                    .step_by(4)
                    .flat_map(|a| [a, a + 1, a + 3, a, a + 3, a + 2])
                    .collect(),
                ..MeshData::default()
            };
            self.pieces.push(Piece {
                data,
                from: from.left,
                changed: true,
                shown: None,
            });
        }
        let piece = &mut self.pieces[self.piece];
        piece.changed = true;
        if self.step == 0 {
            // What stood here is the oldest.
            piece.from = from.left;
            piece.data.positions.fill(Vec3::ZERO);
        }
        for (i, edge) in [from, to].into_iter().enumerate() {
            for (j, at) in [edge.left, edge.right].into_iter().enumerate() {
                let corner = self.step * 4 + i * 2 + j;
                piece.data.positions[corner] = at - piece.from;
                piece.data.normals[corner] = edge.normal;
                piece.data.uvs[corner] = Vec2::new(j as f32, edge.along / 0.6);
                piece.data.colors[corner] = edge.color;
            }
        }
        self.step += 1;
    }

    /// Sends what has changed since the last frame.
    pub fn show(&mut self, world: &mut World) {
        for piece in self.pieces.iter_mut().filter(|piece| piece.changed) {
            piece.changed = false;
            let mesh = match piece.shown {
                Some((mesh, _)) => {
                    world.set_mesh(mesh, &piece.data);
                    mesh
                }
                None => world.add_mesh(&piece.data),
            };
            let instance = Instance {
                mesh,
                material: self.material,
                world_from_local: Mat4::from_translation(piece.from),
                skin: None,
                shadow: ShadowCasting::NONE,
                appearance: Appearance::DEFAULT,
                previous_world_from_local: None,
            };
            match piece.shown {
                Some((_, id)) => world.set_instance(id, instance),
                None => piece.shown = Some((mesh, world.add_instance(instance))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::math::Vector;

    /// Wheels that are where `along` says, sliding or not.
    #[allow(clippy::field_reassign_with_default)]
    fn wheels(along: f32, scrub: f32) -> [Wheel; 4] {
        std::array::from_fn(|i| {
            let hub = build::hub(i);
            let mut wheel = Wheel::default();
            wheel.load = 1.0;
            (wheel.slip, wheel.scrub) = (scrub, scrub);
            wheel.contact = Vector(hub.0, 0.0, hub.2 - along);
            wheel.normal = Vector::Y;
            wheel
        })
    }

    #[test]
    fn only_a_sliding_tyre_marks_tarmac_and_the_oldest_marks_go() {
        let mut world = World::mirrored();
        let mut marks = Marks::new(&mut world);
        let ahead = Vec3::NEG_Z * 40.0;
        for tick in 0..100 {
            marks.roll(&wheels(tick as f32 * 0.4, 0.2), ahead, |at, _| Some(at));
        }
        assert!(marks.pieces.is_empty());
        for tick in 0..100 {
            marks.roll(&wheels(tick as f32 * 0.4, 8.0), ahead, |at, _| Some(at));
        }
        // Four wheels, a step each a tick but for the first.
        assert_eq!((marks.piece * STEPS + marks.step).div_ceil(4), 99);
        let piece = &marks.pieces[0];
        let [a, b, c] = [0, 1, 2].map(|i| piece.data.positions[piece.data.indices[i] as usize]);
        assert!((b - a).cross(c - a).y > 0.0, "it looks up");
        for tick in 0..2_000 {
            marks.roll(&wheels(tick as f32 * 0.4, 8.0), ahead, |at, _| Some(at));
        }
        assert_eq!(marks.pieces.len(), PIECES);
        marks.show(&mut world);
        assert!(marks.pieces.iter().all(|piece| !piece.changed));
        marks.clear();
        let mut left = marks.pieces.iter().flat_map(|piece| &piece.data.positions);
        assert!(left.all(|at| *at == Vec3::ZERO));
    }
}
