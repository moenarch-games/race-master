//! What things look like when the kit has no model for them: roads swept from the pieces' own
//! frames, gates, pylons, the car, and the coast around, all built in code.

use crate::shape::{Dice, Shaper};
use crate::texture::ROAD_REPEAT;
use race_master_sim::car::build;
use race_master_sim::math::Vector;
use race_master_sim::piece::{Frame, GATE, Piece, RAIL};
use render_engine::glam::{Mat4, Vec2, Vec3};
use render_engine::mesh::MeshData;

pub fn vec3(v: Vector) -> Vec3 {
    Vec3::new(v.0, v.1, v.2)
}

/// Colours that several things share (linear).
pub const ORANGE: Vec3 = Vec3::new(0.95, 0.36, 0.04);
pub const TEAL: Vec3 = Vec3::new(0.02, 0.62, 0.58);
const CONCRETE: Vec3 = Vec3::new(0.42, 0.45, 0.47);
const DARK: Vec3 = Vec3::new(0.035, 0.04, 0.05);

/// A point of a cross-section: a share of the half width, metres beside that, metres above the
/// road, and the texture's U.
type Corner = (f32, f32, f32, f32);

fn place(frame: &Frame, corner: Corner) -> Vec3 {
    let (share, aside, above, _) = corner;
    vec3(frame.at) + vec3(frame.right()) * (share * frame.half + aside) + vec3(frame.up) * above
}

/// Draws the line from corner `a` to `b` along the road; it is seen from the side on which `a` to
/// `b` runs to the left, looking ahead.
fn sweep(shaper: &mut Shaper, frames: &[Frame], [a, b]: [Corner; 2], repeat: f32, tint: Vec3) {
    let rows = frames.len() as u32 - 1;
    let tile = shaper.tile();
    shaper.sheet(1, rows, |column, row| {
        let frame = &frames[row as usize];
        let corner = if column == 0 { a } else { b };
        let v = -frame.along / repeat;
        (place(frame, corner), Vec2::new(corner.3, v) * tile, tint)
    });
}

/// The stretches of a piece's road as rows of frames; `skip` leaves out so many between two.
fn stretches(piece: &Piece, skip: usize) -> Vec<Vec<Frame>> {
    piece
        .deck
        .iter()
        .map(|&[from, to]| {
            let inner = piece.frames.iter().map(|frame| frame.along);
            let inner: Vec<f32> = inner
                .filter(|along| (from + 0.01..to - 0.01).contains(along))
                .collect();
            let kept = inner.iter().skip(skip).step_by(skip + 1).copied();
            let cuts = std::iter::once(from).chain(kept).chain(std::iter::once(to));
            cuts.map(|along| piece.at(along)).collect()
        })
        .collect()
}

/// The meshes of a piece, by the material they wear.
pub struct Road {
    pub deck: MeshData,
    pub body: MeshData,
    pub rails: Option<MeshData>,
    /// What shines by itself.
    pub glow: Option<MeshData>,
}

pub fn road(piece: &Piece, rails: bool, skip: usize) -> Road {
    let mut deck = Shaper::new(1.0);
    let mut body = Shaper::new(4.0);
    let mut rail = Shaper::new(1.0);
    let mut glow = Shaper::new(1.0);
    for frames in stretches(piece, skip) {
        let top = [(1.0, 0.0, 0.0, 1.0), (-1.0, 0.0, 0.0, 0.0)];
        sweep(&mut deck, &frames, top, ROAD_REPEAT, Vec3::ONE);
        // A slender girder: the edge, sloping in below to a keel.
        let edge = CONCRETE * 1.25;
        let hull: [(Corner, Corner, Vec3); 6] = [
            ((1.0, 0.0, -0.35, 0.0), (1.0, 0.0, 0.0, 0.1), edge),
            ((0.45, 0.0, -1.15, 0.5), (1.0, 0.0, -0.35, 0.0), CONCRETE),
            (
                (0.0, 0.0, -1.15, 1.0),
                (0.45, 0.0, -1.15, 0.5),
                CONCRETE * 0.8,
            ),
            (
                (-0.45, 0.0, -1.15, 1.5),
                (0.0, 0.0, -1.15, 1.0),
                CONCRETE * 0.8,
            ),
            ((-1.0, 0.0, -0.35, 2.0), (-0.45, 0.0, -1.15, 1.5), CONCRETE),
            ((-1.0, 0.0, 0.0, 2.1), (-1.0, 0.0, -0.35, 2.0), edge),
        ];
        for (a, b, tint) in hull {
            sweep(&mut body, &frames, [a, b], 8.0, tint);
        }
        // Closed where it ends in the air.
        for (frame, out) in [(&frames[0], 1.0), (&frames[frames.len() - 1], -1.0)] {
            let ring = [
                (1.0, 0.0, 0.0, 0.0),
                (1.0, 0.0, -0.35, 0.0),
                (0.45, 0.0, -1.15, 0.0),
                (-0.45, 0.0, -1.15, 0.0),
                (-1.0, 0.0, -0.35, 0.0),
                (-1.0, 0.0, 0.0, 0.0),
            ];
            let corners = ring.map(|corner| place(frame, corner));
            body.tint(CONCRETE);
            body.plate(&corners, vec3(frame.at) + vec3(frame.ahead) * out);
        }
        if rails {
            for side in [1.0, -1.0] {
                let at = |aside: f32, above: f32, u: f32| (side, aside * side, above, u);
                let (inner, outer) = (0.02, 0.14);
                // (a, b) for the right side; mirrored, the other way round.
                let mut panel = |a: Corner, b: Corner| {
                    let line = if side > 0.0 { [a, b] } else { [b, a] };
                    sweep(&mut rail, &frames, line, 2.0, Vec3::ONE);
                };
                panel(at(inner, RAIL, 0.5), at(inner, 0.0, 0.0));
                panel(at(outer, RAIL, 0.6), at(inner, RAIL, 0.5));
                panel(at(outer, -0.35, 1.2), at(outer, RAIL, 0.6));
            }
        }
    }
    for pad in &piece.pads {
        boost(&mut glow, piece, pad.from, pad.to, pad.half);
    }
    for block in &piece.blocks {
        let ([x, y, z], [w, h, d]) = (block.centre, block.size);
        let half = Vec3::new(w, h, d) / 2.0;
        rail.block(
            Mat4::from_translation(Vec3::new(x, y, z)),
            half,
            0.06,
            0.0,
            1,
        );
    }
    let some = |shaper: Shaper| (!shaper.is_empty()).then(|| shaper.finish());
    Road {
        deck: deck.finish(),
        body: body.finish(),
        rails: some(rail),
        glow: some(glow),
    }
}

/// Arrows on a pad.
fn boost(glow: &mut Shaper, piece: &Piece, from: f32, to: f32, half: f32) {
    let point = |along: f32, side: f32| {
        let frame = piece.at(along);
        vec3(frame.at) + vec3(frame.right()) * side + vec3(frame.up) * 0.03
    };
    let above = |along: f32| point(along, 0.0) - vec3(piece.at(along).up);
    let count = ((to - from) / 2.6) as u32;
    let step = (to - from) / count as f32;
    for i in 0..count {
        let at = from + step * i as f32;
        for side in [-1.0, 1.0] {
            glow.tint(TEAL * 1.6);
            let corners = [
                point(at, side * half),
                point(at + 1.2, side * half),
                point(at + 2.3, 0.0),
                point(at + 1.1, 0.0),
            ];
            glow.plate(&corners, above(at));
        }
    }
    for side in [-1.0, 1.0] {
        glow.tint(TEAL);
        let corners = [
            point(from, side * (half + 0.1)),
            point(to, side * (half + 0.1)),
            point(to, side * (half + 0.3)),
            point(from, side * (half + 0.3)),
        ];
        glow.plate(&corners, above(from));
    }
}

/// An arch over the road at `half` width: its posts and beam, and what shines on it. Its middle
/// is on the road, the way through is −Z.
pub fn arch(half: f32, chequered: bool) -> (MeshData, MeshData) {
    let mut frame = Shaper::new(3.0);
    let mut glow = Shaper::new(1.0);
    let out = half + 0.55;
    for side in [-1.0, 1.0] {
        frame.tint(DARK * 2.0);
        let foot = Vec3::new(side * out, -0.9, 0.0);
        frame.beam(
            foot,
            Vec3::new(side * out, GATE + 0.9, 0.0),
            0.5,
            0.9,
            Vec3::Z,
            1,
        );
        frame.tint(CONCRETE);
        let stay = Vec3::new(side * (out + 0.1), -0.7, 1.9);
        frame.beam(
            stay,
            Vec3::new(side * out, GATE * 0.6, 0.3),
            0.22,
            0.22,
            Vec3::X,
            2,
        );
        glow.tint(Vec3::ONE);
        glow.block(
            Mat4::from_translation(Vec3::new(side * (out - 0.27), GATE / 2.0, 0.0)),
            Vec3::new(0.04, GATE / 2.0 - 0.3, 0.12),
            0.01,
            0.0,
            3,
        );
    }
    frame.tint(DARK * 2.0);
    frame.beam(
        Vec3::new(-out, GATE + 0.55, 0.0),
        Vec3::new(out, GATE + 0.55, 0.0),
        0.9,
        1.0,
        Vec3::Y,
        4,
    );
    let width = 2.0 * out - 0.8;
    if chequered {
        let (columns, rows) = (28, 2);
        let size = Vec2::new(width / columns as f32, 0.42);
        for column in 0..columns {
            for row in 0..rows {
                if (column + row) % 2 == 0 {
                    continue;
                }
                for face in [-1.0, 1.0] {
                    let at = Vec3::new(
                        -width / 2.0 + size.x * (column as f32 + 0.5),
                        GATE + 0.34 + size.y * row as f32,
                        face * 0.47,
                    );
                    glow.block(
                        Mat4::from_translation(at),
                        Vec3::new(size.x / 2.0, size.y / 2.0, 0.02),
                        0.004,
                        0.0,
                        5,
                    );
                }
            }
        }
    } else {
        for face in [-1.0, 1.0] {
            glow.block(
                Mat4::from_translation(Vec3::new(0.0, GATE + 0.55, face * 0.47)),
                Vec3::new(width / 2.0, 0.13, 0.02),
                0.01,
                0.0,
                6,
            );
        }
    }
    (frame.finish(), glow.finish())
}

/// A column of height 1 under a road, to be stretched, and its head.
pub fn pylon() -> MeshData {
    let mut shaper = Shaper::new(4.0);
    shaper.tint(CONCRETE * 0.95);
    shaper.bar(Vec3::ZERO, Vec3::Y, (1.0, 0.72), 10);
    shaper.finish()
}

pub fn pylon_head(half: f32) -> MeshData {
    let mut shaper = Shaper::new(4.0);
    shaper.tint(CONCRETE * 0.9);
    for side in [-1.0, 1.0] {
        shaper.beam(
            Vec3::new(0.0, -3.4, 0.0),
            Vec3::new(side * half * 0.5, -1.1, 0.0),
            0.7,
            0.5,
            Vec3::Z,
            1,
        );
    }
    shaper.finish()
}

/// A closed skin over rings of points from the nose to the tail.
fn hull(shaper: &mut Shaper, rings: &[(f32, f32, f32, f32, f32)], tint: Vec3) {
    // (z, half width below, half width above, bottom, top): eight corners a ring.
    let ring = |&(z, below, above, bottom, top): &(f32, f32, f32, f32, f32)| {
        let waist = bottom + (top - bottom) * 0.45;
        [
            (below * 0.86, bottom),
            (below, bottom + (top - bottom) * 0.2),
            (below * 0.98, waist),
            (above, top),
            (-above, top),
            (-below * 0.98, waist),
            (-below, bottom + (top - bottom) * 0.2),
            (-below * 0.86, bottom),
        ]
        .map(|(x, y)| Vec3::new(x, y, z))
    };
    shaper.tint(tint);
    for pair in rings.windows(2) {
        let (a, b) = (ring(&pair[0]), ring(&pair[1]));
        let middle = (a.iter().sum::<Vec3>() + b.iter().sum::<Vec3>()) / 16.0;
        for i in 0..8 {
            let j = (i + 1) % 8;
            shaper.plate(&[a[i], a[j], b[j], b[i]], middle);
        }
    }
    let (first, last) = (ring(&rings[0]), ring(&rings[rings.len() - 1]));
    let inside = Vec3::new(0.0, first[0].y + 0.05, (first[0].z + last[0].z) / 2.0);
    shaper.plate(&first, inside);
    shaper.plate(&last, inside);
}

/// The car: what is painted, what is not, and its lights. The wheels are apart.
pub struct CarModel {
    pub paint: MeshData,
    pub trim: MeshData,
    pub lights: MeshData,
    pub wheel: MeshData,
}

/// A low closed racer with its wheels in open arches, a spine and a tail plane.
pub fn car() -> CarModel {
    let mut paint = Shaper::new(2.0);
    // Between the wheels, narrow at both axles.
    hull(
        &mut paint,
        &[
            (-2.12, 0.30, 0.10, 0.20, 0.30),
            (-1.80, 0.46, 0.24, 0.17, 0.42),
            (-1.30, 0.54, 0.34, 0.16, 0.56),
            (-0.72, 0.62, 0.46, 0.16, 0.66),
            (0.00, 0.80, 0.50, 0.16, 0.70),
            (0.70, 0.74, 0.46, 0.17, 0.72),
            (1.30, 0.56, 0.36, 0.20, 0.70),
            (1.95, 0.44, 0.26, 0.28, 0.60),
        ],
        Vec3::ONE,
    );
    let white = Vec3::splat(0.9);
    for side in [-1.0, 1.0] {
        // Fenders over the wheels.
        for (z, rise) in [(-build::AXLE, 0.0), (build::AXLE, 0.05)] {
            paint.tint(Vec3::ONE);
            let x = side * build::TRACK;
            let arch: Vec<Vec3> = (0..=6)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.12 + 0.76 * i as f32 / 6.0);
                    Vec3::new(x, 0.34 + 0.47 * a.sin() + rise, z - 0.52 * a.cos())
                })
                .collect();
            for pair in arch.windows(2) {
                paint.beam(pair[0], pair[1], 0.36, 0.05, Vec3::Y, 1);
            }
        }
        // A stripe along the flank, and the pods.
        paint.tint(white);
        paint.beam(
            Vec3::new(side * 0.80, 0.42, -0.35),
            Vec3::new(side * 0.77, 0.44, 0.72),
            0.03,
            0.12,
            Vec3::Y,
            2,
        );
    }
    paint.tint(Vec3::ONE);
    paint.block(
        Mat4::from_translation(Vec3::new(0.0, 0.98, 1.92)),
        Vec3::new(0.82, 0.022, 0.20),
        0.01,
        0.0,
        3,
    );
    for side in [-1.0, 1.0] {
        paint.block(
            Mat4::from_translation(Vec3::new(side * 0.83, 0.90, 1.94)),
            Vec3::new(0.02, 0.16, 0.26),
            0.01,
            0.0,
            4,
        );
    }

    let mut trim = Shaper::new(2.0);
    trim.tint(DARK);
    trim.block(
        Mat4::from_translation(Vec3::new(0.0, 0.17, 0.05)),
        Vec3::new(0.90, 0.03, 1.95),
        0.01,
        0.0,
        5,
    );
    trim.block(
        Mat4::from_translation(Vec3::new(0.0, 0.16, -2.02)),
        Vec3::new(0.90, 0.025, 0.20),
        0.01,
        0.0,
        6,
    );
    for side in [-1.0, 1.0] {
        trim.beam(
            Vec3::new(side * 0.22, 0.58, 1.70),
            Vec3::new(side * 0.24, 0.97, 1.94),
            0.05,
            0.16,
            Vec3::Z,
            7,
        );
        for z in [-build::AXLE, build::AXLE] {
            trim.beam(
                Vec3::new(side * 0.4, 0.36, z),
                Vec3::new(side * 0.72, 0.34, z),
                0.06,
                0.10,
                Vec3::Y,
                8,
            );
        }
    }
    // The canopy.
    hull(
        &mut trim,
        &[
            (-0.78, 0.40, 0.18, 0.62, 0.68),
            (-0.30, 0.46, 0.27, 0.66, 0.92),
            (0.20, 0.44, 0.27, 0.68, 0.98),
            (0.75, 0.32, 0.16, 0.68, 0.88),
            (1.35, 0.14, 0.06, 0.66, 0.74),
        ],
        Vec3::new(0.012, 0.03, 0.045),
    );

    let mut lights = Shaper::new(1.0);
    for side in [-1.0, 1.0] {
        lights.tint(Vec3::new(1.0, 0.98, 0.9) * 1.4);
        lights.block(
            Mat4::from_translation(Vec3::new(side * 0.40, 0.40, -1.84)),
            Vec3::new(0.09, 0.025, 0.05),
            0.008,
            0.0,
            9,
        );
        lights.tint(Vec3::new(1.0, 0.04, 0.03));
        lights.block(
            Mat4::from_translation(Vec3::new(side * 0.30, 0.50, 1.95)),
            Vec3::new(0.12, 0.03, 0.02),
            0.008,
            0.0,
            10,
        );
    }

    let mut wheel = Shaper::new(1.0);
    let (r, w) = (build::WHEEL_RADIUS, build::WHEEL_WIDTH / 2.0);
    wheel.tint(Vec3::splat(0.028));
    wheel.bar(Vec3::NEG_X * w * 0.8, Vec3::X * w * 0.8, (r, r), 20);
    wheel.bar(Vec3::NEG_X * w, Vec3::X * w, (r * 0.93, r * 0.93), 20);
    wheel.tint(Vec3::splat(0.55));
    for i in 0..5 {
        let a = std::f32::consts::TAU * i as f32 / 5.0;
        let rim = Vec3::new(0.0, a.sin(), a.cos()) * r * 0.66;
        for side in [-1.0, 1.0] {
            let at = Vec3::X * side * (w + 0.005);
            wheel.beam(at, at + rim, 0.02, 0.075, Vec3::X, 11);
        }
    }
    CarModel {
        paint: paint.finish(),
        trim: trim.finish(),
        lights: lights.finish(),
        wheel: wheel.finish(),
    }
}

/// A column of rock in the sea, 1 high and about 1 wide.
pub fn stack(seed: u32) -> MeshData {
    let mut dice = Dice::new(seed);
    let mut shaper = Shaper::new(0.35);
    const SIDES: u32 = 13;
    const ROWS: u32 = 11;
    let lean = Vec3::new(dice.between(-0.08, 0.08), 0.0, dice.between(-0.08, 0.08));
    let bumps: Vec<f32> = (0..SIDES * (ROWS + 1)).map(|_| dice.next()).collect();
    let width: Vec<f32> = (0..=ROWS)
        .map(|row| {
            let t = row as f32 / ROWS as f32;
            // The sea gnaws at the foot; the top is a flat cap.
            let body = 0.42 - 0.10 * t + 0.06 * (t * 9.0).sin();
            match row {
                0 => 0.50,
                1 => 0.36,
                ROWS => 0.0,
                _ => body,
            }
        })
        .collect();
    shaper.sheet(SIDES, ROWS, |column, row| {
        let turn = -((column % SIDES) as f32) / SIDES as f32 * std::f32::consts::TAU;
        let bump = bumps[(row * SIDES + column % SIDES) as usize];
        let t = row as f32 / ROWS as f32;
        let radius = width[row as usize] * (0.8 + 0.4 * bump);
        let y = if row == ROWS { 1.0 } else { t * 0.98 };
        let at = Vec3::new(turn.sin() * radius, y, turn.cos() * radius) + lean * t;
        // Beds of rock, dark where the tide stands, grass on top.
        let bed = 0.85 + 0.3 * ((row * 7 + 3) % 5) as f32 / 4.0;
        let rock = Vec3::new(0.36, 0.27, 0.20) * bed;
        let tint = match row {
            0 | 1 => Vec3::new(0.07, 0.075, 0.06),
            ROWS => Vec3::new(0.16, 0.25, 0.07),
            _ if row == ROWS - 1 => Vec3::new(0.20, 0.27, 0.09),
            _ => rock,
        };
        let around = column as f32 / SIDES as f32 * 2.2;
        (at, Vec2::new(around, t * 1.0), tint)
    });
    shaper.finish()
}

/// A bank of sand that the tide leaves dry, 1 in radius.
pub fn sandbank(seed: u32) -> MeshData {
    let mut dice = Dice::new(seed);
    let (a, b) = (dice.between(0.0, 6.0), dice.between(0.0, 6.0));
    let mut shaper = Shaper::new(0.08);
    shaper.sheet(24, 3, |column, row| {
        let turn = -((column % 24) as f32) / 24.0 * std::f32::consts::TAU;
        let t = 1.0 - row as f32 / 3.0;
        let edge = 1.0 + 0.22 * (turn * 2.0 + a).sin() + 0.12 * (turn * 5.0 + b).sin();
        let at = Vec3::new(
            turn.sin() * t * edge,
            1.0 - t * t * 2.0,
            turn.cos() * t * edge,
        );
        let wet = Vec3::new(0.30, 0.23, 0.13);
        let dry = Vec3::new(0.62, 0.50, 0.31);
        (at, Vec2::new(at.x, at.z), wet.lerp(dry, 1.0 - t))
    });
    shaper.finish()
}

/// A lighthouse on its rock: the tower and what shines.
pub fn lighthouse() -> (MeshData, MeshData) {
    let mut shaper = Shaper::new(4.0);
    let radius = |y: f32| 3.4 - 0.055 * y;
    for i in 0..5 {
        shaper.tint(if i % 2 == 0 {
            Vec3::splat(0.75)
        } else {
            Vec3::new(0.55, 0.07, 0.04)
        });
        let (low, high) = (i as f32 * 6.0, (i + 1) as f32 * 6.0);
        shaper.bar(
            Vec3::Y * low,
            Vec3::Y * high,
            (radius(low), radius(high)),
            16,
        );
    }
    shaper.tint(DARK * 2.0);
    shaper.bar(Vec3::Y * 30.0, Vec3::Y * 30.6, (2.9, 2.9), 16);
    shaper.bar(Vec3::Y * 33.8, Vec3::Y * 35.6, (2.1, 0.1), 16);
    let mut lamp = Shaper::new(1.0);
    lamp.tint(Vec3::new(1.0, 0.86, 0.5));
    lamp.bar(Vec3::Y * 30.6, Vec3::Y * 33.8, (1.5, 1.5), 12);
    (shaper.finish(), lamp.finish())
}

/// How high a wind turbine's hub is.
pub const HUB: f32 = 74.0;

/// A wind turbine's tower with its nacelle, and its three blades about the hub, turning about Z.
pub fn turbine() -> (MeshData, MeshData) {
    let white = Vec3::splat(0.78);
    let mut tower = Shaper::new(6.0);
    tower.tint(Vec3::new(0.85, 0.55, 0.05));
    tower.bar(Vec3::NEG_Y * 4.0, Vec3::Y * 7.0, (2.6, 2.6), 14);
    tower.tint(white);
    tower.bar(Vec3::Y * 7.0, Vec3::Y * (HUB - 1.0), (2.2, 1.3), 14);
    tower.beam(
        Vec3::new(0.0, HUB, 5.0),
        Vec3::new(0.0, HUB, -2.4),
        3.0,
        3.0,
        Vec3::Y,
        1,
    );
    let mut blades = Shaper::new(6.0);
    blades.tint(white);
    blades.bar(Vec3::Z * 0.2, Vec3::NEG_Z * 2.4, (1.5, 0.4), 12);
    for i in 0..3 {
        let a = std::f32::consts::TAU * i as f32 / 3.0;
        let way = Vec3::new(a.sin(), a.cos(), 0.0);
        let side = Vec3::new(a.cos(), -a.sin(), 0.0);
        let at = |along: f32, wide: f32, back: f32| {
            way * along + side * wide + Vec3::NEG_Z * (1.0 + back)
        };
        let inside = way * 20.0 + Vec3::Z * 4.0;
        for (near, far) in [((2.0, 1.5), (12.0, 1.9)), ((12.0, 1.9), (40.0, 0.35))] {
            let front = [
                at(near.0, -near.1, 0.0),
                at(near.0, near.1 * 0.6, 0.35),
                at(far.0, far.1 * 0.6, 0.2),
                at(far.0, -far.1, 0.0),
            ];
            blades.plate(&front, inside);
            blades.plate(
                &front.map(|p| p + Vec3::Z * 0.25),
                way * 20.0 - Vec3::Z * 9.0,
            );
        }
    }
    (tower.finish(), blades.finish())
}

/// A stretch of far coast, 1 long and 1 high, that haze will cover.
pub fn headland(seed: u32) -> MeshData {
    let mut dice = Dice::new(seed);
    let phases = [
        dice.between(0.0, 6.0),
        dice.between(0.0, 6.0),
        dice.between(0.0, 6.0),
    ];
    let mut shaper = Shaper::new(0.12);
    shaper.sheet(40, 4, |column, row| {
        let x = column as f32 / 40.0;
        let taper = (x * std::f32::consts::PI).sin().max(0.0).sqrt();
        let high = 0.55
            + 0.22 * (x * 9.0 + phases[0]).sin()
            + 0.14 * (x * 23.0 + phases[1]).sin()
            + 0.06 * (x * 51.0 + phases[2]).sin();
        let t = row as f32 / 4.0;
        let steep = [0.0, 0.62, 0.86, 1.0, 0.9][row as usize];
        let at = Vec3::new(0.5 - x, steep * high * taper - 0.02, -t * 0.35);
        let tint = if row < 2 {
            Vec3::new(0.34, 0.27, 0.20)
        } else {
            Vec3::new(0.14, 0.19, 0.08)
        };
        // Blue with distance.
        let tint = tint.lerp(HAZE * 0.75, 0.6);
        (at, Vec2::new(x * 4.0, t), tint)
    });
    shaper.finish()
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::piece::PIECES;

    #[test]
    fn every_piece_has_a_road_whose_deck_looks_up() {
        for piece in PIECES.iter() {
            let road = road(piece, piece.rails, 0);
            let first = piece.at(0.0);
            assert!(
                road.deck.normals[0].dot(vec3(first.up)) > 0.9,
                "{}",
                piece.id
            );
            assert_eq!(road.glow.is_some(), !piece.pads.is_empty());
            // The coarse one is smaller and keeps the ends.
            let coarse = super::road(piece, false, 3);
            assert!(coarse.deck.indices.len() <= road.deck.indices.len());
            assert_eq!(coarse.deck.positions[0], road.deck.positions[0]);
        }
    }
}
