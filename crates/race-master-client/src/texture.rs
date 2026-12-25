//! The sea's generated texture: it tiles, with a normal map and mip levels.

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
        let ripples = ripples();
        let levels = &ripples.normal.levels;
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
