//! Generated textures: road, rails, a grain and the sea, tiling, with normal maps and mip levels.

use noise_kernels::{Permutation, simplex4};
use render_engine::glam::Vec3;
use render_engine::material::{Sampler, TextureData};
use render_engine::wgpu;

/// A colour texture and the normal map that goes with it.
pub struct Surface {
    pub color: TextureData,
    pub normal: TextureData,
}

/// Layers of noise that repeat over the unit square.
struct Tiling {
    lattice: Permutation,
}

impl Tiling {
    fn new(seed: u64) -> Self {
        Self {
            lattice: Permutation::from_seed(seed),
        }
    }

    /// Noise about −1..1 with roughly `x` and `y` features a side.
    fn at(&self, u: f64, v: f64, x: f64, y: f64) -> f64 {
        let tau = std::f64::consts::TAU;
        let (a, b) = ((u * tau).sin_cos(), (v * tau).sin_cos());
        let (rx, ry) = (x / tau, y / tau);
        simplex4(
            &self.lattice,
            a.0 * rx,
            a.1 * rx,
            b.0 * ry + 17.0,
            b.1 * ry + 31.0,
        )
    }

    fn layered(&self, u: f64, v: f64, features: f64, octaves: u32) -> f64 {
        let mut sum = 0.0;
        let (mut weight, mut scale) = (0.5, features);
        for _ in 0..octaves {
            sum += weight * self.at(u, v, scale, scale);
            weight *= 0.55;
            scale *= 2.1;
        }
        sum
    }
}

/// Builds a `size`² surface from `texel(u, v) -> (linear colour, height in texels)`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn surface(size: usize, texel: impl Fn(f64, f64) -> (Vec3, f32)) -> Surface {
    let texels: Vec<(Vec3, f32)> = (0..size * size)
        .map(|i| {
            let at = |n: usize| (n as f64 + 0.5) / size as f64;
            texel(at(i % size), at(i / size))
        })
        .collect();
    let height = |x: usize, y: usize| texels[(y % size) * size + x % size].1;
    let normals: Vec<Vec3> = (0..size * size)
        .map(|i| {
            let (x, y) = (i % size + size, i / size + size);
            Vec3::new(
                height(x - 1, y) - height(x + 1, y),
                height(x, y - 1) - height(x, y + 1),
                2.0,
            )
            .normalize()
        })
        .collect();
    let srgb = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let encoded = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    };
    let data = |values: Vec<Vec3>, format, encode: &dyn Fn(Vec3) -> [u8; 4]| {
        let mut levels = Vec::new();
        let (mut level, mut side) = (values, size);
        loop {
            levels.push(level.iter().flat_map(|&v| encode(v)).collect());
            if side == 1 {
                break;
            }
            let half = side / 2;
            level = (0..half * half)
                .map(|i| {
                    let (x, y) = (i % half * 2, i / half * 2);
                    let row = y * side + x;
                    (level[row] + level[row + 1] + level[row + side] + level[row + side + 1]) / 4.0
                })
                .collect();
            side = half;
        }
        TextureData {
            width: size as u32,
            height: size as u32,
            format,
            levels,
            sampler: Sampler::default(),
        }
    };
    let signed = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
    Surface {
        color: data(
            texels.iter().map(|t| t.0).collect(),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &|c| [srgb(c.x), srgb(c.y), srgb(c.z), 255],
        ),
        normal: data(normals, wgpu::TextureFormat::Rgba8Unorm, &|n| {
            let n = n.normalize_or(Vec3::Z);
            [signed(n.x), signed(n.y), signed(n.z), 255]
        }),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// Metres of road that one repeat of its texture covers; across, it is the whole width.
pub const ROAD_REPEAT: f32 = 16.0;

fn blend(a: Vec3, b: Vec3, share: f64) -> Vec3 {
    a.lerp(b, narrow(share.clamp(0.0, 1.0)))
}

/// 1 within `half` of `at`, falling to 0 within `soft` beyond.
fn band(x: f64, at: f64, half: f64, soft: f64) -> f64 {
    (1.0 - ((x - at).abs() - half) / soft).clamp(0.0, 1.0)
}

/// Hard road: dark slabs with joints every four metres, a bright line along both edges, dashes in
/// the middle and arrows that point the way. U runs across the road, V along it.
pub fn tarmac() -> Surface {
    let noise = Tiling::new(11);
    surface(512, |u, v| {
        let grain = noise.layered(u, v, 60.0, 2);
        let blotch = noise.layered(u, v, 5.0, 2);
        let dark = narrow(0.115 + 0.03 * grain + 0.03 * blotch);
        let mut color = Vec3::new(dark * 0.92, dark, dark * 1.16);
        // Where cars drive, the slabs are polished darker.
        let lane = band(u, 0.33, 0.05, 0.08).max(band(u, 0.67, 0.05, 0.08));
        color *= narrow(1.0 - 0.22 * lane);
        let joint = band((v * 4.0).fract(), 0.0, 0.004, 0.008).max(band(
            (v * 4.0).fract(),
            1.0,
            0.004,
            0.008,
        ));
        color = blend(color, Vec3::splat(0.05), joint);
        let worn = 0.86 + 0.2 * grain;
        let edge = band(u, 0.022, 0.012, 0.003).max(band(u, 0.978, 0.012, 0.003));
        color = blend(color, Vec3::new(0.95, 0.42, 0.07), edge * worn);
        let inner = band(u, 0.048, 0.004, 0.003).max(band(u, 0.952, 0.004, 0.003));
        color = blend(color, Vec3::splat(0.75), inner * worn);
        let dash = band(u, 0.5, 0.006, 0.003) * band((v * 2.0).fract(), 0.3, 0.17, 0.01);
        color = blend(color, Vec3::splat(0.72), dash * worn);
        (color, narrow(0.7 * grain - 1.6 * joint))
    })
}

/// Loose road: ochre earth with ruts and pebbles, between the same bright edges.
pub fn dirt() -> Surface {
    let noise = Tiling::new(23);
    surface(512, |u, v| {
        let bend = 0.012 * noise.at(u, v, 2.0, 3.0);
        let rut = band(u + bend, 0.33, 0.035, 0.05).max(band(u + bend, 0.67, 0.035, 0.05));
        let clods = noise.layered(u, v, 26.0, 3);
        let pebbles = (noise.at(u, v + 0.3, 90.0, 90.0) - 0.4).max(0.0);
        let blotch = noise.layered(u, v, 4.0, 2);
        let shade = narrow(0.92 + 0.36 * clods + 0.25 * blotch - 0.28 * rut + 0.6 * pebbles);
        let mut color = Vec3::new(0.40, 0.215, 0.095) * shade.max(0.25);
        let edge = band(u, 0.022, 0.012, 0.004).max(band(u, 0.978, 0.012, 0.004));
        color = blend(
            color,
            Vec3::new(0.95, 0.42, 0.07),
            edge * (0.7 + 0.5 * clods),
        );
        (color, narrow(2.4 * clods - 2.0 * rut + 3.0 * pebbles))
    })
}

/// The panels of rails and of what stands on the road: slanted bars, white and orange.
pub fn rail() -> Surface {
    surface(128, |u, v| {
        let bar = ((u + v) * 2.0).fract();
        let light = band(bar, 0.25, 0.24, 0.02);
        let color = blend(Vec3::new(0.85, 0.26, 0.03), Vec3::splat(0.82), light);
        (color, 0.0)
    })
}

/// A fine grain that vertex colours tint: concrete, rock, sand.
pub fn grain() -> Surface {
    let noise = Tiling::new(37);
    surface(256, |u, v| {
        let blotch = noise.layered(u, v, 5.0, 3);
        let grain = noise.layered(u + 0.37, v, 36.0, 3);
        let shade = narrow(0.80 + 0.18 * blotch + 0.14 * grain);
        (Vec3::splat(shade), narrow(1.8 * blotch + 1.5 * grain))
    })
}

/// Small waves, for the sea's glitter.
pub fn ripples() -> Surface {
    let noise = Tiling::new(5);
    surface(256, |u, v| {
        let long = noise.at(u, v, 5.0, 11.0);
        let short = noise.layered(u + 0.5, v, 16.0, 3);
        (Vec3::ONE, narrow(5.0 * long + 4.0 * short))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_have_all_their_levels_and_tile() {
        let grain = grain();
        let levels = &grain.color.levels;
        assert_eq!(levels.len(), 9);
        assert_eq!(levels[8].len(), 4);
        // Across the seam the red channel changes no more than within the texture.
        let red = |x: usize, y: usize| i32::from(levels[0][(y * 256 + x) * 4]);
        let step = |x: usize| {
            (0..256)
                .map(|y| (red(x, y) - red((x + 1) % 256, y)).abs())
                .sum()
        };
        let inside: i32 = (0..255).map(step).max().unwrap_or(0);
        let seam: i32 = step(255);
        assert!(seam <= inside, "{seam} {inside}");
    }
}
