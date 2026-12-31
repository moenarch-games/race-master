// The CC0 sound set for Race Master (kits/race-master-sounds.md), as a sound bundle recipe (asset-tooling's docs/sound-bundles.md): a recorded
// racing engine in fourteen looping notes, tyres on tarmac and dirt, and steel-drum signals. The engine's notes are those
// of the generated tones it replaces (52 to 236 Hz, Race Master's crates/race-master-client/src/audio.rs), so the game
// steps through them as before. One clip holds the whole chord of a split and of a finish, where the tones needed
// two and three cues.
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { FILES, gameSounds, jingle, loops, metalWood, own, sfx2 } from "asset-tooling/sound-library.ts";
import { buildSoundBundle } from "asset-tooling/sound-bundle-build.ts";
import { kenneyImpact as impact, kenneySciFi as sciFi, oneShot as one, SOUND_RULES, type SoundCue } from "asset-tooling/sound-bundle.ts";

/** The engine's notes, as the game numbers them. */
export const ENGINE_NOTES = 14;
const LOWEST = 52, HIGHEST = 236;
export const engineNote = (index: number) => LOWEST * (HIGHEST / LOWEST) ** (index / (ENGINE_NOTES - 1));

/** The cue of a note: `engine.A` is the lowest. */
export const engineKind = (index: number) => `engine.${String.fromCharCode(65 + index)}`;

/** The top loop of the recording, whose lowest note is about 76.3 Hz, and how much of it is there. */
const TOP = { source: FILES.racingEngine, hz: 76.3, lengthMs: 629 };

const loop = { ...own, priority: 60, maxVoices: 1 };

const engine: SoundCue[] = Array.from({ length: ENGINE_NOTES }, (_, index) => {
  const hz = engineNote(index), rate = Math.round((hz / TOP.hz) * 1000) / 1000, wave = 1000 / (TOP.hz * rate);
  const crossfadeMs = 12;
  // Whole waves, or the loop would stumble where it closes; one is kept back for the crossfade and the zero crossing.
  const waves = Math.floor((TOP.lengthMs / rate - 2 - crossfadeMs) / wave) - 1;
  return {
    kind: engineKind(index), event: `the engine turns at about ${Math.round(hz)} Hz`, sound: "racing engine under load", ...loop,
    gainDb: -22, durationMs: [100, 1000], loop: { fadeMs: 90 },
    clips: [{ id: `${engineKind(index).toLowerCase()}.1`, layers: [{ source: TOP.source, rate }], loop: { regionMs: [2, 2 + waves * wave], crossfadeMs } }],
  };
});

export const RACE_MASTER_SOUNDS = gameSounds({
  release: "race-master-sounds",
  recipeSource: "kits/race-master-sounds.ts", recipeRoot: path.join(import.meta.dirname, ".."),
  rules: SOUND_RULES,
  cues: [
    ...engine,
    {
      kind: "car.wind", event: "the car is fast", sound: "rush of air", ...loop, gainDb: -25, durationMs: [3000, 7000], loop: { fadeMs: 500 },
      clips: [{ id: "car.wind.1", layers: [{ source: loops("noise_01") }], loop: { regionMs: [100, 6300], crossfadeMs: 600 } }],
    },
    {
      kind: "car.skid", event: "the tyres scrub over tarmac", sound: "tyres squealing", ...loop, gainDb: -28, durationMs: [1000, 3000], loop: { fadeMs: 120 },
      clips: [{ id: "car.skid.1", layers: [{ source: FILES.tyreSqueal, regionMs: [10_900, 13_500] }], loop: { regionMs: [50, 2150], crossfadeMs: 300 } }],
    },
    {
      kind: "car.gravel", event: "the tyres scrub over dirt", sound: "tyres on loose gravel", ...loop, gainDb: -12, durationMs: [3000, 7000], loop: { fadeMs: 120 },
      clips: [{ id: "car.gravel.1", layers: [{ source: FILES.gravelDrive, regionMs: [9000, 15_000] }], loop: { regionMs: [100, 5100], crossfadeMs: 500 } }],
    },
    {
      kind: "car.land", event: "the car landed", sound: "tyres and springs taking the weight", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0.02, gainDb: -4, durationMs: [100, 450],
      clips: [
        { id: "car.land.1", layers: [{ source: impact("impactSoft_heavy_000"), rate: 0.6, gain: [2, 3] }, { source: impact("impactPlate_medium_000"), rate: 0.7, gain: [1, 5] }] },
        { id: "car.land.2", layers: [{ source: impact("impactSoft_heavy_002"), rate: 0.6, gain: [2, 3] }, { source: impact("impactPlate_medium_000"), rate: 0.75, gain: [1, 5] }] },
      ],
    },
    {
      kind: "car.hit", event: "the car hit something hard", sound: "bodywork crunching", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0.02, gainDb: -5, durationMs: [100, 500],
      clips: [
        { id: "car.hit.1", layers: [{ source: metalWood("metal_slam_01"), rate: 0.85, gain: [2, 3] }, { source: impact("impactPunch_heavy_000"), rate: 0.7, gain: [1, 3] }] },
        { id: "car.hit.2", layers: [{ source: metalWood("metal_sheet_06"), rate: 0.8, gain: [2, 3] }, { source: impact("impactPunch_heavy_001"), rate: 0.7, gain: [1, 3] }] },
      ],
    },
    {
      kind: "track.pad", event: "the car drove over a boost pad", sound: "a thruster's kick", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0.02, gainDb: -13, durationMs: [200, 700], fades: { fadeInMs: 10, cutFadeOutMs: 400 },
      clips: [{ id: "track.pad.1", layers: [{ source: sciFi("thrusterFire_002"), regionMs: [300, 1000], gain: [1, 2] }, { source: sfx2("air_02"), rate: 0.8, gain: [1, 3] }] }],
    },
    {
      kind: "race.go", event: "the clock started", sound: "bright steel chord", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0, gainDb: -11, durationMs: [100, 500],
      clips: [one("race.go.1", jingle("STEEL08"))],
    },
    {
      kind: "race.split", event: "a split was passed", sound: "two rising steel notes", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0, gainDb: -8, durationMs: [200, 950],
      clips: [one("race.split.1", jingle("STEEL00"))],
    },
    {
      kind: "race.back", event: "the car was put back", sound: "two falling steel notes", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0, gainDb: -10, durationMs: [200, 900],
      clips: [one("race.back.1", jingle("STEEL06"))],
    },
    {
      kind: "race.miss", event: "a gate was missed", sound: "steel notes stepping down", ...own,
      maxVoices: 2, cooldownMs: 60, pitchJitter: 0, gainDb: -14, durationMs: [300, 1100],
      clips: [one("race.miss.1", jingle("STEEL07"))],
    },
    {
      kind: "race.won", event: "the finish", sound: "rising steel-drum flourish", ...own,
      priority: 80, maxVoices: 1, cooldownMs: 60, pitchJitter: 0, gainDb: -6, durationMs: [500, 2200],
      clips: [one("race.won.1", jingle("STEEL02"))],
    },
  ],
});

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: RACE_MASTER_SOUNDS.release, build: (options) => buildSoundBundle(RACE_MASTER_SOUNDS, options) });
