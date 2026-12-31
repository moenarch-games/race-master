// Build the stunt-track kit (kits/stunt-track-kit.md) from the scripted recipes kits/recipes/stunt_track_kit.py,
// stunt_track_atlas.py and track_pieces.py:
//   ASSET_TOOLING_BLENDER=<blender> bun kits/stunt-track-kit.ts [--textures half]
// One external.blender.script@1 run paints the shared atlas. Then every family (a piece of track with its girder and
// rails, or a group of scenery) is one run that builds all its pieces at all levels as nodes named <piece>/<level>, imported
// through scene.import.gltf@2 and split here: a piece of track stays one asset whose nodes are its parts (STUNT_TRACK_PARTS), any
// other piece is an asset of one node. target/kits/stunt-track-kit becomes the object-store root; the bundle is
// exported to its bundle folder and written to assets/kits/stunt-track-kit.
import path from "node:path";
import { mkdir } from "node:fs/promises";
import { Logger, NodeIO, cloneDocument, prune, type Document, type Primitive } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec, type BlenderSpecInput } from "asset-tooling/blender-script-spec.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { sha256Bytes } from "asset-tooling/hash.ts";
import { buildKitPart, byKey, documentBounds, exportKitBundle, ktx2Assets, round, round3, scaledLodDistances, triangles } from "asset-tooling/kit-bundle.ts";
import type { AssetRef } from "asset-tooling/operations.ts";

/** What the kit may cost: materials, megabytes of textures on the graphics card and of download. */
export const BUDGET = { materials: 1, textureMemoryMB: 8, downloadMB: 13 };
const RECIPES = path.join(import.meta.dirname, "recipes");
/** Triangle ceilings at the three levels, by the first part of a piece's name, or by its whole name. */
export const STUNT_TRACK_CEILINGS: Record<string, readonly [number, number, number]> = {
  track: [7200, 3200, 1300],
  "car.body": [6000, 1600, 700], "car.light": [500, 130, 130], "car.wheel": [1100, 450, 180],
  gate: [900, 220, 180], pylon: [220, 90, 60], sign: [160, 60, 60],
  rock: [2000, 560, 180], bank: [650, 180, 50], land: [600, 300, 130], tower: [1000, 500, 230], wind: [400, 220, 120], sea: [500, 180, 130], stand: [600, 270, 210], mark: [300, 200, 130],
};
/** The families besides the pieces of track, which track_pieces.py lists. */
export const STUNT_TRACK_FAMILIES = ["car", "gates", "rocks", "harbour", "marks"] as const;
export const STUNT_TRACK_SKINS = ["signal", "tide", "gorse", "kelp", "chalk"] as const;
export const STUNT_TRACK_VARIANTS = ["default", "lod1", "lod2"] as const;
/** The kit's name: its folder in assets/kits. */
export const STUNT_TRACK_KIT = "stunt-track-kit";
export const STUNT_TRACK_TAR_NAME = "stunt-track.kit.tar";
export const STUNT_TRACK_MATERIAL = "stunt-track";
export const STUNT_TRACK_DESCRIPTOR_SCHEMA = "stunt-track-kit-descriptor-v1";
export const STUNT_TRACK_DESCRIPTOR_ATTACHMENT = "stunt-track-kit-descriptor";
/** Where full detail and lod1 end for a piece up to 1 m across, in metres at the reference FOV; larger pieces keep them longer. */
export const STUNT_TRACK_LOD_DISTANCES = [60, 180] as const;
/** The car as its recipe measures it: stunt_track_kit.py's constants of the same names. */
export const STUNT_TRACK_CAR = { wheelRadius: 0.34, wheelWidth: 0.3, axle: 1.32, track: 0.84 };
export const STUNT_TRACK_HUB = 74;
/** The nodes a piece of track may have. */
export const STUNT_TRACK_PARTS = ["road", "dirt", "girder", "rail", "pad", "pad-light"] as const;
const LOD_REFERENCE_FOV_Y = 60;
const PAGES = ["colour", "normal", "packed"] as const;
/** The consumer makes MikkTSpace tangents from the normals and TEXCOORD_0: shipping them would add two fifths to the geometry. */
const VALIDATOR_WARNINGS = ["MESH_PRIMITIVE_GENERATED_TANGENT_SPACE"];

type Json = Record<string, any>;
type Vec3 = [number, number, number];
export const stuntTrackKey = (piece: string) => `stunt.${piece}`;
/** Whether a piece holds only what shines; the lighthouse, `tower.light`, does not. */
export const shines = (piece: string) => /-light$|^car\.light$|-lamp$|^mark\./.test(piece);
export const ceilingOf = (piece: string) => STUNT_TRACK_CEILINGS[piece.replace(/^(car\.[a-z]+).*/, "$1")] ?? STUNT_TRACK_CEILINGS[piece.split(".")[0]!]!;

type Inputs = { script: BlenderSpecInput } & Record<string, BlenderSpecInput>;
export function createStuntTrackSpec({ family, inputs, blenderVersion }: { family: string; inputs: Inputs; blenderVersion: string }) {
  return blenderScriptSpec({ assetId: `stunt.${family}`, inputs, blenderVersion, arguments: { schemaVersion: 1, family }, output: "stunt-track.glb" });
}

/** A piece of track as track_pieces.py describes it. A frame is [metres along, place, way ahead, way up, half width]. */
export type TrackPiece = {
  id: string; enters: string; leaves: string; turn: number; deck: [number, number][]; dirt: boolean; rails: boolean; role?: string; spawn?: number; gate: number | null;
  pads: { from: number; to: number; half: number }[]; blocks: { centre: Vec3; size: Vec3 }[]; length: number; frames: number[][]; exit: Vec3; cells: number[][];
};

/** The stretches of a piece's road as rows of [left, right] corners: what a wheel can stand on, straight across. */
export function roadSurface(piece: TrackPiece) {
  const at = (s: number) => {
    let high = piece.frames.findIndex((frame) => frame[0]! >= s - 1e-9);
    if (high < 0) high = piece.frames.length - 1;
    if (high === 0) return piece.frames[0]!;
    const a = piece.frames[high - 1]!, b = piece.frames[high]!, t = (s - a[0]!) / (b[0]! - a[0]!);
    return a.map((value, k) => value + (b[k]! - value) * t);
  };
  return piece.deck.map(([from, to]) => {
    const [start, stop] = [from * piece.length, to * piece.length];
    const inner = piece.frames.filter((frame) => frame[0]! > start + 0.02 && frame[0]! < stop - 0.02);
    return [at(start), ...inner, at(stop)].map((frame) => {
      const [, x, y, z, ax, ay, az, ux, uy, uz, half] = frame as [number, number, number, number, number, number, number, number, number, number, number];
      const right = [ay * uz - az * uy, az * ux - ax * uz, ax * uy - ay * ux];
      return [-1, 1].map((side) => round3([x + side * half * right[0]!, y + side * half * right[1]!, z + side * half * right[2]!])) as [Vec3, Vec3];
    });
  });
}

/** The road's surface as triangles that look up, for a consumer without its own reading of the frames. */
export function collisionMesh(piece: TrackPiece) {
  const positions: Vec3[] = [], indices: number[] = [];
  for (const rows of roadSurface(piece)) {
    rows.forEach(([left, right], row) => {
      if (row) {
        const at = positions.length;
        indices.push(at - 2, at - 1, at + 1, at - 2, at + 1, at);
      }
      positions.push(left, right);
    });
  }
  return { positions, indices };
}

type Built = { piece: string; variant: (typeof STUNT_TRACK_VARIANTS)[number]; document: Document; observations: Json };

/** Run `work` over `items`, `width` at a time, keeping their order. */
async function pool<T, R>(items: readonly T[], width: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const results = new Array<R>(items.length);
  let next = 0;
  await Promise.all(Array.from({ length: width }, async () => {
    for (let index = next++; index < items.length; index = next++) results[index] = await work(items[index]!);
  }));
  return results;
}

/** Colours in bytes and atlas coordinates in shorts (a 32nd of a texel): the smallest that glTF's core allows. */
function compact(primitive: Primitive) {
  const colour = primitive.getAttribute("COLOR_0")!, uv = primitive.getAttribute("TEXCOORD_0")!;
  const bytes = new Uint8Array(colour.getCount() * 4).fill(255), shorts = new Uint16Array(uv.getCount() * 2);
  for (let i = 0, c = [0, 0, 0, 0], t = [0, 0]; i < colour.getCount(); i += 1) {
    colour.getElement(i, c);
    uv.getElement(i, t);
    for (let k = 0; k < 3; k += 1) bytes[i * 4 + k] = Math.round(Math.min(1, c[k]!) * 255);
    for (let k = 0; k < 2; k += 1) shorts[i * 2 + k] = Math.round(Math.min(1, Math.max(0, t[k]!)) * 65535);
  }
  colour.setNormalized(true).setType("VEC4").setArray(bytes);
  uv.setNormalized(true).setArray(shorts);
}

/** The document with only the mesh nodes in `names`, called what those map to. */
async function only(document: Document, names: ReadonlyMap<string, string>) {
  const part = cloneDocument(document);
  part.setLogger(new Logger(Logger.Verbosity.WARN));
  for (const node of part.getRoot().listNodes()) {
    const name = names.get(node.getName());
    if (name === undefined) node.dispose();
    else node.setName(name).getMesh()!.setName(name);
  }
  await part.transform(prune());
  for (const mesh of part.getRoot().listMeshes()) for (const primitive of mesh.listPrimitives()) compact(primitive);
  if (part.getRoot().listNodes().length !== names.size) throw new Error(`not the nodes ${[...names.keys()].join(", ")}`);
  return part;
}

export async function buildStuntTrackKit({ outDir, log = () => {}, families }: { outDir: string; log?: (line: string) => void; families?: readonly string[] }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  const names = { script: "stunt_track_kit.py", atlas: "stunt_track_atlas.py", pieces: "track_pieces.py", common: "kit_common.py" };
  // kit_common.py is asset-tooling's, which several kits share; the other three are in kits/recipes.
  const read = Object.fromEntries(await Promise.all(Object.entries(names).map(async ([key, name]) => [key, { name, ...await readKitRecipe(RECIPES, name) }] as const)));
  const blenderVersion = read.script!.blenderVersion;
  const files = Object.fromEntries(Object.values(read).map((source) => [source.name, source.bytes]));
  const sources = Object.fromEntries(Object.entries(read).map(([key, source]) => [key, { path: source.name, sha256: source.sha256 }])) as Inputs;
  const run = (family: string, inputs: Inputs, more: Record<string, Uint8Array> = {}) => buildKitPart(root, {
    workspace: path.join(root, "families", family), files: { ...files, ...more }, allowedValidatorWarnings: VALIDATOR_WARNINGS, spec: createStuntTrackSpec({ family, inputs, blenderVersion }),
  });

  log("paint the atlas");
  const card = await run("atlas", sources);
  const pages: Record<string, Uint8Array> = {};
  for (const texture of card.document.getRoot().listTextures()) pages[texture.getName().replace(/^stunt-track-/, "")] = texture.getImage()!;
  if (PAGES.some((page) => !pages[page])) throw new Error(`the atlas run gave the pages ${Object.keys(pages).join(", ")}`);
  const inputs: Inputs = { ...sources, ...Object.fromEntries(PAGES.map((page) => [page, { path: `${page}.png`, sha256: sha256Bytes(pages[page]!) }])) };
  const { pieces: trackIds, ...track } = card.observations.track as Json;

  const built: Built[] = [], trackPieces: Record<string, TrackPiece> = {}, infos: Record<string, Json> = {};
  const wanted = families ?? [...STUNT_TRACK_FAMILIES, ...trackIds as string[]];
  const runs = await pool(wanted, 3, async (family) => {
    log(`generate ${family}`);
    const part = await run(family, inputs, Object.fromEntries(PAGES.map((page) => [`${page}.png`, pages[page]!])));
    for (const texture of part.document.getRoot().listTextures()) {
      const page = pages[texture.getName().replace(/^stunt-track-/, "")];
      if (!page || sha256Bytes(texture.getImage()!) !== sha256Bytes(page)) throw new Error(`${family}: '${texture.getName()}' is not the shared atlas`);
    }
    return part;
  });
  for (const [index, part] of runs.entries()) {
    Object.assign(infos, part.observations.infos);
    if (part.observations.track) trackPieces[wanted[index]!] = part.observations.track as TrackPiece;
    // A level exists only if it has at most half the triangles of the one before (docs/kit-standard.md).
    const nodes = part.document.getRoot().listNodes().map((node) => node.getName()).filter((name) => /\/\d$/.test(name));
    const family = wanted[index]!, onTrack = part.observations.track !== undefined;
    for (const piece of onTrack ? [`track.${family}`] : [...new Set(nodes.map((name) => name.slice(0, -2)))]) {
      let last = Infinity;
      for (const [level, variant] of STUNT_TRACK_VARIANTS.entries()) {
        const names = onTrack ? nodes.filter((name) => name.endsWith(`/${level}`)) : [`${piece}/${level}`];
        const document = await only(part.document, new Map(names.map((name) => [name, onTrack ? name.slice(0, -2) : piece])));
        const count = triangles(document);
        if (level > 0 && count > last / 2) continue;
        if (count > ceilingOf(piece)[level]!) throw new Error(`${piece} ${variant} has ${count} triangles, more than its ${ceilingOf(piece)[level]}`);
        built.push({ piece, variant, document, observations: infos[piece] ?? {} });
        last = count;
      }
    }
  }

  log("measure the descriptor");
  const tan = Math.tan((LOD_REFERENCE_FOV_Y / 2) * Math.PI / 180);
  const pieces = [...new Set(built.map((part) => part.piece))];
  const assets = pieces.map((piece) => {
    const levels = built.filter((part) => part.piece === piece);
    const { document, observations } = levels[0]!;
    const bounds = documentBounds(document);
    const radius = round(Math.hypot(...[0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!)) / 2);
    const distances = scaledLodDistances(STUNT_TRACK_LOD_DISTANCES, bounds);
    const [role, ...rest] = piece.split(".");
    const own = role === "track" ? trackPieces[rest.join(".")]! : undefined;
    const box = { name: piece, tag: "solid", center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), size: round3([0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!)) };
    return {
      key: stuntTrackKey(piece), role, triangles: triangles(document), bounds,
      footprint: { width: round(bounds.max[0] - bounds.min[0]), depth: round(bounds.max[2] - bounds.min[2]), height: round(bounds.max[1]) },
      ...observations,
      ...(own ? { parts: Object.fromEntries(document.getRoot().listNodes().map((node) => [node.getName(), node.getMesh()!.listPrimitives().reduce((sum, primitive) => sum + primitive.getIndices()!.getCount() / 3, 0)])) } : {}),
      ...(shines(piece) ? { light: true } : {}),
      // What a car can touch: the blocks on a road (its surface is in `track.pieces`), or a box about a thing beside it.
      collisionProxies: own
        ? own.blocks.map((block, index) => ({ name: `${piece}-${index}`, tag: "solid", center: block.centre, size: block.size }))
        : shines(piece) || /^land|^wind.rotor|^car/.test(piece) ? [] : [box],
      lods: {
        boundingSphere: { center: box.center, radius },
        levels: levels.map((level, index) => {
          const distance = index < levels.length - 1 ? distances[index] : undefined;
          return { variant: level.variant, triangles: triangles(level.document), minScreenSize: distance ? round(Number((radius / (distance * tan)).toFixed(4))) : 0, referenceMaxDistance: distance ?? null };
        }),
      },
    };
  });
  const descriptor = {
    schema: STUNT_TRACK_DESCRIPTOR_SCHEMA, units: "metre", up: "+Y", handedness: "right", material: STUNT_TRACK_MATERIAL,
    facing: "-Z is the way along a piece of track, through a gate and of the car's front. A sign and a stand look to +Z.",
    normals: "normalTexture is tangent space over TEXCOORD_0; the meshes carry no TANGENT, so make MikkTSpace tangents.",
    light: "An asset with `light`, and a track's part `pad-light`, holds only what shines: draw it unlit, in its texture's colour times what the game gives it.",
    placement: "A track asset's nodes are its parts, in one frame: draw `road` (tarmac) or `dirt`, always `girder`, `rail` where there are rails, `pad` and `pad-light` where there is one. The origin is the middle of the edge where a car comes in. The next piece's origin lies at `exit` (half cells right, levels up, half cells ahead), turned by `turn` right quarter turns; its `enters` must be this one's `leaves`. A gate stands on the road's middle, square to it. pylon.shaft may be stretched along Y; pylon.head hangs under a road's middle, pylon.foot stands at sea level, y = 0. Rocks, banks, land, towers and what floats have y = 0 at sea level and reach below it. The marks are for a track editor: mark.cell is centred on a cell of the grid, mark.join and mark.open stand where a piece joins, looking along the road, mark.plumb is one level high, mark.foot lies under it and mark.fault points at its origin.",
    car: { ...STUNT_TRACK_CAR, skins: [...STUNT_TRACK_SKINS], hubs: [[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([x, z]) => round3([x! * STUNT_TRACK_CAR.track, STUNT_TRACK_CAR.wheelRadius, z! * STUNT_TRACK_CAR.axle])) },
    wind: { hub: round3([0, STUNT_TRACK_HUB, -2.6]) },
    lodSelection: {
      metric: "projected-bounding-sphere-height-fraction", referenceFovYDegrees: LOD_REFERENCE_FOV_Y,
      rule: "Use the first level whose minScreenSize is at most the asset's projected bounding-sphere diameter divided by the viewport height (radius / (distance * tan(fovY / 2)), scaled by the instance scale). referenceMaxDistance is the distance in metres at which that level ends for an unscaled instance at referenceFovYDegrees.",
    },
    track: {
      ...track,
      frame: "[metres along, x, y, z, ahead x, y, z, up x, y, z, half width]; the road is straight across between its edges, and goes from frame to frame",
      pieces: Object.values(trackPieces).map((piece) => ({ ...piece, collisionMesh: collisionMesh(piece) })),
    },
    assets: assets.sort(byKey),
  };
  const descriptorAsset = (await storeAssetObject(root, { bytes: Buffer.from(`${canonicalJson(descriptor)}\n`), kind: STUNT_TRACK_DESCRIPTOR_ATTACHMENT, mediaType: "application/json" })).asset;

  log("encode the atlas as KTX2 (ktx create)");
  const io = new NodeIO();
  const plain: AssetRef[] = [];
  for (const part of built) plain.push((await storeAssetObject(root, { bytes: await io.writeBinary(part.document), kind: "scene", mediaType: "model/gltf-binary" })).asset);
  const delivered = await ktx2Assets(root, STUNT_TRACK_KIT, plain);
  const selections = built.map((part, index) => ({ key: stuntTrackKey(part.piece), variant: part.variant, ...(index === 0 ? { attachments: [{ name: STUNT_TRACK_DESCRIPTOR_ATTACHMENT }] } : {}) }));
  const packed = await exportKitBundle(root, {
    tarName: STUNT_TRACK_TAR_NAME, log,
    invocation: { parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: selections }, inputs: { assets: delivered, attachments: [descriptorAsset] } },
  });
  return {
    ...packed, descriptor, described: stuntTrackKey(built[0]!.piece),
    documents: Object.fromEntries(built.map((part) => [`${part.piece}/${part.variant}`, part.document])) as Record<string, Document>,
    lineage: {
      recipe: {
        script: `kits/recipes/${names.script}`, sha256: read.script!.sha256, blenderVersion,
        ...Object.fromEntries((["atlas", "pieces"] as const).map((key) => [key, { script: `kits/recipes/${names[key]}`, sha256: read[key]!.sha256 }])),
        common: { script: `asset-tooling/adapters/blender/${names.common}`, sha256: read.common!.sha256 },
      },
      release: STUNT_TRACK_KIT, descriptor: descriptorAsset,
    },
  };
}

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: STUNT_TRACK_KIT, budget: BUDGET, build: buildStuntTrackKit });
