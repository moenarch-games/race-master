// Build the rocks of Race Master's lands (kits/rocks.md), a kit for each land: rocks-sea, rocks-canyon and rocks-snow.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/rocks.ts <sea|canyon|snow> [--textures half]
// One external.blender.script@1 run a land (kits/recipes/rocks.py, some ten minutes) shapes every rock from its seed, colours it and
// bakes both onto light meshes with one material.
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { levels } from "./levels.ts";

const land = ["sea", "canyon", "snow"].find((name) => name === process.argv[2]);
if (!land) {
  console.error("Usage: ASSET_TOOLING_BLENDER=<blender> bun kits/rocks.ts <sea|canyon|snow> [--textures full|half]");
  process.exit(2);
}
process.argv.splice(2, 1);
const name = `rocks-${land}`;
await runGameKit({
  repository: path.resolve(import.meta.dirname, ".."), name, budget: { materials: 1, textureMemoryMB: 12, downloadMB: 6, maxTriangles: 6000, maxDrawCalls: 1 },
  build: levels({
    name, prefix: "rock", file: "rocks.glb", recipes: { script: "rocks.py", formations: "formations.py", skins: "formation_skins.py" },
    options: { land, texture: 2048, voxel: 0.2, samples: 24 }, pieces: "rocks", sizes: [0.34, 0.10, 0],
    says: ({ sheetMetres }) => ({ land, sheetMetres, origin: "in the middle, on the ground or the sea; a rock goes on under it" }),
    provenance: "original: shaped and coloured by the recipes from seeds",
  }),
});
