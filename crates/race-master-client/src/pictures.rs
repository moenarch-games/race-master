//! Small pictures of the pieces for the editor's palette, drawn once from the kit's own models: a
//! piece that is added to the kit has its picture without further ado.

use render_engine::glam::{Vec2, Vec3};
use render_engine::material::TextureData;
use render_engine::mesh::MeshData;

/// Pixels of one picture.
pub const WIDTH: u32 = 160;
pub const HEIGHT: u32 = 108;
const COLUMNS: u32 = 8;
/// Every pixel is the mean of so many squared.
const FINER: u32 = 2;

/// All pictures in one image, row by row.
pub struct Sheet {
    pub size: (u32, u32),
    /// sRGB with straight alpha.
    pub pixels: Vec<u8>,
}

/// Where the picture of this number is in a sheet.
pub const fn place(index: u32) -> (u32, u32) {
    (index % COLUMNS * WIDTH, index / COLUMNS * HEIGHT)
}

/// The kit's colours in the one level of its texture that small pictures need.
pub struct Paint {
    side: (u32, u32),
    texels: Vec<Vec3>,
}

fn linear(value: u8) -> f32 {
    let c = f32::from(value) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn encoded(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round() as u8
}

impl Paint {
    /// From an uncompressed sRGB texture.
    pub fn new(texture: &TextureData) -> Self {
        let level = (texture.levels.len() - 1).min(2);
        let side = (texture.width >> level, texture.height >> level);
        let texels = texture.levels[level].as_chunks::<4>().0.iter();
        Self {
            side: (side.0.max(1), side.1.max(1)),
            texels: texels
                .map(|t| Vec3::new(linear(t[0]), linear(t[1]), linear(t[2])))
                .collect(),
        }
    }

    fn at(&self, uv: Vec2) -> Vec3 {
        let of = |share: f32, side: u32| {
            ((share.rem_euclid(1.0) * side as f32) as u32).min(side - 1) as usize
        };
        let (x, y) = (of(uv.x, self.side.0), of(uv.y, self.side.1));
        self.texels[y * self.side.0 as usize + x]
    }
}

pub struct Pictures {
    paint: Paint,
    rows: Vec<Vec<u8>>,
}

impl Pictures {
    pub fn new(paint: Paint) -> Self {
        Self {
            paint,
            rows: Vec::new(),
        }
    }

    /// Adds a picture of the meshes, seen from behind and above on the left: the way in is at the
    /// lower edge.
    pub fn add(&mut self, meshes: &[MeshData]) {
        self.rows.push(picture(meshes, &self.paint));
    }

    pub fn finish(self) -> Sheet {
        let count = self.rows.len() as u32;
        let size = (COLUMNS * WIDTH, count.div_ceil(COLUMNS).max(1) * HEIGHT);
        let mut pixels = vec![0; (size.0 * size.1 * 4) as usize];
        for (index, picture) in self.rows.iter().enumerate() {
            let (x, y) = place(index as u32);
            for (row, line) in picture.chunks((WIDTH * 4) as usize).enumerate() {
                let from = (((y + row as u32) * size.0 + x) * 4) as usize;
                pixels[from..from + line.len()].copy_from_slice(line);
            }
        }
        Sheet { size, pixels }
    }
}

fn picture(meshes: &[MeshData], paint: &Paint) -> Vec<u8> {
    let (wide, high) = ((WIDTH * FINER) as usize, (HEIGHT * FINER) as usize);
    // Looks ahead, a little to the right and well down.
    let ahead = Vec3::new(0.38, -0.62, -0.72).normalize();
    let right = ahead.cross(Vec3::Y).normalize();
    let up = right.cross(ahead);
    let flat = |p: Vec3| Vec3::new(p.dot(right), -p.dot(up), p.dot(ahead));
    let (mut low, mut high_) = (Vec3::MAX, Vec3::MIN);
    for &p in meshes.iter().flat_map(|mesh| &mesh.positions) {
        (low, high_) = (low.min(flat(p)), high_.max(flat(p)));
    }
    let room = Vec2::new(wide as f32, high as f32) * 0.92;
    let extent = (high_ - low).truncate().max(Vec2::splat(0.1));
    let scale = (room / extent).min_element();
    let middle = (low + high_).truncate() / 2.0;
    let shift = Vec2::new(wide as f32, high as f32) / 2.0 - middle * scale;
    let mut depth = vec![f32::MAX; wide * high];
    let mut color = vec![Vec3::ZERO; wide * high];
    let light = Vec3::new(-0.45, 0.80, 0.40).normalize();
    for mesh in meshes {
        for corner in mesh.indices.as_chunks::<3>().0 {
            let corner = corner.map(|i| i as usize);
            let p = corner.map(|i| flat(mesh.positions[i]));
            let s = p.map(|p| p.truncate() * scale + shift);
            let area = (s[1] - s[0]).perp_dot(s[2] - s[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let normal = corner.iter().map(|&i| mesh.normals[i]).sum::<Vec3>();
            // The kit is drawn from outside only.
            if normal.dot(ahead) > 0.0 {
                continue;
            }
            let shade = 0.42 + 0.78 * normal.normalize_or_zero().dot(light).max(0.0);
            let from = s[0].min(s[1]).min(s[2]).floor().max(Vec2::ZERO);
            let to = s[0].max(s[1]).max(s[2]).ceil();
            let to = to.min(Vec2::new(wide as f32, high as f32));
            for y in from.y as usize..to.y.max(0.0) as usize {
                for x in from.x as usize..to.x.max(0.0) as usize {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let share = |a: usize, b: usize| (s[a] - at).perp_dot(s[b] - at) / area;
                    let w = Vec3::new(share(1, 2), share(2, 0), share(0, 1));
                    if w.min_element() < 0.0 {
                        continue;
                    }
                    let far = w.dot(Vec3::new(p[0].z, p[1].z, p[2].z));
                    let pixel = y * wide + x;
                    if far >= depth[pixel] {
                        continue;
                    }
                    depth[pixel] = far;
                    let uv = [0, 1, 2]
                        .map(|k| mesh.uvs.get(corner[k]).copied().unwrap_or_default() * w[k]);
                    let tint = [0, 1, 2].map(|k| {
                        let tint = mesh.colors.get(corner[k]);
                        tint.map_or(Vec3::ONE, |c| c.truncate()) * w[k]
                    });
                    let base = paint.at(uv[0] + uv[1] + uv[2]) * (tint[0] + tint[1] + tint[2]);
                    color[pixel] = base * shade * 1.5;
                }
            }
        }
    }
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    let finer = FINER as usize;
    for y in 0..HEIGHT as usize {
        for x in 0..WIDTH as usize {
            let all = (0..finer * finer)
                .map(|i| (y * finer + i / finer) * wide + x * finer + i % finer)
                .filter(|&i| depth[i] < f32::MAX);
            let (sum, count) = all.fold((Vec3::ZERO, 0.0), |(sum, n), i| (sum + color[i], n + 1.0));
            let mean = sum / f32::max(count, 1.0);
            let alpha = count / (finer * finer) as f32;
            pixels.extend(mean.to_array().map(encoded));
            pixels.push((alpha * 255.0).round() as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_engine::wgpu::TextureFormat;

    #[test]
    fn a_picture_shows_the_model_in_its_colour() {
        let paint = Paint::new(&TextureData {
            width: 1,
            height: 1,
            format: TextureFormat::Rgba8UnormSrgb,
            levels: vec![vec![255, 0, 0, 255]],
            sampler: render_engine::material::Sampler::default(),
        });
        let mesh = MeshData {
            positions: vec![
                Vec3::new(-7.0, 0.0, 0.0),
                Vec3::new(7.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, -32.0),
            ],
            normals: vec![Vec3::Y; 3],
            indices: vec![0, 1, 2],
            ..MeshData::default()
        };
        let mut pictures = Pictures::new(paint);
        for _ in 0..9 {
            pictures.add(std::slice::from_ref(&mesh));
        }
        let sheet = pictures.finish();
        assert_eq!(sheet.size, (COLUMNS * WIDTH, 2 * HEIGHT));
        let (x, y) = place(8);
        let at = ((y + HEIGHT / 2) * sheet.size.0 + x + WIDTH / 2) as usize * 4;
        let [r, g, _, a] = sheet.pixels[at..at + 4] else {
            unreachable!()
        };
        assert!(r > 150 && g == 0 && a == 255);
        // The corner is empty.
        assert_eq!(sheet.pixels[3], 0);
    }
}
