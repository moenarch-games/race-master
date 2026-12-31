//! The models, by the names the stunt-track kit gives them (`kits/stunt-track-kit.md`), each with
//! the coarser levels it is drawn with from afar. `scripts/pack-kits.sh` packs the kit.

use crate::bent::{self, bent};
use crate::land::levels;
use crate::pictures::{Paint, Pictures, Sheet};
use crate::stage::{gate_over, standing};
use race_master_sim::piece::{KIT_PIECES, PIECES};
use race_master_sim::track::PROPS;
use render_engine::glam::Vec3;
use render_engine::material::{AlphaMode, Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::wgpu::TextureFormat;
use render_engine::world::{CoarserLevel, MaterialId, MeshId, World};
use render_engine_kits::lod::{LodChain, LodView, Tier};
use render_engine_kits::texture::Encoding;
use render_engine_kits::{Kit as Files, Loader};
use std::collections::BTreeMap;
use std::rc::Rc;

/// What a car can wear, as the player reads it. The kit's skins have the same names.
pub const SKINS: [&str; 5] = ["Signal", "Tide", "Gorse", "Kelp", "Chalk"];
/// The skin a ghost wears, in its own colour.
pub const PALE: usize = 4;

pub const ROCKS: [&str; 4] = [
    "rock.stack-1",
    "rock.stack-2",
    "rock.stack-3",
    "rock.stack-4",
];
pub const BANKS: [&str; 2] = ["bank.sand-1", "bank.sand-2"];
pub const HEADS: [&str; 2] = ["land.head-1", "land.head-2"];

/// Every other model the game draws.
const NAMES: [&str; 28] = [
    "car.wheel",
    "car.light",
    "gate.start",
    "gate.start-light",
    "gate.check",
    "gate.check-light",
    "gate.finish",
    "gate.finish-light",
    "pylon.shaft",
    "pylon.head",
    "pylon.foot",
    "sign.left",
    "sign.right",
    "rock.arch",
    "tower.light",
    "tower.light-lamp",
    "tower.crane",
    "wind.tower",
    "wind.rotor",
    "stand.seats",
    "sea.buoy",
    "sea.boat",
    "mark.cell",
    "mark.plumb",
    "mark.foot",
    "mark.join",
    "mark.open",
    "mark.fault",
];

/// The level of a model that its picture shows.
const PICTURED: usize = 1;

fn body(skin: usize) -> String {
    format!("car.body-{}", SKINS[skin].to_lowercase())
}

/// Every name of the kit that the game draws.
fn names() -> impl Iterator<Item = String> {
    let pieces = PIECES[..KIT_PIECES]
        .iter()
        .map(|piece| format!("track.{}", piece.id));
    let rest = NAMES.into_iter().chain(ROCKS).chain(BANKS).chain(HEADS);
    pieces
        .chain((0..SKINS.len()).map(body))
        .chain(rest.map(str::to_owned))
}

/// One node of a model: a piece of track has its road, its girder, its rails and its pads.
pub struct Part {
    pub name: String,
    /// From the finest level to the coarsest.
    pub meshes: Vec<MeshId>,
}

pub struct Model {
    pub parts: Vec<Part>,
    pub chain: LodChain,
}

impl Model {
    /// The level for a copy `scale` times as large, `distance` metres from the eye.
    pub fn level(&self, distance: f32, scale: f32, fov: f32) -> usize {
        let view = LodView {
            tier: Tier::High,
            fov_y: fov,
            scale,
        };
        self.chain.select(distance, view).unwrap_or(0)
    }

    /// The middle of what it fills.
    pub fn middle(&self) -> Vec3 {
        self.chain.center
    }
}

pub struct Kit {
    models: BTreeMap<String, Rc<Model>>,
    /// A picture of every piece, then of everything that can stand around a track.
    pub pictures: Sheet,
    /// The kit's one material.
    pub lit: MaterialId,
    /// The same, shining by itself.
    pub glow: MaterialId,
    /// What a ghost is made of: one sees the road through it.
    pub ghost: MaterialId,
    /// The road of ice, which the kit has none of.
    pub ice: MaterialId,
    /// Any model's chain of levels, for others to take after.
    pub shape: LodChain,
    /// Each piece's road as it is drawn from near, triangle by triangle.
    pub roads: BTreeMap<String, Vec<[Vec3; 3]>>,
    /// Where the rotor turns on its tower.
    pub hub: Vec3,
}

impl Kit {
    /// Puts every model of the kit in `tar` into `world`.
    ///
    /// # Errors
    ///
    /// If `tar` is not the stunt-track kit.
    pub fn new(world: &mut World, tar: &[u8]) -> Result<Self, String> {
        let kit = Files::open(unpack(tar)?).map_err(|error| error.to_string())?;
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut material = None;
        let mut models = BTreeMap::new();
        let shown = PIECES.iter().map(|piece| format!("track.{}", piece.id));
        let shown: Vec<String> = shown
            .chain(PROPS.iter().map(|prop| prop.id.to_owned()))
            .collect();
        let mut roads = BTreeMap::new();
        let mut pictures = None;
        let mut meshes: BTreeMap<String, Vec<MeshData>> = BTreeMap::new();
        // The tile that the pieces are bent from which the kit does not have: part, level, mesh.
        let mut tile: Vec<(String, usize, MeshData)> = Vec::new();
        let tiled = format!("track.{}", bent::TILE);
        for name in names() {
            let key = format!("stunt.{name}");
            let failed = |error: render_engine_kits::Error| format!("{key}: {error}");
            let chain = kit
                .lod_chain(&key)
                .ok_or_else(|| format!("the kit has no {key}"))?;
            let mut parts: Vec<Part> = Vec::new();
            for (level, of) in chain.levels.iter().enumerate() {
                let nodes = nodes(&kit, &key, &of.variant)?;
                let scene = kit.scene(&key, &of.variant).map_err(failed)?;
                if nodes.len() != scene.parts.len() {
                    return Err(format!("{key} has an empty part"));
                }
                let icy = nodes.iter().any(|node| node == "dirt");
                for (node, part) in nodes.into_iter().zip(scene.parts) {
                    if material.is_none() {
                        let made = loader.material(world, &kit, &part.material);
                        material = Some(made.map_err(failed)?);
                        let paint = part.material.base_color_texture.as_ref();
                        let paint = paint.ok_or("the kit has no colours")?;
                        let paint = kit.texture_data(paint, Encoding::Rgba8).map_err(failed)?;
                        pictures = Some(Pictures::new(Paint::new(&paint)));
                    }
                    // The dirt lies where the tarmac does.
                    let pictured = level == PICTURED.min(chain.levels.len() - 1);
                    if pictured
                        && node != "dirt"
                        && (shown.contains(&name) || name.starts_with("gate."))
                    {
                        let meshes = meshes.entry(name.clone()).or_default();
                        meshes.push(part.mesh.clone());
                    }
                    if name == tiled {
                        tile.push((node.clone(), level, part.mesh.clone()));
                    }
                    if node == "road" && icy {
                        let mesh = world.add_mesh(&iced(&part.mesh));
                        add(&mut parts, "ice", mesh);
                    }
                    if node == "road" && level == 0 {
                        roads.insert(name.clone(), triangles(&part.mesh));
                    }
                    let mesh = world.add_mesh(&part.mesh);
                    add(&mut parts, &node, mesh);
                }
                if parts.iter().any(|part| part.meshes.len() != level + 1) {
                    return Err(format!("{key} loses a part in {}", of.variant));
                }
            }
            models.insert(name, Rc::new(Model { parts, chain }));
        }
        let slope = models.get(&tiled).ok_or("the kit has no slope")?;
        let slope = slope.chain.clone();
        for piece in &PIECES[KIT_PIECES..] {
            let name = format!("track.{}", piece.id);
            let mut parts: Vec<Part> = Vec::new();
            let mut corners = Vec::new();
            for (node, level, mesh) in &tile {
                if node == "dirt" && !piece.dirt || node == "rail" && !piece.rails {
                    continue;
                }
                let mesh = bent(mesh, piece);
                if *level == 0 {
                    corners.extend(&mesh.positions);
                }
                if node == "road" && piece.dirt {
                    let ice = world.add_mesh(&iced(&mesh));
                    add(&mut parts, "ice", ice);
                }
                if node == "road" && *level == 0 {
                    roads.insert(name.clone(), triangles(&mesh));
                }
                let id = world.add_mesh(&mesh);
                add(&mut parts, node, id);
                if *level == PICTURED && node != "dirt" {
                    meshes.entry(name.clone()).or_default().push(mesh);
                }
            }
            let chain = bent::chain(&slope, &corners);
            models.insert(name, Rc::new(Model { parts, chain }));
        }
        // The sea mirrors everything a level coarser.
        for part in models.values().flat_map(|model| &model.parts) {
            for level in part.meshes.windows(2) {
                world.set_coarser_level(level[0], Some(CoarserLevel::Mesh(level[1])));
            }
        }
        let mut pictures = pictures.ok_or("the kit is empty")?;
        for (i, name) in shown.iter().enumerate() {
            let mut model = meshes.remove(name).unwrap_or_default();
            if let Some(piece) = PIECES.get(i)
                && let Some((gate, _, along)) = gate_over(piece)
            {
                let place = standing(&piece.at(along));
                for mut mesh in meshes.get(gate).cloned().unwrap_or_default() {
                    for at in &mut mesh.positions {
                        *at = place.transform_point3(*at);
                    }
                    for normal in &mut mesh.normals {
                        *normal = place.transform_vector3(*normal);
                    }
                    model.push(mesh);
                }
            }
            pictures.add(&model);
        }
        let lit = material.ok_or("the kit is empty")?;
        let glow = StandardMaterial {
            unlit: true,
            normal_map_texture: None,
            ..lit
        };
        let ghost = StandardMaterial {
            base_color: lit.base_color.truncate().extend(0.36),
            alpha_mode: AlphaMode::Blend,
            ..lit
        };
        let shape = models.values().find(|model| model.chain.levels.len() > 1);
        let shape = shape.ok_or("the kit has one level only")?.chain.clone();
        let hub = &kit.descriptor().ok_or("the kit is not described")?["wind"]["hub"];
        #[allow(clippy::cast_possible_truncation)]
        let hub = [0, 1, 2].map(|axis| hub[axis].as_f64().unwrap_or(0.0) as f32);
        Ok(Self {
            models,
            pictures: pictures.finish(),
            shape,
            roads,
            lit: world.add_material(&lit),
            glow: world.add_material(&glow),
            ghost: world.add_material(&ghost),
            ice: ice(world),
            hub: Vec3::from(hub),
        })
    }

    /// # Panics
    ///
    /// If no model has the name, which `new` rules out for the names here.
    pub fn get(&self, name: &str) -> Rc<Model> {
        Rc::clone(&self.models[name])
    }

    pub fn body(&self, skin: usize) -> Rc<Model> {
        self.get(&body(skin))
    }
}

/// Adds the next level of the part of this name.
fn add(parts: &mut Vec<Part>, name: &str, mesh: MeshId) {
    match parts.iter_mut().find(|part| part.name == name) {
        Some(part) => part.meshes.push(mesh),
        None => parts.push(Part {
            name: name.to_owned(),
            meshes: vec![mesh],
        }),
    }
}

fn triangles(mesh: &MeshData) -> Vec<[Vec3; 3]> {
    let corners = mesh.indices.as_chunks::<3>().0.iter();
    corners
        .map(|corners| corners.map(|i| mesh.positions[i as usize]))
        .collect()
}

/// A road of the kit as ice, whose picture covers the road's width and 16 m of its length and then
/// repeats: the kit's tarmac does so within a quarter of its own.
fn iced(road: &MeshData) -> MeshData {
    const FROM: f32 = 8.0 / 1024.0;
    const LONG: f32 = 496.0 / 1024.0;
    let mut ice = road.clone();
    for uv in &mut ice.uvs {
        *uv = (*uv - FROM) / LONG;
    }
    ice
}

fn ice(world: &mut World) -> MaterialId {
    let color = include_bytes!("../assets/surfaces/ice.jpg");
    let rough = include_bytes!("../assets/surfaces/ice-rough.jpg");
    let color = picture(color, TextureFormat::Rgba8UnormSrgb, 8);
    let rough = picture(rough, TextureFormat::Rgba8Unorm, 4);
    let ice = StandardMaterial {
        base_color_texture: Some(world.add_texture(&color)),
        metallic_roughness_texture: Some(world.add_texture(&rough)),
        perceptual_roughness: 1.0,
        ..StandardMaterial::default()
    };
    world.add_material(&ice)
}

/// One of the client's own pictures.
pub fn picture(jpeg: &[u8], format: TextureFormat, anisotropy: u16) -> TextureData {
    let picture = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .expect("a picture of the client")
        .into_rgba8();
    let (width, height) = picture.dimensions();
    TextureData {
        width,
        height,
        format,
        levels: levels(picture.into_raw(), width as usize),
        sampler: Sampler {
            anisotropy_clamp: Some(anisotropy),
            ..Sampler::default()
        },
    }
}

pub type Tar = BTreeMap<String, Vec<u8>>;

/// The names of a scene's nodes in the order in which the reader gives its parts, which it gives
/// no names (render-engine#692): from the last to the first.
fn nodes(kit: &Files<Tar>, key: &str, variant: &str) -> Result<Vec<String>, String> {
    let path = kit.scene_path(key, variant).unwrap_or_default();
    let scene = kit.read(path).map_err(|error| error.to_string())?;
    let scene: serde_json::Value =
        serde_json::from_slice(&scene).map_err(|error| format!("{path}: {error}"))?;
    let roots = scene["scenes"][0]["nodes"].as_array();
    let names = roots.into_iter().flatten().rev().map(|root| {
        let index = root.as_u64().and_then(|index| usize::try_from(index).ok());
        let name = &scene["nodes"][index.unwrap_or(usize::MAX)]["name"];
        name.as_str().map(str::to_owned)
    });
    names
        .collect::<Option<_>>()
        .ok_or_else(|| format!("{path} has a node without a name"))
}

/// The files of a tar archive as `scripts/pack-kits.sh` packs them (ustar: regular files, short
/// names).
pub fn unpack(tar: &[u8]) -> Result<Tar, String> {
    const BLOCK: usize = 512;
    let text = |field: &[u8]| {
        let end = field.iter().position(|byte| *byte == 0);
        String::from_utf8_lossy(&field[..end.unwrap_or(field.len())]).into_owned()
    };
    let mut files = Tar::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + BLOCK).filter(|header| header[0] != 0) {
        let name = text(&header[..100]);
        let size = usize::from_str_radix(text(&header[124..136]).trim(), 8)
            .map_err(|_| format!("the kit's archive is damaged at {name:?}"))?;
        at += BLOCK;
        let file = tar
            .get(at..at + size)
            .ok_or_else(|| format!("the kit's archive ends within {name:?}"))?;
        if matches!(header[156], 0 | b'0') {
            let folder = text(&header[345..500]);
            let path = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            files.insert(path, file.to_vec());
        }
        at += size.next_multiple_of(BLOCK);
    }
    Ok(files)
}

/// The kit's archive: beside the program, or where `scripts/pack-kits.sh` puts it.
///
/// # Errors
///
/// If it is in neither place.
#[cfg(not(target_arch = "wasm32"))]
pub fn read() -> Result<Vec<u8>, String> {
    const FETCHED: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/stunt-track-kit.kit.tar"
    );
    let beside = std::env::current_exe()
        .ok()
        .map(|program| program.with_file_name("stunt-track-kit.kit.tar"));
    beside
        .into_iter()
        .chain([FETCHED.into()])
        .find_map(|path| std::fs::read(path).ok())
        .ok_or_else(|| "the models are missing: run scripts/pack-kits.sh".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::car::build;
    use serde_json::Value;

    /// Whole numbers are written with or without a point.
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
            }
            _ => a == b,
        }
    }

    #[test]
    fn the_kit_has_every_model_and_is_what_the_simulation_drives_on() {
        let tar = read().unwrap();
        let mut world = World::mirrored();
        let kit = Kit::new(&mut world, &tar).unwrap();
        for name in names() {
            let model = kit.get(&name);
            let levels = [10.0, 300.0, 1_000.0, 4_000.0].map(|far| model.level(far, 1.0, 1.0));
            assert!(levels.is_sorted() && levels[0] == 0, "{name}: {levels:?}");
        }
        for piece in PIECES.iter() {
            let model = kit.get(&format!("track.{}", piece.id));
            let has = |name: &str| model.parts.iter().any(|part| part.name == name);
            assert!(has("road") && has("girder"), "{}", piece.id);
            assert_eq!(has("dirt"), piece.dirt, "{}", piece.id);
            assert_eq!(has("pad-light"), !piece.pads.is_empty(), "{}", piece.id);
            assert!(has("rail") || !piece.rails, "{}", piece.id);
        }

        let files = Files::open(unpack(&tar).unwrap()).unwrap();
        let described = files.descriptor().unwrap();
        let mut track = described["track"].clone();
        for piece in track["pieces"].as_array_mut().unwrap() {
            piece.as_object_mut().unwrap().remove("collisionMesh");
        }
        track.as_object_mut().unwrap().remove("frame");
        let driven = include_str!("../../race-master-sim/src/pieces.json");
        let driven: Value = serde_json::from_str(driven).unwrap();
        assert!(
            same(&track, &driven),
            "the kit's pieces are not those of the simulation"
        );
        for (i, hub) in described["car"]["hubs"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let wanted = build::hub(i);
            let wanted = [wanted.0, wanted.1, wanted.2];
            for (axis, wanted) in wanted.into_iter().enumerate() {
                assert!((hub[axis].as_f64().unwrap() - f64::from(wanted)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn a_damaged_archive_is_refused() {
        assert!(unpack(&[b'x'; 700]).is_err());
        assert!(unpack(&[]).unwrap().is_empty());
        assert!(Kit::new(&mut World::mirrored(), &[]).is_err());
    }
}
