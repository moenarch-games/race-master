// Race Master's sounds (kits/race-master-sounds.md): that each recording is pinned, and a real build with FFmpeg.
import test from "node:test";
import { RACE_MASTER_SOUNDS } from "../race-master-sounds.ts";
import { assertBundleBuild, assertRecipeCatalog, buildSkipReason } from "../../../asset-tooling/test/sound-bundle-checks.ts";

test("each cue has its own name, and each recording is pinned", () => assertRecipeCatalog(RACE_MASTER_SOUNDS));

test("the build packs a verified, repeatable bundle", { skip: await buildSkipReason(RACE_MASTER_SOUNDS), timeout: 300_000 }, async () => {
  await assertBundleBuild(RACE_MASTER_SOUNDS);
});
