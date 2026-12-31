//! The sea: the engine's water over a bed of sand. The bed rises to every sandbank and rock, so the
//! shallows, the foam along the shore and the deep far out all come from how deep the water is.

use crate::kit;
use crate::models::SKY;
use noise_kernels::{Permutation, simplex2};
use render_engine::glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::material::{HexTiling, Sampling, StandardMaterial, Stochastic, WaterMaterial};
use render_engine::mesh::MeshData;
use render_engine::wgpu::TextureFormat;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World,
};

/// Something that stands in the water, and how the sand lies about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shore {
    at: Vec2,
    /// Half of its length and width, turned by so much.
    half: Vec2,
    turn: f32,
    /// How deep the sand lies along its edge.
    edge: f32,
    /// How far the sand falls off, in halves.
    fall: f32,
}

impl Shore {
    /// The shore about this model of the kit, if it is one that sand gathers about.
    pub fn of(name: &str, at: Vec2, turn: f32, scale: f32) -> Option<Self> {
        let (half, edge, fall) = match name {
            // Their own sand goes on to 0.9 m under water.
            "bank.sand-1" => (Vec2::new(33.0, 17.0), 0.55, 1.1),
            "bank.sand-2" => (Vec2::new(34.0, 30.5), 0.55, 0.9),
            "rock.stack-1" | "rock.stack-2" => (Vec2::splat(9.0), 1.0, 1.6),
            "rock.stack-3" => (Vec2::new(11.0, 14.0), 0.9, 1.5),
            "rock.stack-4" => (Vec2::new(24.0, 26.0), 0.9, 1.0),
            "rock.arch" => (Vec2::new(31.0, 11.0), 1.1, 0.9),
            _ => return None,
        };
        Some(Self {
            at,
            half: half * scale,
            turn,
            edge: edge * scale,
            fall,
        })
    }

    /// The shore about a rock of any shape.
    pub fn about(at: Vec2, radius: f32) -> Self {
        Self {
            at,
            half: Vec2::splat(radius * 0.8),
            turn: 0.0,
            edge: 1.0,
            fall: 1.3,
        }
    }

    /// How deep the sand it gathers lies here, and how much of the bed is that sand.
    fn sand(&self, at: Vec2) -> (f32, f32) {
        // As the model's own x and z.
        let near = Vec2::from_angle(self.turn).rotate(at - self.at) / self.half;
        let out = ((near.length() - 0.85) / self.fall).clamp(0.0, 1.0);
        (self.edge, 1.0 - out * out * (3.0 - 2.0 * out))
    }

    fn reach(&self) -> f32 {
        self.half.max_element() * (0.85 + self.fall)
    }
}

/// How deep the bed lies where nothing stands. Pylons and rocks go down to 3 m.
const DEPTH: f32 = 2.5;
/// How deep it goes at the edge of what is drawn of it.
const DEEP: f32 = 26.0;
/// How far beyond the track the bed is drawn, and over how much of that it falls off (metres).
const BEYOND: f32 = 620.0;
const FALLS: f32 = 330.0;
/// The bed's cells (metres), and the most of them along a side.
const CELL: f32 = 9.0;
const MOST: u32 = 230;
/// The bed's colours over its picture (linear).
const SAND: Vec3 = Vec3::new(1.06, 0.94, 0.70);
const WEED: Vec3 = Vec3::new(0.20, 0.30, 0.20);

pub struct Sea {
    sand: MaterialId,
    /// The bed's mesh and instance, and what it was made for.
    bed: Option<(MeshId, InstanceId)>,
    made: (Vec<Shore>, Vec2, f32),
    surface: Instance,
    /// Nothing in a dry land.
    shown: Option<InstanceId>,
}

fn still(mesh: MeshId, material: MaterialId) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: Mat4::IDENTITY,
        skin: None,
        shadow: ShadowCasting::NONE,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

impl Sea {
    pub fn new(world: &mut World) -> Self {
        let picture = include_bytes!("../assets/surfaces/sand.jpg");
        let picture = kit::picture(picture, TextureFormat::Rgba8UnormSrgb, 4);
        let picture = world.add_texture(&picture);
        let sand = world.add_material(&StandardMaterial {
            base_color_texture: Some(picture),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            sampling: Some(Sampling {
                stochastic: Stochastic::Hex(HexTiling::default()),
                ..Sampling::default()
            }),
            ..StandardMaterial::default()
        });
        let water = world.add_water_material(&WaterMaterial {
            // A clear, warm sea: red goes first, and what comes back out of the deep is turquoise.
            absorption: Vec3::new(0.34, 0.075, 0.042),
            scattering: Vec3::new(0.004, 0.060, 0.115),
            ripple_scale: 2.6,
            ripple_strength: 0.075,
            ripple_drift: 0.35,
            perceptual_roughness: 0.10,
            refraction: 0.012,
            fallback_depth: DEEP,
            waves: 0.075,
            wave_length: 8.0,
            wave_direction: Vec2::new(0.6, 0.8),
            foam: 0.9,
            foam_depth: 0.55,
            foam_width: 3.6,
            caustics: 0.07,
            caustic_scale: 2.0,
            ..WaterMaterial::default()
        });
        let surface = still(world.add_mesh(&surface()), water);
        Self {
            sand,
            bed: None,
            made: (Vec::new(), Vec2::ZERO, 0.0),
            surface,
            shown: Some(world.add_instance(surface)),
        }
    }

    /// Takes the sea away, or brings it back.
    pub fn show(&mut self, world: &mut World, there: bool) {
        match (self.shown, there) {
            (Some(id), false) => {
                world.remove_instance(id);
                self.shown = None;
                self.clear(world);
            }
            (None, true) => self.shown = Some(world.add_instance(self.surface)),
            _ => {}
        }
    }

    fn clear(&mut self, world: &mut World) {
        if let Some((mesh, id)) = self.bed.take() {
            world.remove_instance(id);
            world.remove_mesh(mesh);
        }
    }

    /// Lays the bed under a track about `middle` that reaches so far. It stays while nothing about
    /// it changes.
    pub fn lay(&mut self, world: &mut World, shores: Vec<Shore>, middle: Vec2, reach: f32) {
        let wanted = (shores, middle, reach);
        if self.bed.is_some() && self.made == wanted {
            return;
        }
        self.clear(world);
        let mesh = world.add_mesh(&bed(&wanted.0, middle, reach));
        let id = world.add_instance(still(mesh, self.sand));
        self.bed = Some((mesh, id));
        self.made = wanted;
    }

    /// Keeps the surface about the eye.
    pub fn follow(&self, world: &mut World, eye: Vec3) {
        let Some(id) = self.shown else { return };
        let mut moved = self.surface;
        moved.world_from_local = Mat4::from_translation(Vec3::new(
            (eye.x / 64.0).round() * 64.0,
            0.0,
            (eye.z / 64.0).round() * 64.0,
        ));
        world.set_instance(id, moved);
    }
}

/// Level water to the horizon, finer near the middle.
fn surface() -> MeshData {
    const SIDE: u32 = 24;
    let along = |i: usize| {
        let t = i as f32 / (SIDE / 2) as f32 - 1.0;
        t * t.abs() * SKY * 0.98
    };
    let mut mesh = MeshData {
        indices: squares(SIDE),
        ..MeshData::default()
    };
    for (column, row) in corners(SIDE) {
        let at = Vec3::new(along(column), 0.0, along(row));
        mesh.positions.push(at);
        mesh.normals.push(Vec3::Y);
        mesh.uvs.push(Vec2::new(at.x, at.z));
    }
    mesh
}

/// The corners of a grid of this many squares a side, row by row: column and row.
fn corners(side: u32) -> impl Iterator<Item = (usize, usize)> {
    let side = side as usize;
    (0..=side).flat_map(move |row| (0..=side).map(move |column| (column, row)))
}

/// The grid's triangles, seen from above.
fn squares(side: u32) -> Vec<u32> {
    (0..side * side)
        .flat_map(|square| {
            let p = square / side * (side + 1) + square % side;
            let q = p + side + 1;
            [p, q, p + 1, p + 1, q, q + 1]
        })
        .collect()
}

fn bed(shores: &[Shore], middle: Vec2, reach: f32) -> MeshData {
    let lattice = Permutation::from_seed(5);
    let noise = |at: Vec2, across: f64| {
        simplex2(&lattice, f64::from(at.x) / across, f64::from(at.y) / across) as f32
    };
    let half = reach + BEYOND;
    let side = ((2.0 * half / CELL).ceil() as u32).min(MOST);
    let step = 2.0 * half / side as f32;
    let from = middle - Vec2::splat(half);
    let wide = side as usize + 1;
    let place = |column: usize, row: usize| from + Vec2::new(column as f32, row as f32) * step;
    // What the shores make of each corner: how deep the sand lies, and how much of it is theirs.
    let mut gathered = vec![(DEPTH, 0.0f32); wide * wide];
    for shore in shores {
        let low = ((shore.at - shore.reach() - from) / step).max(Vec2::ZERO);
        let high = ((shore.at + shore.reach() - from) / step).min(Vec2::splat(side as f32));
        for row in low.y as usize..=high.y.max(0.0) as usize {
            for column in low.x as usize..=high.x.max(0.0) as usize {
                let (edge, share) = shore.sand(place(column, row));
                if let Some(there) = gathered.get_mut(row * wide + column) {
                    let depth = DEPTH + (edge - DEPTH) * share;
                    *there = (there.0.min(depth), there.1.max(share));
                }
            }
        }
    }
    let mut mesh = MeshData {
        indices: squares(side),
        ..MeshData::default()
    };
    for ((column, row), (sand, near)) in corners(side).zip(gathered) {
        let at = place(column, row);
        let swell = noise(at, 145.0) + 0.5 * noise(at, 50.0);
        let out = (at - middle).abs().max_element() - (half - FALLS);
        let out = (out / FALLS).clamp(0.0, 1.0);
        let depth = sand + 0.28 * swell * (1.0 - near) + (DEEP - DEPTH) * out * out;
        mesh.positions.push(Vec3::new(at.x, -depth, at.y));
        mesh.uvs.push(at / 14.0);
        mesh.tangents.push(Vec4::new(1.0, 0.0, 0.0, 1.0));
        // Weed grows in patches, not where sand is thrown up.
        let weed = noise(at + 900.0, 170.0) + 0.6 * noise(at, 46.0);
        let weed = ((weed + 0.1) / 0.9).clamp(0.0, 1.0) * (1.0 - near).powi(2);
        mesh.colors.push(SAND.lerp(WEED, 0.7 * weed).extend(1.0));
    }
    let high = |column: usize, row: usize| {
        mesh.positions[row.min(wide - 1) * wide + column.min(wide - 1)].y
    };
    mesh.normals = corners(side)
        .map(|(column, row)| {
            let x = high(column + 1, row) - high(column.saturating_sub(1), row);
            let z = high(column, row + 1) - high(column, row.saturating_sub(1));
            Vec3::new(-x, 2.0 * step, -z).normalize()
        })
        .collect();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sand_rises_to_a_bank_and_falls_off_far_out() {
        let bank = Shore::of("bank.sand-1", Vec2::new(40.0, -20.0), 0.7, 1.0).unwrap();
        let mesh = bed(&[bank], Vec2::ZERO, 300.0);
        let depth = |at: Vec2| {
            let away = |p: &Vec3| Vec2::new(p.x, p.z).distance(at);
            let mut near = mesh.positions.clone();
            near.sort_by(|a, b| away(a).total_cmp(&away(b)));
            -near[0].y
        };
        // The bank's own sand ends 0.9 m under water: the bed covers its edge.
        assert!(depth(bank.at) < 0.9);
        assert!((1.8..3.0).contains(&depth(Vec2::new(-200.0, 200.0))));
        assert!(depth(Vec2::new(-900.0, 900.0)) > 20.0);
        assert!(mesh.normals.iter().all(|normal| normal.y > 0.5));
        assert!(Shore::of("sea.buoy", Vec2::ZERO, 0.0, 1.0).is_none());
    }
}
