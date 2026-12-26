//! The sky, and the colours several things share. Everything else comes from the kit.

use crate::shape::Shaper;
use race_master_sim::math::Vector;
use render_engine::glam::{Vec2, Vec3};
use render_engine::mesh::MeshData;

pub fn vec3(v: Vector) -> Vec3 {
    Vec3::new(v.0, v.1, v.2)
}

/// What makes ice of the kit's dark tarmac.
pub const ICE: Vec3 = Vec3::new(4.2, 6.4, 7.6);

/// Colours that several things share (linear).
pub const ORANGE: Vec3 = Vec3::new(0.95, 0.36, 0.04);
pub const TEAL: Vec3 = Vec3::new(0.02, 0.62, 0.58);

/// The sky from inside, 1 in radius: haze at the horizon, blue above, a glow about the sun.
pub fn sky(to_sun: Vec3) -> MeshData {
    let mut shaper = Shaper::new(1.0);
    const COLUMNS: u32 = 48;
    const ROWS: u32 = 28;
    shaper.sheet(COLUMNS, ROWS, |column, row| {
        let turn = column as f32 / COLUMNS as f32 * std::f32::consts::TAU;
        let t = row as f32 / ROWS as f32;
        // Closer rows at the horizon.
        let pitch = -0.25 + t.powf(1.7) * (std::f32::consts::FRAC_PI_2 + 0.25);
        let way = Vec3::new(
            turn.sin() * pitch.cos(),
            pitch.sin(),
            turn.cos() * pitch.cos(),
        );
        (way, Vec2::ZERO, through_haze(sky_color(way, to_sun)))
    });
    shaper.finish()
}

/// The sky's radius and how far the sea goes (metres).
pub const SKY: f32 = 5000.0;
/// The horizon's haze, into which everything far away goes.
pub const HAZE: Vec3 = Vec3::new(0.56, 0.72, 0.84);

/// Where haze begins, and where nothing else would be left (metres).
pub const CLEAR: f32 = 900.0;
pub const HAZY: f32 = 20_000.0;

/// The colour that is `color` once the haze has been over it as far away as the sky.
fn through_haze(color: Vec3) -> Vec3 {
    let share = (SKY - CLEAR) / (HAZY - CLEAR);
    ((color - HAZE * share) / (1.0 - share)).max(Vec3::ZERO)
}

fn sky_color(way: Vec3, to_sun: Vec3) -> Vec3 {
    let height = way.y.max(0.0);
    let zenith = Vec3::new(0.03, 0.15, 0.50);
    let middle = Vec3::new(0.16, 0.42, 0.80);
    let base = HAZE
        .lerp(middle, (height * 4.2).min(1.0).powf(0.8))
        .lerp(zenith, ((height - 0.2) * 1.4).clamp(0.0, 1.0));
    let near = way.dot(to_sun).max(0.0);
    base + Vec3::new(1.0, 0.72, 0.42) * (0.22 * near.powi(6) + 0.55 * near.powi(60))
}
