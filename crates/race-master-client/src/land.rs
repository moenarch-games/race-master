//! Where a track lies: the sky, the land all around and the ground, and the light they give the car
//! and the road.
//!
//! A biome is one glTF file of the biome kit. Its land, its sky and what stands beside the road were
//! rendered ahead of time, light and shadow in their pictures, and are drawn as they are; only the
//! ground near the track takes the live light, for the shadows of the road and the car. The sun and
//! the surroundings that light everything live are the ones it was baked with.

use crate::kit::{Model, Part};
use crate::rocks::{self, Quarry};
use race_master_sim::biome::Biome;
use render_engine::glam::{Mat4, Vec2, Vec3, Vec4};
use render_engine::impostor::{ImpostorLayout, OctahedralImpostor};
use render_engine::material::{
    AlphaMode, DepthBias, HexTiling, Sampler, Sampling, StandardMaterial, Stochastic, TextureData,
};
use render_engine::mesh::MeshData;
use render_engine::scene::{Cubemap, EnvironmentMap};
use render_engine::wgpu;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, TextureId, World,
};
use render_engine_kits::lod::LodChain;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// What the live things stand in.
#[derive(Clone)]
pub struct Light {
    /// The way sunlight goes, and what it brings: lux, by colour.
    pub sun: Vec3,
    pub sunlight: Vec3,
    pub around: EnvironmentMap,
    /// Light without a side, cd/m²: what the road's other parts throw into a loop or under a bridge.
    pub fill: Vec3,
}

/// How bright the picture of a scene of 1 cd/m² is at the exposure value of the game's camera.
pub fn exposure(ev100: f32) -> f32 {
    (-ev100).exp2() / 1.2
}

/// Something that stands beside the road.
pub struct Stone {
    pub model: Rc<Model>,
    pub radius: f32,
    pub high: f32,
    /// Half its length along x and its width along z.
    pub half: Vec2,
    pub material: MaterialId,
    /// Whether it may be turned: one with the light in its picture may not.
    pub turns: bool,
}

/// A biome that is in the world.
pub struct Land {
    pub light: Light,
    /// Its rocks.
    pub stones: Vec<Stone>,
    /// What people put up beside a track.
    pub side: Vec<Stone>,
    /// Flat pictures of plants, from every side.
    pub plants: Vec<Stone>,
    /// It stands in the sea.
    pub water: bool,
    sky: (InstanceId, Instance),
    /// The land, its rim and the ground, which grow with the track.
    around: Vec<(InstanceId, Instance)>,
    /// The radius of the level ground.
    flat: f32,
    meshes: Vec<MeshId>,
    textures: Vec<TextureId>,
    materials: Vec<MaterialId>,
}

/// How much of the light on open ground reaches every corner.
const FILL: f32 = 0.12;
/// The sky's radius: beyond all land.
const DOME: f32 = 60_000.0;
/// How far the land lies above the live ground, so that the two do not fight for the same place.
const OVER: f32 = 0.2;

impl Land {
    /// Puts the land about the middle of a track that reaches so far, larger where the track would
    /// leave its level ground.
    pub fn settle(&mut self, world: &mut World, middle: Vec2, reach: f32) {
        let grown = ((reach + 60.0) / (self.flat * 0.72)).max(1.0);
        let place = Mat4::from_translation(Vec3::new(middle.x, 0.0, middle.y))
            * Mat4::from_scale(Vec3::splat(grown));
        for (id, base) in &self.around {
            let mut placed = *base;
            placed.world_from_local = place * base.world_from_local;
            world.set_instance(*id, placed);
        }
    }

    /// Keeps the sky about the eye.
    pub fn follow(&mut self, world: &mut World, eye: Vec3) {
        let (id, base) = &mut self.sky;
        base.world_from_local = Mat4::from_translation(eye) * Mat4::from_scale(Vec3::splat(DOME));
        world.set_instance(*id, *base);
    }

    /// Takes everything of it out of the world. Nothing may be drawn with its stones any more.
    pub fn leave(self, world: &mut World) {
        for (id, _) in self.around.into_iter().chain([self.sky]) {
            world.remove_instance(id);
        }
        for mesh in self.meshes {
            world.remove_mesh(mesh);
        }
        for material in self.materials {
            world.remove_material(material);
        }
        for texture in self.textures {
            world.remove_texture(texture);
        }
    }
}

/// A biome's file as it arrives: nothing yet, what it holds, or why it does not come.
pub type Arriving = Rc<RefCell<Option<Result<Vec<u8>, String>>>>;

/// Asks for a biome's file.
#[cfg(target_arch = "wasm32")]
fn ask(biome: Biome) -> Arriving {
    let arriving = Arriving::default();
    let to = Rc::clone(&arriving);
    wasm_bindgen_futures::spawn_local(async move {
        let file = crate::web::biome(biome.id()).await;
        *to.borrow_mut() = Some(file);
    });
    arriving
}

/// Reads a biome's file beside the program, or where `scripts/fetch-biomes.sh` puts it.
#[cfg(not(target_arch = "wasm32"))]
fn ask(biome: Biome) -> Arriving {
    const FETCHED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/biomes");
    let name = format!("{}.glb", biome.id());
    let beside = std::env::current_exe().ok();
    let beside = beside.map(|program| program.with_file_name("biomes").join(&name));
    let mut places = beside.into_iter().chain([Path::new(FETCHED).join(&name)]);
    let file = places.find_map(|path| std::fs::read(path).ok());
    let file = file.ok_or_else(|| "run scripts/fetch-biomes.sh".to_owned());
    Rc::new(RefCell::new(Some(file)))
}

/// The way to another biome: its file, then its pictures one after the other.
pub struct Way {
    pub to: Biome,
    arriving: Arriving,
    opening: Option<Opening>,
    /// The land, once it is there and waits for its rocks and for what stands beside a track.
    land: Option<Land>,
    kits: Vec<Arriving>,
    quarry: Option<Quarry>,
}

impl Way {
    pub fn new(to: Biome) -> Self {
        Self {
            to,
            arriving: ask(to),
            opening: None,
            land: None,
            kits: vec![
                rocks::ask("trackside"),
                rocks::ask(&format!("rocks-{}", to.id())),
            ],
            quarry: None,
        }
    }

    /// Goes on for one step; the land at the end of it. `shape` is as [`Opening::work`] has it.
    ///
    /// # Errors
    ///
    /// If the file does not come, or is not one of the kit's.
    pub fn step(&mut self, world: &mut World, shape: &LodChain) -> Result<Option<Land>, String> {
        if self.land.is_some() {
            return self.furnish(world);
        }
        if let Some(opening) = &mut self.opening {
            self.land = opening.work(world, shape)?;
            if self.land.is_some() {
                self.opening = None;
            }
            return Ok(None);
        }
        if let Some(file) = self.arriving.take() {
            self.opening = Some(Opening::new(&file?)?);
        }
        Ok(None)
    }

    /// Brings the rocks into the land that is there, one at a time.
    fn furnish(&mut self, world: &mut World) -> Result<Option<Land>, String> {
        let Some(quarry) = &mut self.quarry else {
            if let Some(file) = self.kits.last().and_then(|kit| kit.take()) {
                self.quarry = Some(Quarry::new(&file?)?);
            }
            return Ok(None);
        };
        let Some(rocks) = quarry.work(world)? else {
            return Ok(None);
        };
        if let Some(land) = &mut self.land {
            if self.kits.len() == 2 {
                land.stones = rocks.stones;
            } else {
                land.side = rocks.stones;
            }
            land.meshes.extend(rocks.meshes);
            land.textures.extend(rocks.textures);
            land.materials.extend(rocks.materials);
        }
        self.quarry = None;
        self.kits.pop();
        Ok(self.land.take_if(|_| self.kits.is_empty()))
    }

    /// Goes no farther.
    pub fn leave(self, world: &mut World) {
        if let Some(quarry) = self.quarry {
            quarry.leave(world);
        }
        if let Some(land) = self.land {
            land.leave(world);
        }
        let Some(opening) = self.opening else { return };
        let plants = opening.plants.into_iter().flatten();
        for texture in opening.textures.into_iter().chain(plants) {
            world.remove_texture(texture);
        }
    }
}

/// A file of the kit on its way into the world, a picture at a time.
struct Opening {
    json: Value,
    bin: Vec<u8>,
    textures: Vec<TextureId>,
    /// What the plants look like, and where they are how deep.
    plants: Vec<[TextureId; 2]>,
}

impl Opening {
    /// # Errors
    ///
    /// If `file` is not a binary glTF.
    fn new(file: &[u8]) -> Result<Self, String> {
        let word = |at: usize| {
            let bytes = file.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
        };
        let parts = || {
            if word(0)? != 0x4654_6C67 {
                return None;
            }
            let text = word(12)?;
            let json = file.get(20..20 + text)?;
            let long = word(20 + text)?;
            Some((json, file.get(28 + text..28 + text + long)?))
        };
        let (json, bin) = parts().ok_or("the land is not a glTF file")?;
        Ok(Self {
            json: serde_json::from_slice(json).map_err(|error| format!("the land: {error}"))?,
            bin: bin.to_vec(),
            textures: Vec::new(),
            plants: Vec::new(),
        })
    }

    /// Goes on for one step: a picture, and at last everything else. `shape` is the chain of
    /// levels that the stones take after.
    ///
    /// # Errors
    ///
    /// If the file is not one of the kit's.
    fn work(&mut self, world: &mut World, shape: &LodChain) -> Result<Option<Land>, String> {
        let done = self.textures.len();
        if done < self.json["textures"].as_array().map_or(0, Vec::len) {
            let texture = self
                .picture(done)
                .ok_or_else(|| format!("the land's picture {done} is damaged"))?;
            self.textures.push(world.add_texture(&texture));
            return Ok(None);
        }
        let next = self.plants.len();
        if let Some((name, plant)) = self.plant(next) {
            let pictures = self.flat(plant);
            let pictures = pictures.ok_or_else(|| format!("the {name} is damaged"))?;
            let pictures = pictures.map(|picture| world.add_texture(&picture));
            self.plants.push(pictures);
            return Ok(None);
        }
        let land = self.finish(world, shape);
        land.map(Some)
            .ok_or_else(|| "the land is not complete".to_owned())
    }

    /// A plant by its number, and what is said of it.
    fn plant(&self, index: usize) -> Option<(&String, &Value)> {
        let plants = self.json["scenes"][0]["extras"]["plants"].as_object()?;
        plants.iter().nth(index)
    }

    /// The picture with its coverage, and the depth, which the engine reads beside a normal.
    fn flat(&self, plant: &Value) -> Option<[TextureData; 2]> {
        let mut color = self.decoded(whole(&plant["color"])?)?;
        let mask = self.decoded(whole(&plant["mask"])?)?;
        let mut depth = mask.clone();
        for ((color, depth), mask) in color
            .pixels_mut()
            .zip(depth.pixels_mut())
            .zip(mask.pixels())
        {
            color.0[3] = mask.0[0];
            depth.0 = [128, 255, 128, mask.0[1]];
        }
        let texture = |image: image::RgbaImage, format| TextureData {
            width: image.width(),
            height: image.height(),
            format,
            // Smaller ones would mix a view with the next.
            levels: {
                let wide = image.width() as usize;
                let mut levels = levels(image.into_raw(), wide);
                levels.truncate(5);
                levels
            },
            sampler: Sampler {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                ..Sampler::default()
            },
        };
        Some([
            texture(color, wgpu::TextureFormat::Rgba8UnormSrgb),
            texture(depth, wgpu::TextureFormat::Rgba8Unorm),
        ])
    }

    fn decoded(&self, image: usize) -> Option<image::RgbaImage> {
        let bytes = self.view(whole(&self.json["images"][image]["bufferView"])?)?;
        let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg);
        Some(decoded.ok()?.into_rgba8())
    }

    fn view(&self, index: usize) -> Option<&[u8]> {
        let view = &self.json["bufferViews"][index];
        let from = whole(&view["byteOffset"]).unwrap_or(0);
        self.bin.get(from..from + whole(&view["byteLength"])?)
    }

    fn picture(&self, index: usize) -> Option<TextureData> {
        let texture = &self.json["textures"][index];
        let decoded = self.decoded(whole(&texture["source"])?)?;
        let (width, height) = (decoded.width(), decoded.height());
        let normals = self.json["materials"]
            .as_array()?
            .iter()
            .any(|material| whole(&material["normalTexture"]["index"]) == Some(index));
        let clamped =
            whole(&self.json["samplers"][whole(&texture["sampler"])?]["wrapT"]) == Some(33_071);
        let format = if normals {
            wgpu::TextureFormat::Rgba8Unorm
        } else {
            wgpu::TextureFormat::Rgba8UnormSrgb
        };
        Some(TextureData {
            width,
            height,
            format,
            levels: levels(decoded.into_raw(), width as usize),
            sampler: Sampler {
                address_mode_v: if clamped {
                    wgpu::AddressMode::ClampToEdge
                } else {
                    wgpu::AddressMode::Repeat
                },
                anisotropy_clamp: Some(8),
                ..Sampler::default()
            },
        })
    }

    /// The numbers of an accessor, as they are or as shares of a byte.
    fn numbers(&self, accessor: &Value) -> Option<Vec<f32>> {
        let accessor = &self.json["accessors"][whole(accessor)?];
        let bytes = self.view(whole(&accessor["bufferView"])?)?;
        Some(match whole(&accessor["componentType"])? {
            5126 => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect(),
            5121 => bytes.iter().map(|&b| f32::from(b) / 255.0).collect(),
            _ => return None,
        })
    }

    fn mesh(&self, index: usize) -> Option<(MeshData, usize)> {
        let primitive = &self.json["meshes"][index]["primitives"][0];
        let attributes = &primitive["attributes"];
        let positions: Vec<Vec3> = self
            .numbers(&attributes["POSITION"])?
            .as_chunks::<3>()
            .0
            .iter()
            .copied()
            .map(Vec3::from_array)
            .collect();
        let uvs = self.numbers(&attributes["TEXCOORD_0"])?;
        let colors = if attributes["COLOR_0"].is_null() {
            Vec::new()
        } else {
            let colors = self.numbers(&attributes["COLOR_0"])?;
            colors
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(Vec4::from_array)
                .collect()
        };
        let indices = &self.json["accessors"][whole(&primitive["indices"])?];
        let bytes = self.view(whole(&indices["bufferView"])?)?;
        let indices = if whole(&indices["componentType"])? == 5123 {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                .collect()
        } else {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect()
        };
        let mesh = MeshData {
            // The pictures hold the light already, and the live ground is level.
            normals: vec![Vec3::Y; positions.len()],
            tangents: vec![Vec4::new(1.0, 0.0, 0.0, 1.0); positions.len()],
            uvs: uvs
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(Vec2::from_array)
                .collect(),
            colors,
            positions,
            indices,
            ..MeshData::default()
        };
        Some((mesh, whole(&primitive["material"])?))
    }

    fn finish(&mut self, world: &mut World, shape: &LodChain) -> Option<Land> {
        let extras = self.json["scenes"][0]["extras"].clone();
        let mut textures = std::mem::take(&mut self.textures);
        let mut materials = BTreeMap::new();
        for (i, material) in self.json["materials"].as_array()?.iter().enumerate() {
            let name = material["name"].as_str()?;
            let texture = |of: &Value| textures.get(whole(&of["index"])?).copied();
            let color = texture(&material["pbrMetallicRoughness"]["baseColorTexture"])?;
            let most = |of: &str| real(&extras[of]);
            let fades = matches!(name, "seam" | "haze");
            let made = match name {
                "ground" => StandardMaterial {
                    base_color: Vec3::splat(most("ground_most")? / real(&extras["tile_mean"])?)
                        .extend(1.0),
                    base_color_texture: Some(color),
                    normal_map_texture: texture(&material["normalTexture"]),
                    perceptual_roughness: 0.95,
                    reflectance: 0.3,
                    sampling: Some(Sampling {
                        stochastic: Stochastic::Hex(HexTiling::default()),
                        ..Sampling::default()
                    }),
                    ..StandardMaterial::default()
                },
                _ => StandardMaterial {
                    base_color: Vec3::splat(match name {
                        "sky" | "haze" => real(&extras["sky"]["most"])?,
                        "near" => most("near_most")?,
                        _ => most("land_most")?,
                    })
                    .extend(1.0),
                    base_color_texture: Some(color),
                    unlit: true,
                    alpha_mode: if fades {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    depth_bias: if fades {
                        DepthBias::DECAL
                    } else {
                        DepthBias::NONE
                    },
                    ..StandardMaterial::default()
                },
            };
            materials.insert(i, (name.to_owned(), world.add_material(&made)));
        }
        let mut meshes = Vec::new();
        let mut around = Vec::new();
        let mut sky = None;
        let mut stones: BTreeMap<String, Vec<(MeshId, Vec3)>> = BTreeMap::new();
        for node in self.json["nodes"].as_array()? {
            let name = node["name"].as_str()?;
            let (data, material) = self.mesh(whole(&node["mesh"])?)?;
            let high = data
                .positions
                .iter()
                .fold(Vec3::ZERO, |high, p| high.max(*p));
            let mesh = world.add_mesh(&data);
            meshes.push(mesh);
            let material = materials.get(&material)?.1;
            let instance = |lift: f32| Instance {
                mesh,
                material,
                world_from_local: Mat4::from_translation(Vec3::Y * lift),
                skin: None,
                shadow: ShadowCasting::NONE,
                appearance: Appearance::DEFAULT,
                previous_world_from_local: None,
            };
            if let Some(stone) = name.strip_prefix("near.") {
                let stone = stone.strip_suffix(".far").unwrap_or(stone);
                stones
                    .entry(stone.to_owned())
                    .or_default()
                    .push((mesh, high));
            } else if name == "sky" {
                let base = instance(0.0);
                sky = Some((world.add_instance(base), base));
            } else {
                let base = instance(if name == "ground" { 0.0 } else { OVER });
                around.push((world.add_instance(base), base));
            }
        }
        let stones = stones.into_iter().map(|(name, levels)| {
            let of = &extras["near"][&name];
            let (radius, height) = (real(&of["radius"])?, real(&of["height"])?);
            let mut chain = shape.clone();
            chain.center = Vec3::Y * height / 2.0;
            chain.radius = radius.hypot(height / 2.0);
            chain.max_distance = None;
            chain.levels.truncate(levels.len());
            for (level, least) in chain.levels.iter_mut().zip([0.16, 0.0]) {
                level.min_screen_size = least;
            }
            let part = Part {
                name: name.clone(),
                meshes: levels.iter().map(|level| level.0).collect(),
            };
            let model = Rc::new(Model {
                parts: vec![part],
                chain,
            });
            Some((model, radius))
        });
        let stones: Vec<_> = stones.collect::<Option<_>>()?;
        let named = |wanted: &str| {
            let mut all = materials.values();
            all.find(|(name, _)| name == wanted).map(|(_, id)| *id)
        };
        let rock = named("near").or_else(|| named("sky"))?;
        let stones = stones.into_iter().map(|(model, radius)| Stone {
            high: model.chain.center.y * 2.0,
            half: Vec2::splat(radius),
            model,
            radius,
            material: rock,
            turns: false,
        });
        let stones = stones.collect();
        let mut all: Vec<_> = materials.into_values().map(|(_, id)| id).collect();
        let mut plants = Vec::new();
        for (i, pictures) in std::mem::take(&mut self.plants).into_iter().enumerate() {
            textures.extend(pictures);
            let (name, of) = self.plant(i)?;
            let (center, radius) = (triple(&of["centre"])?, real(&of["radius"])?);
            let frames = u32::try_from(whole(&of["frames"])?).ok()?;
            let views = ImpostorLayout::HemiOctahedral;
            let views = OctahedralImpostor::new(views, frames, center, radius);
            let material = world.add_material(&StandardMaterial {
                base_color: Vec3::splat(real(&of["most"])?).extend(1.0),
                base_color_texture: Some(pictures[0]),
                normal_map_texture: Some(pictures[1]),
                unlit: true,
                alpha_mode: AlphaMode::AlphaToCoverage,
                impostor: Some(views),
                ..StandardMaterial::default()
            });
            all.push(material);
            let mesh = world.add_mesh(&views.card());
            meshes.push(mesh);
            let mut chain = shape.clone();
            (chain.center, chain.radius) = (center, radius);
            chain.max_distance = None;
            chain.levels.truncate(1);
            chain.levels[0].min_screen_size = 0.0;
            let part = Part {
                name: name.clone(),
                meshes: vec![mesh],
            };
            plants.push(Stone {
                model: Rc::new(Model {
                    parts: vec![part],
                    chain,
                }),
                radius: radius * 0.6,
                high: center.y + radius,
                half: Vec2::splat(radius * 0.6),
                material,
                turns: false,
            });
        }
        let sun = &extras["sun"];
        let bright = exposure(crate::game::EV100);
        let (to, light) = (triple(&sun["to"])?, triple(&sun["light"])?);
        // What a level white square metre in the sun sends back.
        let level = (light * to.y + triple(&extras["level_sky"])?) / std::f32::consts::PI;
        Some(Land {
            light: Light {
                sun: -to.normalize(),
                sunlight: light / bright,
                around: self.cubes(&extras["environment"], 1.0 / bright)?,
                fill: level * FILL / bright,
            },
            water: extras["water"] == true,
            stones,
            side: Vec::new(),
            plants,
            sky: sky?,
            around,
            flat: real(&extras["flat"]).unwrap_or(900.0),
            meshes,
            textures,
            materials: all,
        })
    }

    /// What the car and the road mirror: the cubes of RGB9E5 texels, one after the other.
    fn cubes(&self, of: &Value, intensity: f32) -> Option<EnvironmentMap> {
        let mut rest = self.view(whole(&of["view"])?)?;
        let mut cube = |size: usize, count: usize| {
            let levels = (0..count).map(|level| {
                let (level, after) = rest.split_at_checked((size >> level).pow(2) * 6 * 4)?;
                rest = after;
                Some(level.to_vec())
            });
            Some(Arc::new(Cubemap {
                size: u32::try_from(size).ok()?,
                format: wgpu::TextureFormat::Rgb9e5Ufloat,
                levels: levels.collect::<Option<_>>()?,
            }))
        };
        Some(EnvironmentMap {
            diffuse: cube(whole(&of["diffuse"])?, 1)?,
            specular: cube(whole(&of["specular"])?, whole(&of["levels"])?)?,
            intensity,
        })
    }
}

fn whole(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

#[allow(clippy::cast_possible_truncation)]
fn real(value: &Value) -> Option<f32> {
    value.as_f64().map(|value| value as f32)
}

fn triple(value: &Value) -> Option<Vec3> {
    Some(Vec3::new(
        real(&value[0])?,
        real(&value[1])?,
        real(&value[2])?,
    ))
}

/// The picture and its smaller levels, each the mean of four texels.
pub fn levels(texels: Vec<u8>, width: usize) -> Vec<Vec<u8>> {
    let height = texels.len() / 4 / width;
    let (mut wide, mut high) = (width, height);
    let mut levels = vec![texels];
    while wide > 1 || high > 1 {
        let above = levels.last().expect("a level");
        let (w, h) = ((wide / 2).max(1), (high / 2).max(1));
        let (dx, dy) = (usize::from(wide > 1) * 4, usize::from(high > 1) * wide * 4);
        let mut level = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = y * (high / h) * wide * 4;
            for x in 0..w {
                let at = row + x * (wide / w) * 4;
                for c in at..at + 4 {
                    let sum = [c, c + dx, c + dy, c + dx + dy]
                        .iter()
                        .map(|&i| u16::from(above[i]))
                        .sum::<u16>();
                    level.push(((sum + 2) / 4) as u8);
                }
            }
        }
        levels.push(level);
        (wide, high) = (w, h);
    }
    levels
}
