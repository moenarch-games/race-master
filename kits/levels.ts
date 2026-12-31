// Packs what one Blender run made as a kit of the game: every piece at every level is a mesh named `<piece>/<level>` in the run's
// file, and the kit's descriptor says how large each is and when which level is drawn.
import path from "node:path";
import { mkdir } from "node:fs/promises";
import { KHRTextureBasisu, Logger, NodeIO, cloneDocument, prune } from "asset-tooling/gltf.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { resolveAssetObject, storeAssetObject } from "asset-tooling/asset-store.ts";
import { blenderScriptSpec, type BlenderSpecInput } from "asset-tooling/blender-script-spec.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { readKitRecipe } from "asset-tooling/game-kit.ts";
import { buildKitPart, documentBounds, exportKitBundle, ktx2Assets, round, round3, triangles } from "asset-tooling/kit-bundle.ts";
import type { AssetRef } from "asset-tooling/operations.ts";

type Json = Record<string, unknown>;
type Facts = Record<string, { radius: number; high: number; kind: string; triangles: number[] }>;

export function levels({ name, prefix, file, recipes: files, options, pieces, sizes, says, provenance }: {
  name: string; prefix: string;
  /** The file that the run writes. */
  file: string;
  /** The recipes by the names of the run's inputs; `script` is the one that runs. */
  recipes: Record<string, string> & { script: string };
  /** The run's arguments. */
  options: Record<string, string | number>;
  /** Where the run's observations have the pieces. */
  pieces: string;
  /** The share of the picture's height under which the next level is drawn. */
  sizes: readonly number[];
  /** What else the descriptor says, from the observations. */
  says: (observations: Json) => Json;
  provenance: string;
}) {
  return async ({ outDir, log }: { outDir: string; log: (line: string) => void }) => {
    const root = path.resolve(outDir);
    await mkdir(root, { recursive: true });
    const recipes = await Promise.all(Object.entries(files).map(async ([input, file]) => ({ input, file, ...await readKitRecipe(path.join(import.meta.dirname, "recipes"), file) })));
    const { blenderVersion } = recipes.find(({ input }) => input === "script")!;
    const inputs = Object.fromEntries(recipes.map(({ input, file, sha256 }) => [input, { path: file, sha256 }])) as { script: BlenderSpecInput } & Record<string, BlenderSpecInput>;
    log("make the pieces in Blender");
    const part = await buildKitPart(root, {
      // The recipes export no tangents: the game makes the ones a relief needs, as for asset-tooling's own baked rocks.
      allowedValidatorWarnings: ["MESH_PRIMITIVE_GENERATED_TANGENT_SPACE"],
      workspace: path.join(root, path.basename(file, ".glb")), files: Object.fromEntries(recipes.map(({ file, bytes }) => [file, bytes])),
      spec: blenderScriptSpec({ assetId: `race.${name}`, inputs, blenderVersion, output: file, reproducibility: "approximate", arguments: { schemaVersion: 1, ...options } }),
    });
    const io = new NodeIO().registerExtensions([KHRTextureBasisu]);
    const { asset: whole } = await storeAssetObject(root, { bytes: await resolveAssetObject(root, part.asset), kind: "scene", mediaType: "model/gltf-binary" });
    const [delivered] = await ktx2Assets(root, name, [whole]);
    const document = (await io.readBinary(new Uint8Array(await resolveAssetObject(root, delivered!)))).setLogger(new Logger(Logger.Verbosity.WARN));

    const observations = part.observations as Json;
    const built: { key: string; variant: string; asset: AssetRef }[] = [], assets: Json[] = [];
    for (const [piece, facts] of Object.entries(observations[pieces] as unknown as Facts)) {
      const key = `${prefix}.${piece}`;
      const documents = await Promise.all(facts.triangles.map(async (_, level) => {
        const own = cloneDocument(document).setLogger(new Logger(Logger.Verbosity.WARN));
        for (const node of own.getRoot().listNodes()) if (node.getName() !== `${piece}/${level}`) node.dispose();
        await own.transform(prune());
        return own;
      }));
      const variants = documents.map((_, level) => (level === 0 ? "default" : `lod${level}`));
      for (const [level, own] of documents.entries()) {
        const { asset } = await storeAssetObject(root, { bytes: await io.writeBinary(own), kind: "scene", mediaType: "model/gltf-binary" });
        built.push({ key, variant: variants[level]!, asset });
      }
      const bounds = documentBounds(documents[0]!), size = [0, 1, 2].map((k) => bounds.max[k]! - bounds.min[k]!);
      assets.push({
        key, role: facts.kind, bounds, collision: "none", radius: facts.radius, high: facts.high,
        lods: {
          boundingSphere: { center: round3([0, 1, 2].map((k) => (bounds.min[k]! + bounds.max[k]!) / 2)), radius: round(Math.hypot(...size) / 2) },
          levels: documents.map((own, level) => ({ variant: variants[level]!, triangles: triangles(own), minScreenSize: sizes[level]! })),
        },
      });
    }
    const kind = `race-master-${prefix}-descriptor`;
    const descriptor = {
      schema: `${kind}-v1`, units: "metre", up: "+Y", handedness: "right", ...says(observations),
      lodSelection: { metric: "projected-bounding-sphere-height-fraction", rule: "Use the first level whose minScreenSize is at most the piece's projected bounding-sphere diameter divided by the viewport height." },
      assets,
    };
    const { asset: described } = await storeAssetObject(root, { bytes: Buffer.from(`${canonicalJson(descriptor as never)}\n`), kind, mediaType: "application/json" });
    const packed = await exportKitBundle(root, {
      tarName: `${name}.kit.tar`, log,
      invocation: {
        parameters: { profile: GLTF_RESOURCES_BUNDLE_PROFILE, assets: built.map(({ key, variant }, i) => ({ key, variant, ...(i === 0 ? { attachments: [{ name: kind }] } : {}) })) },
        inputs: { assets: built.map(({ asset }) => asset), attachments: [described] },
      },
    });
    return { ...packed, lineage: { blenderVersion, recipes: Object.fromEntries(recipes.map(({ file, sha256 }) => [`kits/recipes/${file}`, sha256])), provenance } };
  };
}
