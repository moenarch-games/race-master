//! What a car touches. physics-engine finds which piece is there; the piece's own smooth road says
//! where exactly and which way it faces (see [`crate::piece`]).

use crate::math::{Vector, facing};
use crate::piece::{PIECES, RAIL};
use crate::surface::Surface;
use crate::track::{Course, Placed};
use physics_engine::CollisionLayers3d;
use physics_engine::approximate::{
    Body, Error, Material, PreparedTriangleMesh, QueryFilter, RayCast, RayFeature, Shape, World,
};
use std::sync::{Arc, LazyLock};

/// The road's meshes are only there for rays: a car's body meets the smooth road instead.
pub const ROAD: CollisionLayers3d = CollisionLayers3d::new(1, 1);
/// Cars and everything solid on the road.
pub const SOLID: CollisionLayers3d = CollisionLayers3d::new(2, 2);
/// Keys of the road's bodies count from here, those of the blocks from the second.
const ROAD_KEYS: u64 = 1_000;
const BLOCK_KEYS: u64 = 100_000;

/// The road under a point.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    /// Metres along the ray.
    pub distance: f32,
    pub point: Vector,
    /// Away from the road, on the side the ray came from.
    pub normal: Vector,
    /// The way the road leads.
    pub ahead: Vector,
    pub surface: Surface,
    /// On a pad that pushes.
    pub boost: bool,
    /// Which part of the course, and the metres along the whole course.
    pub part: usize,
    pub along: f32,
}

/// The ground of a run or a test.
pub trait Ground {
    /// The first road that the way from `origin` by `reach` meets.
    fn cast(&self, world: &World, origin: Vector, reach: Vector) -> Option<Touch>;

    /// How deep `point` is in a rail near `along` on the course, and the way out.
    fn rail(&self, _point: Vector, _along: f32) -> Option<(f32, Vector)> {
        None
    }
}

/// Endless level road, for tests.
impl Ground for Surface {
    fn cast(&self, _: &World, origin: Vector, reach: Vector) -> Option<Touch> {
        if origin.1 < 0.0 || reach.1 >= 0.0 {
            return None;
        }
        let share = -origin.1 / reach.1;
        (share <= 1.0).then(|| Touch {
            distance: share * reach.length(),
            point: origin + reach * share,
            normal: Vector::Y,
            ahead: -Vector::Z,
            surface: *self,
            boost: false,
            part: 0,
            along: 0.0,
        })
    }
}

/// The physics' share of every piece, prepared once.
static MESHES: LazyLock<Vec<(PreparedTriangleMesh, Vec<f32>)>> = LazyLock::new(|| {
    PIECES
        .iter()
        .flat_map(|piece| {
            let mesh = piece.mesh();
            [0, 1, 2, 3].map(|turn| {
                let spot = crate::track::Spot {
                    turn,
                    ..crate::track::Spot::default()
                };
                let vertices: Vec<Vector> =
                    mesh.vertices.iter().map(|&v| spot.outward(v)).collect();
                let prepared = PreparedTriangleMesh::new(&vertices, mesh.triangles.clone())
                    .expect("a mesh the physics takes");
                (prepared, mesh.along.clone())
            })
        })
        .collect()
});

fn mesh_of(part: &Placed) -> &'static (PreparedTriangleMesh, Vec<f32>) {
    &MESHES[usize::from(part.piece) * 4 + usize::from(part.at.turn)]
}

/// Puts the road and what stands on it into `world`.
///
/// # Errors
///
/// If the physics does not take it.
pub fn build(world: &mut World, course: &Course) -> Result<(), Error> {
    let mut blocks = BLOCK_KEYS;
    for (i, part) in course.parts.iter().enumerate() {
        let (mesh, _) = mesh_of(part);
        let key = Some(ROAD_KEYS + i as u64);
        let body =
            world.add_prepared_triangle_mesh(mesh, part.at.place(), Material::default(), key)?;
        world.set_layers(body, ROAD)?;
        for block in &part.piece().blocks {
            let [x, y, z] = block.centre;
            let [w, h, d] = block.size;
            let half = Vector(w / 2.0, h / 2.0, d / 2.0);
            let at = part.to_world(Vector(x, y, z));
            let mut body = Body::keyed(blocks, Shape::Box(half), at, 0.0);
            body.orientation = facing(part.at.outward(-Vector::Z), Vector::Y);
            body.friction = 0.15;
            body.layers = SOLID;
            world.add_body(body)?;
            blocks += 1;
        }
    }
    Ok(())
}

/// The road of a course.
#[derive(Clone, Debug)]
pub struct Road(pub Arc<Course>);

/// Rails stop a car's body this far inside the road's edge, and are felt this far beyond it.
const RAIL_INSIDE: f32 = 0.25;
const RAIL_BEYOND: f32 = 1.3;

impl Ground for Road {
    fn cast(&self, world: &World, origin: Vector, reach: Vector) -> Option<Touch> {
        let filter = QueryFilter {
            layers: ROAD,
            ..QueryFilter::default()
        };
        let hit = world
            .cast_ray_first(RayCast::new(origin, reach), filter)
            .expect("a finite ray")?;
        let key = world.body(hit.body)?.key?;
        let index = usize::try_from(key.checked_sub(ROAD_KEYS)?).ok()?;
        let part = &self.0.parts[index];
        let RayFeature::TriangleMeshTriangle(triangle) = hit.feature else {
            return None;
        };
        let piece = part.piece();
        let guess = mesh_of(part).1[triangle as usize / 4];
        let from = part.to_piece(origin);
        let way = part.at.inward(reach);
        let length = way.length();
        let way = way * (1.0 / length);
        // Where the ray meets the smooth road: a plane at every place along it.
        let mut distance = hit.distance;
        let mut frame = piece.beside(from + way * distance, guess);
        for _ in 0..2 {
            let steep = way.dot(frame.up);
            if steep.abs() < 0.05 {
                break;
            }
            distance = (frame.at - from).dot(frame.up) / steep;
            frame = piece.beside(from + way * distance, frame.along);
        }
        if distance < 0.0 || distance > length + 0.05 {
            return None;
        }
        let point = from + way * distance;
        let side = (point - frame.at).dot(frame.right());
        let boost = part
            .pads()
            .any(|pad| (pad.from..=pad.to).contains(&frame.along) && pad.under(side));
        let above = way.dot(frame.up) < 0.0;
        let normal = part.at.outward(frame.up);
        Some(Touch {
            distance,
            point: part.to_world(point),
            normal: if above { normal } else { -normal },
            ahead: part.at.outward(frame.ahead),
            surface: part.surface,
            boost: boost && above,
            part: index,
            along: self.0.begins[index] + frame.along,
        })
    }

    fn rail(&self, point: Vector, along: f32) -> Option<(f32, Vector)> {
        let course = &*self.0;
        let (mut index, _) = course.find(along);
        // The corner of a car may be on the next piece already.
        let mut frame;
        let mut tries = 0;
        loop {
            let part = &course.parts[index];
            let near = (along - course.begins[index]).clamp(0.0, part.piece().length);
            frame = part.piece().beside(part.to_piece(point), near);
            tries += 1;
            if tries < 3 && frame.along < 0.0 && index > 0 {
                index -= 1;
            } else if tries < 3
                && frame.along > part.piece().length
                && index + 1 < course.parts.len()
            {
                index += 1;
            } else {
                break;
            }
        }
        let part = &course.parts[index];
        if !part.rails || !part.piece().paved(frame.along) {
            return None;
        }
        let off = part.to_piece(point) - frame.at;
        let (side, over) = (off.dot(frame.right()), off.dot(frame.up));
        let deep = side.abs() - (frame.half - RAIL_INSIDE);
        if !(0.0..RAIL_BEYOND).contains(&deep) || !(-0.6..RAIL).contains(&over) {
            return None;
        }
        Some((deep, part.at.outward(frame.right() * -side.signum())))
    }
}
