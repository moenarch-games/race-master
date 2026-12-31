// Opens the built page (or --url) in headless Chromium, drives off by the keyboard, starts over, goes
// to another view and through the menu, lets the machine driver bring a track to the finish, builds a
// track piece by piece, drives it, opens it again from its link and from the list, sends a run as a
// challenge and beats it, goes to the track of the day, starts a track in each land and compares what it
// draws with a small picture of that land (scripts/lands), and saves pictures.
//
//   scripts/build-web.sh && node scripts/check-web.mjs OUT [--url URL] [--renderer webgl2]
//
// Needs Playwright: `npm install --no-save playwright`, or its path in PLAYWRIGHT. Chromium draws
// with its software renderer, a second or more a frame: this takes some minutes and shows that the
// page loads, draws and plays, not how fast. The page is told to play as many ticks a frame as the
// frame took, and a step fails when the clock stands still or has run long past when the step should
// have come, never because the machine is slow.
import { createServer } from "node:http";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT ?? "playwright");
const [out, ...rest] = process.argv.slice(2);
const option = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : undefined);
if (!out) {
  console.error("usage: node scripts/check-web.mjs OUT [--url URL] [--renderer webgl2]");
  process.exit(2);
}
await mkdir(out, { recursive: true });

const root = path.resolve(import.meta.dirname, "../web/dist");
const types = { ".css": "text/css", ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = createServer(async (request, response) => {
  const name = new URL(request.url, "http://localhost").pathname;
  const file = path.join(root, name === "/" ? "index.html" : name);
  const body = file.startsWith(root + path.sep) && (await readFile(file).catch(() => null));
  if (!body) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
  response.end(body);
});
let url = option("--url");
if (!url) {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
}
const base = `${url}?renderer=${option("--renderer") ?? "webgl2"}&catchup=5`;

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
const problems = [];
page.on("console", (m) => {
  console.log(`[${m.type()}] ${m.text()}`);
  if (m.type() === "error") problems.push(m.text());
});
page.on("pageerror", (error) => {
  if (!String(error).includes("Using exceptions for control flow")) problems.push(String(error));
});
page.on("requestfailed", (request) => problems.push(`failed: ${request.url()}`));
page.on("response", (r) => r.status() >= 400 && problems.push(`${r.status()}: ${r.url()}`));

const state = () => page.evaluate(() => JSON.parse(window.game ?? "null"));
// Waits for `test`: `STILL` is how long the page may show no new state.
const STILL = 180_000;
const until = async (what, test, most = 600_000) => {
  const from = Date.now();
  let [last, moved] = ["", Date.now()];
  for (;;) {
    const now = await state().catch(() => null);
    if (now && test(now)) return now;
    const seen = JSON.stringify([now?.ticks, now?.preparing, now?.frame_ms]);
    if (now && seen !== last) [last, moved] = [seen, Date.now()];
    const failed = await page.locator("body[data-failed] #note").textContent({ timeout: 100 }).catch(() => null);
    if (failed) throw new Error(failed);
    const describe = () => `${what}; ${JSON.stringify({ ...now, buttons: undefined })}`;
    if (Date.now() - moved > STILL) throw new Error(`the page stands still: ${describe()}`);
    if (Date.now() - from > most) throw new Error(`did not come: ${describe()}`);
    await page.waitForTimeout(100);
  }
};
// The number a piece has in the palette's buttons.
const { pieces } = JSON.parse(await readFile(path.join(root, "../../crates/race-master-sim/src/pieces.json"), "utf8"));
const lay = async (id, count) => {
  await press(`Tile(${pieces.findIndex((piece) => piece.id === id)})`);
  await until(`${id} in the hand`, (s) => s.building.ghost?.piece === id && s.building.ghost.joined);
  await page.keyboard.press("Space", { delay: 20 });
  return until(`${id} on the track`, (s) => s.building.pieces === count);
};
const picture = (name) => page.screenshot({ path: path.join(out, `${name}.png`), timeout: 120_000 });
// A picture's 32 by 18 mean colours; written to `file` too if one is named.
const small = async (png, file) => {
  const data = `data:image/png;base64,${png.toString("base64")}`;
  const [texels, tiny] = await page.evaluate(async (data) => {
    const image = new Image();
    image.src = data;
    await image.decode();
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [32, 18];
    const context = canvas.getContext("2d");
    context.imageSmoothingQuality = "high";
    context.drawImage(image, 0, 0, 32, 18);
    return [Array.from(context.getImageData(0, 0, 32, 18).data), canvas.toDataURL("image/png")];
  }, data);
  if (file) await writeFile(file, Buffer.from(tiny.split(",")[1], "base64"));
  return texels;
};
// How far apart two of them are on average, of 255.
const apart = (a, b) => a.reduce((sum, value, i) => sum + Math.abs(value - b[i]), 0) / (a.length * 0.75);
const press = async (button) => {
  const at = (await until(`the button ${button}`, (s) => s.buttons[button])).buttons[button];
  await page.mouse.click(...at, { delay: 20 });
};
const told = (s) => JSON.stringify({ ...s, buttons: undefined, code: undefined });
// Where the browser does not let the page write to the clipboard, the page shows the link instead.
page.on("dialog", (dialog) => dialog.dismiss());

try {
  const start = Date.now();
  await page.goto(base);
  const loaded = await until("the start line", (s) => s.track && s.preparing === null);
  console.log(`on the start line after ${Date.now() - start} ms:`, told(loaded));
  await picture("start");
  if (loaded.started || loaded.ticks !== 0) throw new Error("the clock runs before the start");

  // The first stretch, by the keyboard.
  await page.keyboard.down("ArrowUp");
  const off = await until("driving off", (s) => s.started && s.speed > 25);
  await page.keyboard.down("ArrowRight");
  await until("steering", (s) => s.ticks > off.ticks + 20);
  await page.keyboard.up("ArrowRight");
  await page.keyboard.press("KeyC", { delay: 20 });
  const driven = await until("the other view", (s) => s.camera === "bonnet");
  console.log("driving:", told(driven));
  await page.keyboard.up("ArrowUp");
  await picture("driving");
  await page.keyboard.press("KeyR", { delay: 20 });
  await until("the start line again", (s) => !s.started && s.ticks === 0);
  await page.keyboard.press("KeyC", { delay: 20 });

  // The menu, and another track of the series.
  await page.keyboard.press("Escape", { delay: 20 });
  await until("the menu", (s) => s.menu === "Tracks");
  await picture("menu");
  // The second tour is closed until every track of the first has a medal, or an option opens all.
  await press("Series(3)");
  await until("why it is closed", (s) => s.menu === "Tracks" && s.notice?.includes("opens Breakwaters"));
  await press("Tab(Options)");
  await press("Open");
  await picture("options");
  await press("Tab(Tracks)");
  await press("Series(3)");
  const open = await until("a track of the second tour", (s) => s.track !== loaded.track && s.preparing === null);
  if (!page.url().includes("track=4")) throw new Error(`the address is ${page.url()}`);
  await page.keyboard.press("Escape", { delay: 20 });
  await until("the menu", (s) => s.menu === "Tracks");
  await press("Series(1)");
  const second = await until("the second track", (s) => s.track !== open.track && s.preparing === null);
  if (!page.url().includes("track=2")) throw new Error(`the address is ${page.url()}`);
  console.log("the second track:", told(second));

  // A whole run by the machine driver, by the same controls as a player's.
  await page.goto(`${base}&track=1&drive=gold`);
  const done = await until("the finish", (s) => s.finished !== null && s.finished !== undefined);
  console.log("finished:", told(done));
  await picture("finish");
  if (done.finished !== done.medals[2]) throw new Error(`gold drives ${done.medals[2]}, here ${done.finished}`);
  if (done.medal !== 3) throw new Error(`medal ${done.medal}`);

  // The pilot is faster still, and the game says where the time against the ghost was won.
  await page.goto(`${base}&track=1&drive=pilot`);
  const over = await until("the pilot's finish", (s) => s.finished && s.pilot);
  console.log("the pilot:", told(over));
  await picture("pilot");
  if (over.finished !== over.pilot || over.medal !== 4) throw new Error(`the pilot drives ${over.pilot}, here ${over.finished}`);
  if (!(over.pilot < done.finished)) throw new Error(`the pilot is no faster than gold: ${over.pilot}`);
  if (!over.told?.[0]?.[1] || over.told[0][0] >= 0) throw new Error(`nothing is told of the time won: ${JSON.stringify(over.told)}`);

  // A track from a seed.
  await page.goto(`${base}&seed=4711&level=2`);
  const seed = await until("a track from a seed", (s) => s.track && s.preparing === null);
  console.log("from a seed:", told(seed));
  await picture("seed");

  // A track is built: a start is there, and every piece offers itself at the open end.
  await page.goto(`${base}&build=new`);
  await until("the editor", (s) => s.mode === "build" && s.building.pieces === 1);
  let count = 1;
  for (const id of ["boost", "straight-2", "loop-r", "straight-2", "jump-1"]) {
    count += 1;
    const laid = await lay(id, count);
    console.log(`${id}: laid in ${laid.edit_ms.toFixed(1)} ms`);
  }
  await picture("building");
  // Half built, it can be driven already, and one key leads back.
  await page.keyboard.press("KeyB", { delay: 20 });
  const tried = await until("driving the unfinished track", (s) => s.mode === "drive" && s.length > 300);
  console.log(`driving after ${tried.drive_ms.toFixed(1)} ms`);
  await page.keyboard.down("ArrowUp");
  await until("moving", (s) => s.started && s.speed > 15);
  await page.keyboard.up("ArrowUp");
  await picture("trying");
  await page.keyboard.press("KeyB", { delay: 20 });
  await until("the editor again", (s) => s.mode === "build" && s.building.pieces === count);
  // Backspace and undo, then the finish.
  await page.keyboard.press("Backspace", { delay: 20 });
  await until("one piece less", (s) => s.building.pieces === count - 1);
  await page.keyboard.press("KeyZ", { delay: 20 });
  await until("the piece again", (s) => s.building.pieces === count);
  await lay("finish", count + 1);
  const built = await until("the drivers' times", (s) => s.building.ready && s.building.medals);
  console.log("built:", JSON.stringify(built.building));
  await picture("built");
  await press("Share");
  const { link, code } = (await until("the link", (s) => s.building.link)).building;
  console.log(`a link of ${link.length} characters`);

  // Somebody else opens the link, and a driver comes to the finish in the time the builder saw.
  await page.goto("about:blank");
  await page.goto(`${base}&drive=gold${new URL(link).hash}`);
  const opened = await until("the track from the link", (s) => s.track && s.preparing === null);
  if (opened.code !== code) throw new Error(`the link carries ${opened.code}, not ${code}`);
  const run = await until("its finish", (s) => s.finished && s.medals);
  if (run.finished !== built.building.medals[2]) throw new Error(`${run.finished} against ${built.building.medals}`);
  if (run.track !== built.building.name) throw new Error(`it is called ${run.track}`);
  await picture("sent");

  // The builder's own list has it too.
  await page.goto("about:blank");
  await page.goto(`${base}&own=1`);
  const own = await until("the own track", (s) => s.track === built.building.name && s.length);
  if (own.code !== code) throw new Error("the shelf has another track");
  await page.keyboard.press("Escape", { delay: 20 });
  await press("Tab(Build)");
  await until("the list", (s) => s.buttons["Own(1)"]);
  await picture("list");

  // A short track is driven by hand, held at the start by the brake while the clock runs, and its run sent as a challenge.
  await page.goto("about:blank");
  await page.goto(`${base}&build=new`);
  await until("the editor", (s) => s.mode === "build" && s.building.pieces === 1);
  await lay("straight-2", 2);
  await lay("finish", 3);
  await page.keyboard.press("KeyB", { delay: 20 });
  await until("driving the short track", (s) => s.mode === "drive" && s.length > 60);
  // One frame of a slow machine holds the whole drive: a pause on the way could begin and end between two pictures.
  await page.keyboard.down("ArrowDown");
  await page.keyboard.down("ArrowUp");
  await until("the clock under the brake", (s) => s.ticks > 150);
  await page.keyboard.up("ArrowDown");
  const slow = await until("the slow finish", (s) => s.finished);
  await page.keyboard.up("ArrowUp");
  await press("Challenge");
  const challenge = (await until("the challenge", (s) => s.link?.includes("beat=1"))).link;
  console.log(`a challenge of ${challenge.length} characters, ${slow.finished} to beat`);

  // Whoever opens it has the run beside them, and beats it without the brake.
  await page.goto("about:blank");
  await page.goto(`${base}${new URL(challenge).hash}`);
  await until("the challenger", (s) => s.preparing === null && s.ghosts?.[0]?.[0] === "The challenger");
  await picture("challenge");
  await page.keyboard.down("ArrowUp");
  const fast = await until("the fast finish", (s) => s.finished);
  await page.keyboard.up("ArrowUp");
  console.log(`beaten in ${fast.finished}:`, JSON.stringify(fast.news));
  if (!(fast.finished < slow.finished)) throw new Error(`${fast.finished} against ${slow.finished}`);
  const [won, all] = fast.duels;
  if (won !== 1 || all !== 1 || !fast.news[0].includes("won")) throw new Error(`not won: ${told(fast)}`);
  await picture("challenge-won");

  // The track of the day is in the menu, and its address names the day.
  await page.keyboard.press("Escape", { delay: 20 });
  await press("Day");
  const day = await until("the track of the day", (s) => s.track?.startsWith("Track of ") && s.preparing === null);
  const named = new URL(page.url()).searchParams.get("day");
  if (!/^\d{4}-\d\d-\d\d$/.test(named)) throw new Error(`the address is ${page.url()}`);
  await page.keyboard.press("Escape", { delay: 20 });
  await until("the menu", (s) => s.menu === "Tracks");
  await picture("tours");
  await page.goto("about:blank");
  await page.goto(`${base}&day=${named}`);
  const again = await until("the same track from its address", (s) => s.track && s.preparing === null);
  if (again.code !== day.code) throw new Error("the day's address leads to another track");

  // Every land is there, and looks like itself: its small picture lies nearer than any other's. Those of
  // this run are beside the large ones, to take the places of the old after a change of the looks.
  const lands = { sea: 1, canyon: 4, snow: 6 };
  const known = {};
  for (const land of Object.keys(lands)) {
    known[land] = await small(await readFile(path.join(import.meta.dirname, `lands/${land}.png`)));
  }
  for (const [land, track] of Object.entries(lands)) {
    await page.goto("about:blank");
    const from = Date.now();
    await page.goto(`${base}&track=${track}`);
    const there = await until(`the ${land}`, (s) => s.track && s.preparing === null && s.ticks === 0);
    if (there.land !== land) throw new Error(`track ${track} lies in ${there.land}: ${there.notice}`);
    console.log(`in the ${land} after ${Date.now() - from} ms`);
    const seen = await small(await picture(`land-${land}`), path.join(out, `lands-${land}.png`));
    const away = Object.fromEntries(Object.entries(known).map(([name, other]) => [name, apart(seen, other)]));
    console.log(`the ${land} against the known lands:`, JSON.stringify(away));
    const nearest = Object.keys(away).sort((a, b) => away[a] - away[b])[0];
    if (nearest !== land || away[land] > 14) problems.push(`the ${land} does not look like itself: ${JSON.stringify(away)}`);
  }

  // Two real clients on the same display. Pairing is covered against the real service upstream.
  await page.goto(new URL("./split.html?renderer=webgl2&track=1", page.url()).href);
  const startBoth = page.getByRole("button", { name: "Start together" });
  await startBoth.click({ timeout: STILL });
  const views = () => page.evaluate(() => Array.from(document.querySelectorAll("iframe"),
    frame => JSON.parse(frame.contentWindow.game)));
  const both = await views();
  if (both.length !== 2 || both[0].track !== both[1].track) throw new Error("split scenarios differ");
  await page.keyboard.down("KeyW");
  await page.keyboard.press("KeyK");
  await page.waitForFunction(() => {
    const [one, two] = Array.from(document.querySelectorAll("iframe"), frame => JSON.parse(frame.contentWindow.game));
    return one.started && two.camera === "bonnet";
  }, undefined, { timeout: STILL });
  await page.keyboard.up("KeyW");
  const [one, two] = await views();
  if (two.started || one.camera === "bonnet") throw new Error("split input crossed seats");
  await page.getByRole("button", { name: "Pause both" }).click({ timeout: STILL });
  await picture("split");
} catch (error) {
  problems.push(String(error));
  await picture("failed").catch(() => {});
} finally {
  await browser.close();
  server.close();
}
if (problems.length) {
  console.error("problems:\n" + problems.join("\n"));
  process.exit(1);
}
console.log("ok");
