//! Models of the pieces that the kit has none of. The kit's straight slope is a road like any other:
//! laid along a piece's own frames, tile after tile, it is that piece, with the same tarmac, rails and
//! girder. So a new piece looks like the others and needs nothing drawn for it.

use crate::models::vec3;
use race_master_sim::math::Vector;
use race_master_sim::piece::{PIECES, Piece};
use render_engine::glam::{Vec3, Vec4};
use render_engine::mesh::MeshData;
use render_engine_kits::lod::LodChain;

/// The kit's piece that is bent: a straight one with a row of corners every two metres.
pub const TILE: &str = "climb";

/// A mesh of [`TILE`], laid along all the road of `piece`.
pub fn bent(tile: &MeshData, piece: &Piece) -> MeshData {
    let slope = PIECES.iter().find(|piece| piece.id == TILE);
    let slope = slope.expect("the kit's slope");
    let (ahead, up) = (vec3(slope.frames[0].ahead), vec3(slope.frames[0].up));
    let half = slope.frames[0].half;
    let mut mesh = MeshData::default();
    for &[from, to] in &piece.deck {
        let count = ((to - from) / slope.length).round().max(1.0);
        let long = (to - from) / count;
        for i in 0..count as usize {
            let first = mesh.positions.len() as u32;
            for (at, normal) in tile.positions.iter().zip(&tile.normals) {
                let along = at.dot(ahead) / slope.length;
                let frame = piece.at(from + long * (i as f32 + along));
                // What stands beside the edge stays as far beside it where the road is narrower.
                let inside = at.x.clamp(-half, half);
                let aside = inside / half * frame.half + at.x - inside;
                let place = frame.at + frame.right() * aside + frame.up * at.dot(up);
                let turned = |v: Vec3| -> Vector {
                    frame.right() * v.x + frame.up * v.dot(up) + frame.ahead * v.dot(ahead)
                };
                mesh.positions.push(vec3(place));
                mesh.normals.push(vec3(turned(*normal)));
                if let Some(tangent) = tile
                    .tangents
                    .get(mesh.tangents.len() % tile.positions.len())
                {
                    let way = vec3(turned(tangent.truncate()));
                    mesh.tangents.push(Vec4::from((way, tangent.w)));
                }
            }
            mesh.uvs.extend(&tile.uvs);
            mesh.colors.extend(&tile.colors);
            mesh.indices.extend(tile.indices.iter().map(|i| first + i));
        }
    }
    mesh
}

/// The chain of `tile` for a larger model with these corners: its levels change as far from its edge.
pub fn chain(tile: &LodChain, corners: &[Vec3]) -> LodChain {
    let low = corners.iter().copied().fold(Vec3::MAX, Vec3::min);
    let high = corners.iter().copied().fold(Vec3::MIN, Vec3::max);
    let mut chain = tile.clone();
    chain.center = (low + high) / 2.0;
    let far = corners.iter().map(|at| at.distance(chain.center));
    chain.radius = far.fold(1.0, f32::max);
    for level in &mut chain.levels {
        if level.min_screen_size > 0.0 {
            let ends = tile.radius / level.min_screen_size;
            level.min_screen_size = chain.radius / (ends + chain.radius);
        }
    }
    chain
}
