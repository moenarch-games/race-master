//! The game's own kits on their way into the world: the rocks of a land, `rocks-sea`, `rocks-canyon`
//! and `rocks-snow` (`kits/rocks.md`), and `trackside`, what stands beside a track (`kits/trackside.md`).
//! They take the live light, so each piece may be turned and scaled as one likes.

use crate::kit::{Model, Part, Tar, picture, unpack};
use crate::land::{Arriving, Stone};
use render_engine::glam::{Vec2, Vec4};
use render_engine::material::{DetailNormal, Sampler, TextureData};
use render_engine::wgpu::TextureFormat;
use render_engine::world::{CoarserLevel, MaterialId, MeshId, TextureId, World};
use render_engine_kits::texture::Encoding;
use render_engine_kits::{Kit as Files, Loader};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
use std::rc::Rc;

/// A land's rocks in the world, and what to take out of it with them.
#[derive(Default)]
pub struct Rocks {
    pub stones: Vec<Stone>,
    pub meshes: Vec<MeshId>,
    pub textures: Vec<TextureId>,
    pub materials: Vec<MaterialId>,
}

/// How many metres of rock the relief of stone covers.
const GRAIN: f32 = 3.5;

/// A kit of rocks on its way into the world, a rock at a time.
pub struct Quarry {
    kit: Files<Tar>,
    /// Those still to come.
    names: Vec<String>,
    loader: Loader,
    made: Rocks,
}

impl Quarry {
    /// # Errors
    ///
    /// If `tar` is not a kit.
    pub fn new(tar: &[u8]) -> Result<Self, String> {
        let kit = Files::open(unpack(tar)?).map_err(|error| error.to_string())?;
        let mut names: Vec<String> = kit.keys().map(str::to_owned).collect();
        names.reverse();
        Ok(Self {
            kit,
            names,
            loader: Loader::new(Encoding::Rgba8),
            made: Rocks::default(),
        })
    }

    /// Brings the next rock; all of them, once there is none left.
    ///
    /// # Errors
    ///
    /// If the kit lacks something.
    pub fn work(&mut self, world: &mut World) -> Result<Option<Rocks>, String> {
        let Some(key) = self.names.pop() else {
            return Ok(Some(std::mem::take(&mut self.made)));
        };
        let failed = |error: render_engine_kits::Error| format!("{key}: {error}");
        let lacks = |what: &str| format!("{key} has no {what}");
        let chain = self.kit.lod_chain(&key).ok_or_else(|| lacks("levels"))?;
        let assets = self.kit.descriptor().map(|all| &all["assets"]);
        let about = assets.and_then(|all| all.as_array()?.iter().find(|one| one["key"] == *key));
        #[allow(clippy::cast_possible_truncation)]
        let real = |what: &str| {
            about
                .and_then(|about| about[what].as_f64())
                .map(|x| x as f32)
        };
        let radius = real("radius").ok_or_else(|| lacks("radius"))?;
        let high = real("high").ok_or_else(|| lacks("height"))?;
        let side = |axis: usize| {
            let ends = ["min", "max"]
                .map(|end| about.and_then(|about| about["bounds"][end][axis].as_f64()));
            #[allow(clippy::cast_possible_truncation)]
            ends.map(|end| end.unwrap_or(0.0).abs() as f32)
                .into_iter()
                .fold(0.0, f32::max)
        };
        let half = Vec2::new(side(0), side(2));
        let mut meshes = Vec::new();
        for level in &chain.levels {
            let scene = self.kit.scene(&key, &level.variant).map_err(failed)?;
            let part = scene.parts.first().ok_or_else(|| lacks("mesh"))?;
            if self.made.materials.is_empty() {
                let coat = self.loader.material(world, &self.kit, &part.material);
                let mut coat = coat.map_err(failed)?;
                // What has a picture has it from afar: up close the stone has a relief of its own.
                let sheet = self
                    .kit
                    .descriptor()
                    .and_then(|all| all["sheetMetres"].as_f64());
                // On WebGL 2 that would be a shader program more, and those take seconds to build.
                if let Some(sheet) = sheet.filter(|_| !world.is_mirrored()) {
                    let grain = include_bytes!("../assets/surfaces/stone.jpg");
                    let grain = picture(grain, TextureFormat::Rgba8Unorm, 4);
                    let grain = world.add_texture(&grain);
                    self.made.textures.push(grain);
                    #[allow(clippy::cast_possible_truncation)]
                    let sheet = sheet as f32;
                    coat.detail_normal = Some(DetailNormal {
                        strength: 1.0,
                        fade_start: 45.0,
                        fade_end: 130.0,
                        ..DetailNormal::new(grain, sheet / GRAIN)
                    });
                }
                // One kind of surface with the track's kit, so that both share their programs: closed,
                // with three pictures and colours at the corners.
                coat.double_sided = false;
                let rough = (coat.perceptual_roughness * 255.0) as u8;
                let mut plain = |picture: &mut Option<TextureId>, texel, format| {
                    let new = picture.is_none();
                    picture.get_or_insert_with(|| {
                        world.add_texture(&TextureData {
                            width: 1,
                            height: 1,
                            format,
                            levels: vec![Vec::from(texel)],
                            sampler: Sampler::default(),
                        })
                    });
                    new
                };
                plain(
                    &mut coat.base_color_texture,
                    [255u8; 4],
                    TextureFormat::Rgba8UnormSrgb,
                );
                plain(
                    &mut coat.normal_map_texture,
                    [128, 128, 255, 255],
                    TextureFormat::Rgba8Unorm,
                );
                let packed = [255, rough, 0, 255];
                if plain(
                    &mut coat.metallic_roughness_texture,
                    packed,
                    TextureFormat::Rgba8Unorm,
                ) {
                    coat.perceptual_roughness = 1.0;
                }
                let pictures = [
                    coat.base_color_texture,
                    coat.normal_map_texture,
                    coat.metallic_roughness_texture,
                ];
                self.made.textures.extend(pictures.into_iter().flatten());
                self.made.materials.push(world.add_material(&coat));
            }
            let mut mesh = part.mesh.clone();
            let corners = mesh.positions.len();
            mesh.colors.resize(corners, Vec4::ONE);
            if mesh.uvs.is_empty() {
                mesh.uvs = vec![Vec2::ZERO; corners];
                mesh.tangents = vec![Vec4::new(1.0, 0.0, 0.0, 1.0); corners];
            }
            meshes.push(world.add_mesh(&mesh));
        }
        // The sea mirrors everything a level coarser.
        for level in meshes.windows(2) {
            world.set_coarser_level(level[0], Some(CoarserLevel::Mesh(level[1])));
        }
        self.made.meshes.extend(&meshes);
        self.made.stones.push(Stone {
            radius,
            high,
            half,
            material: self.made.materials[0],
            turns: true,
            model: Rc::new(Model {
                parts: vec![Part { name: key, meshes }],
                chain,
            }),
        });
        Ok(None)
    }

    /// Goes no farther.
    pub fn leave(self, world: &mut World) {
        self.made.leave(world);
    }
}

impl Rocks {
    /// Takes them out of the world. Nothing may be drawn with them any more.
    pub fn leave(self, world: &mut World) {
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

/// Asks for one of the game's own kits.
#[cfg(target_arch = "wasm32")]
pub fn ask(kit: &str) -> Arriving {
    let arriving = Arriving::default();
    let to: Rc<RefCell<_>> = Rc::clone(&arriving);
    let kit = kit.to_owned();
    wasm_bindgen_futures::spawn_local(async move {
        let file = crate::web::own(&kit).await;
        *to.borrow_mut() = Some(file);
    });
    arriving
}

/// Reads one of the game's own kits beside the program, or where `scripts/pack-kits.sh` puts them.
#[cfg(not(target_arch = "wasm32"))]
pub fn ask(kit: &str) -> Arriving {
    const PACKED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
    let name = format!("{kit}.kit.tar");
    let beside = std::env::current_exe().ok();
    let beside = beside.map(|program| program.with_file_name(&name));
    let packed = std::path::Path::new(PACKED).join(&name);
    let mut places = beside.into_iter().chain([packed]);
    let file = places.find_map(|path| std::fs::read(path).ok());
    let file = file.ok_or_else(|| "run scripts/pack-kits.sh".to_owned());
    Rc::new(std::cell::RefCell::new(Some(file)))
}
