// Build what stands beside Race Master's tracks (kits/trackside.md): stands with a crowd, floodlights, flags, boards, tyre walls,
// marshals' towers, a video wall and balloons.
//   ASSET_TOOLING_BLENDER=<blender> bun kits/trackside.ts
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { levels } from "./levels.ts";

await runGameKit({
  repository: path.resolve(import.meta.dirname, ".."), name: "trackside", budget: { materials: 1, textureMemoryMB: 0.1, downloadMB: 6, maxTriangles: 26000, maxDrawCalls: 1 },
  build: levels({
    name: "trackside", prefix: "side", file: "trackside.glb", recipes: { script: "trackside.py" }, options: {}, pieces: "pieces", sizes: [0.42, 0.12, 0],
    says: () => ({ origin: "in the middle, on the ground; it looks to +Z, where the road is" }), provenance: "original: built by the recipe from numbers and seeds",
  }),
});
