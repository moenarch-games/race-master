import { splitScreen } from "./split-screen.js";

const params = new URLSearchParams(location.search);
const source = new URL("./index.html", location.href);
const track = Number(params.get("track"));
const seed = params.get("seed");
if (seed && /^\d{1,10}$/.test(seed) && Number(seed) <= 0xffffffff) {
  source.searchParams.set("seed", seed);
  source.searchParams.set("level", params.get("level") ?? "3");
} else {
  source.searchParams.set("track", String(Number.isInteger(track) && track >= 1 && track <= 10 ? track : 1));
}
if (params.get("renderer") === "webgl2") { source.searchParams.set("renderer", "webgl2"); }

splitScreen({
  maxPlayers: 4,
  tilt: { left: "ArrowLeft", right: "ArrowRight" },
  title: "Race Master · Fastest time",
  source,
  buttons: [
    { action: "ArrowLeft", label: "← Left", keys: ["KeyA", "ArrowLeft"] },
    { action: "ArrowRight", label: "Right →", keys: ["KeyD", "ArrowRight"] },
    { action: "ArrowDown", label: "Brake", keys: ["KeyS", "ArrowDown"] },
    { action: "ArrowUp", label: "Drive", keys: ["KeyW", "ArrowUp"] },
    { action: "Enter", label: "Checkpoint", keys: ["KeyF", "Enter"] },
    { action: "KeyR", label: "Restart", keys: ["KeyR", "Backspace"] },
    { action: "KeyC", label: "Camera", keys: ["KeyC", "KeyK"] },
    { action: "KeyG", label: "Ghost", keys: ["KeyG", "KeyL"] },
  ],
  read(view) {
    const raw = Reflect.get(view, "game");
    if (!raw) { return null; }
    const state = JSON.parse(raw);
    if (!state.track || state.preparing !== null) { return null; }
    if (state.finished !== null) {
      return { result: state.finished, status: (state.finished / state.ticks_per_second).toFixed(2) + " s" };
    }
    return { status: state.started ? "Racing" : "At the start" };
  },
});
