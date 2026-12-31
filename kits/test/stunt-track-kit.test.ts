// The stunt-track kit (kits/stunt-track-kit.md): the recipe builds a verified gltf-resources-v1 bundle on one atlas, and what
// it draws of a piece of track is what the descriptor says a car stands on: every join is one and the same edge.
// The build skips unless ASSET_TOOLING_BLENDER names a Blender.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, readdir, rm } from "node:fs/promises";
import type { Document } from "asset-tooling/gltf.ts";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE, readAssetBundleAttachment, verifyAssetBundle } from "asset-tooling/asset-bundle.ts";
import { kitBudget, kitBudgetViolations, kitCost } from "asset-tooling/game-kit.ts";
import {
  BUDGET, STUNT_TRACK_CAR, STUNT_TRACK_DESCRIPTOR_ATTACHMENT, STUNT_TRACK_MATERIAL, STUNT_TRACK_SKINS, buildStuntTrackKit, collisionMesh, createStuntTrackSpec, roadSurface,
  shines, stuntTrackKey, type TrackPiece,
} from "../stunt-track-kit.ts";

type Vec3 = [number, number, number];
const near = (actual: number, wanted: number, within: number, what: string) => assert.ok(Math.abs(actual - wanted) <= within, `${what}: ${actual}, not ${wanted}`);

const FLAT: TrackPiece = {
  id: "flat", enters: "flat", leaves: "flat", turn: 0, deck: [[0, 1]], dirt: true, rails: true, gate: null, pads: [], blocks: [], length: 32, exit: [0, 0, 2], cells: [],
  frames: [[0, 0, 0, 0, 0, 0, -1, 0, 1, 0, 7], [32, 0, 0, -32, 0, 0, -1, 0, 1, 0, 7]],
};

test("a spec runs the packaged recipe for exactly one family", () => {
  const input = (name: string) => ({ path: `${name}.py`, sha256: "a".repeat(64) });
  const spec = createStuntTrackSpec({ family: "bend-1-l", inputs: { script: input("stunt_track_kit") }, blenderVersion: "5.2.2" });
  assert.deepEqual(spec.parameters, { blenderVersion: "5.2.2", arguments: { schemaVersion: 1, family: "bend-1-l" } });
  assert.equal(spec.assetId, "stunt.bend-1-l");
});

test("only what shines counts as light", () => {
  assert.deepEqual(["car.light", "gate.check-light", "tower.light-lamp", "mark.join", "tower.light", "gate.check", "car.wheel"].map(shines), [true, true, true, true, false, false, false]);
});

test("a piece's collision mesh lies between its edges and looks up", () => {
  assert.deepEqual(roadSurface(FLAT), [[[[-7, 0, 0], [7, 0, 0]], [[-7, 0, -32], [7, 0, -32]]]]);
  const { positions, indices } = collisionMesh(FLAT);
  assert.equal(indices.length, 6);
  for (let i = 0; i < 6; i += 3) {
    const [a, b, c] = [0, 1, 2].map((k) => positions[indices[i + k]!]!) as [Vec3, Vec3, Vec3];
    assert.ok((b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]) > 0, "a triangle looks up");
  }
  // A jump's road stops at the lip and goes on at the landing.
  assert.equal(roadSurface({ ...FLAT, deck: [[0, 0.25], [0.5, 1]] }).length, 2);
});

/** The corners of a part, rounded to a tenth of a millimetre. */
function corners(document: Document, part: string): Vec3[] {
  const position = document.getRoot().listNodes().find((node) => node.getName() === part)!.getMesh()!.listPrimitives()[0]!.getAttribute("POSITION")!;
  return Array.from({ length: position.getCount() }, (_, i) => position.getElement(i, [0, 0, 0] as Vec3));
}

test("the recipe builds a verified kit whose road is what a car stands on", {
  skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)", timeout: 1_500_000,
}, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "stunt-track-kit-"));
  try {
    const built = await buildStuntTrackKit({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    const { manifest } = await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: GLTF_RESOURCES_BUNDLE_PROFILE });

    // One opaque material on three pages, inside the cost limit.
    const resources = await readdir(path.join(built.bundleDir, "resources"));
    assert.equal(resources.filter((name) => name.endsWith(".ktx2")).length, 3);
    const cost = await kitCost(built.bundleDir);
    assert.deepEqual(cost.materials, [STUNT_TRACK_MATERIAL]);
    assert.deepEqual(kitBudgetViolations(cost, kitBudget(BUDGET)), []);

    const descriptor = JSON.parse((await readAssetBundleAttachment(built.bundleDir, manifest, built.described, "default", STUNT_TRACK_DESCRIPTOR_ATTACHMENT)).toString("utf8"));
    const assets = Object.fromEntries(descriptor.assets.map((asset: any) => [asset.key, asset]));
    assert.deepEqual([...new Set(manifest.assets.map((entry) => entry.key))].sort(), Object.keys(assets).sort());
    for (const [key, asset] of Object.entries<any>(assets)) {
      const levels = asset.lods.levels;
      for (let index = 1; index < levels.length; index += 1) assert.ok(levels[index].triangles * 2 <= levels[index - 1].triangles, `${key}: ${levels[index].variant} at least halves`);
      assert.equal(levels.at(-1).minScreenSize, 0);
    }

    // Every piece of track: the drawn road runs along the edges a wheel stands between, and fills the grid's edge at both ends.
    const pieces: TrackPiece[] = descriptor.track.pieces;
    assert.ok(pieces.length >= 40);
    const { half, cell, level: storey, joins } = descriptor.track;
    for (const piece of pieces) {
      const asset = assets[stuntTrackKey(`track.${piece.id}`)];
      assert.equal(asset.parts.dirt !== undefined, piece.dirt, `${piece.id} on dirt`);
      assert.equal(asset.parts.rail !== undefined, piece.rails, `${piece.id} with rails`);
      const surface = roadSurface(piece);
      const edges = surface.flat(2) as Vec3[];
      const onRoad = (point: Vec3) => {
        // On an edge of the surface, between two of its rows.
        let best = Infinity;
        for (const rows of surface) for (const side of [0, 1]) for (let row = 1; row < rows.length; row += 1) {
          const a = rows[row - 1]![side]!, b = rows[row]![side]!;
          const along = b.map((value, k) => value - a[k]!);
          const t = Math.min(1, Math.max(0, along.reduce((sum, value, k) => sum + value * (point[k]! - a[k]!), 0) / along.reduce((sum, value) => sum + value * value, 0)));
          best = Math.min(best, Math.hypot(...point.map((value, k) => value - a[k]! - t * along[k]!)));
        }
        return best;
      };
      const parts = built.documents[`track.${piece.id}/default`]!;
      for (const road of piece.dirt ? ["road", "dirt"] : ["road"]) {
        const drawn = corners(parts, road);
        // Between two frames a drawn point keeps the road's whole width, so in the tightest bend it lies 1.3 cm off the chord.
        for (const point of drawn) assert.ok(onRoad(point) < 0.015, `${piece.id}'s ${road} at ${point} is off the surface`);
        for (const edge of edges) assert.ok(drawn.some((point) => Math.hypot(...point.map((value, k) => value - edge[k]!)) < 2e-3), `${piece.id}'s ${road} reaches ${edge}`);
      }
      // The ends lie on the grid, level across and as wide as every other, so any piece meets any other whose join has its name.
      const last = piece.frames.at(-1)!;
      assert.deepEqual(last.slice(1, 4), [piece.exit[0] * cell / 2 + 0, piece.exit[1] * storey + 0, -piece.exit[2] * cell / 2 + 0], `${piece.id}'s exit`);
      for (const [frame, join] of [[piece.frames[0]!, piece.enters], [last, piece.leaves]] as const) {
        assert.equal(frame[10], half);
        near(frame[5]! / Math.hypot(frame[4]!, frame[6]!), joins[join], 1e-4, `${piece.id}'s ${join} join`);
        near(frame[4]! * frame[9]! - frame[6]! * frame[7]!, 0, 1e-4, `${piece.id} is level across`);
      }
      // At every level the girder and the rails end where the road does.
      for (const variant of asset.lods.levels.map((each: any) => each.variant)) {
        const document = built.documents[`track.${piece.id}/${variant}`]!;
        for (const part of document.getRoot().listNodes().map((node) => node.getName()).filter((name) => ["road", "girder"].includes(name))) {
          const found = corners(document, part);
          for (const edge of [surface[0]![0]!, surface.at(-1)!.at(-1)!].flat() as Vec3[]) assert.ok(found.some((point) => Math.hypot(...point.map((value, k) => value - edge[k]!)) < 2e-3), `${piece.id} ${variant}: ${part} meets the join at ${edge}`);
        }
      }
    }

    // The car is as wide as it stands, its wheels fit its hubs, and every skin is the same shape.
    const wheel = assets["stunt.car.wheel"].bounds;
    near(wheel.max[1], STUNT_TRACK_CAR.wheelRadius, 1e-3, "a wheel's radius");
    near(wheel.max[0] - wheel.min[0], STUNT_TRACK_CAR.wheelWidth, 0.02, "a wheel's width");
    const bodies = STUNT_TRACK_SKINS.map((skin) => assets[`stunt.car.body-${skin}`]);
    for (const body of bodies) {
      assert.deepEqual([body.bounds, body.triangles], [bodies[0].bounds, bodies[0].triangles]);
      assert.ok(body.bounds.min[1] > 0.1, "a car clears the road");
      assert.ok(body.bounds.max[2] - body.bounds.min[2] < 4.7 && body.bounds.max[0] < 1.1, "a car keeps its size");
    }
    // Gates leave the road free.
    for (const gate of ["check", "start", "finish"]) {
      const points = corners(built.documents[`gate.${gate}/default`]!, `gate.${gate}`);
      assert.ok(points.every(([x, y]) => Math.abs(x) > half || y > descriptor.track.gate || y < 0), `the ${gate} gate stands clear`);
    }
    // The editor's marks keep to the grid: a cell's edge, a storey, and a frame that leaves the road's end open.
    const bounds = (mark: string) => assets[`stunt.mark.${mark}`].bounds;
    assert.deepEqual([bounds("cell").min[0], bounds("cell").max[0], bounds("cell").min[2], bounds("cell").max[2]], [-cell / 2, cell / 2, -cell / 2, cell / 2]);
    assert.deepEqual([bounds("plumb").min[1], bounds("plumb").max[1]], [0, storey]);
    const frame = corners(built.documents["mark.join/default"]!, "mark.join");
    assert.ok(frame.every(([x, y]) => Math.abs(x) > half || y < 0 || y > 2.5), "the join's frame stands clear of the road");
    assert.ok(bounds("open").max[2] < 1, "the arrows lie ahead of the road's end");
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
});
