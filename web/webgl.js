// Draws the game where a browser has no WebGPU: render-engine's WebGL 2 mirror owns the scene,
// and the HUD is painted on a canvas over it. The wasm calls these (src/gpu/webgl.rs); the
// engine's JavaScript and Three.js load only when it does.
let lane;

export async function start(canvas) {
  const hud = document.createElement("canvas");
  hud.style.pointerEvents = "none";
  hud.setAttribute("aria-hidden", "true");
  const [three, engine, world] = await Promise.all([
    import("./three/build/three.module.js"),
    import("./packages/three-lighting/dist/index.js"),
    import("./packages/three-lighting/dist/world-mirror.js"),
    document.fonts.load('600 18px "Barlow Semi Condensed"'),
  ]);
  const renderer = new three.WebGLRenderer({ canvas, powerPreference: "high-performance" });
  if (!renderer.extensions.has("EXT_color_buffer_float")) {
    throw new Error("render-engine requires WebGL 2 with floating-point render targets");
  }
  const mirror = new world.WorldMirror();
  const scene = new three.Scene();
  scene.add(mirror.root);
  lane = {
    three, engine, world, renderer, mirror, scene,
    luts: await engine.loadToneMappingLuts(),
    hud: hud.getContext("2d"),
    // The engine's `sceneCamera` sets no far plane, and Three's 2000 m would cut the sky off
    // (render-engine#690).
    camera: new three.PerspectiveCamera(60, 1, 0.25, 12_000),
  };
  canvas.after(hud);
}

export function grade(temperature, saturation, contrast) {
  const section = { saturation, contrast };
  lane.grade = { global: { temperature }, shadows: section, midtones: section, highlights: section };
}

/** The palette's pictures: sRGB rows, `width` across, each picture `wide` by `high`. */
export function pictures(pixels, width, wide, high) {
  const sheet = document.createElement("canvas");
  sheet.width = width;
  sheet.height = pixels.length / 4 / width;
  sheet.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(pixels), width), 0, 0);
  lane.pictures = { sheet, wide, high, columns: width / wide };
}

export function draw(commands, data, sceneJson, items, width, height) {
  const { renderer, mirror, camera, world, engine, scene } = lane;
  if (renderer.domElement.width !== width || renderer.domElement.height !== height) {
    renderer.setSize(width, height, false);
  }
  mirror.apply({ commands, data });
  const frame = JSON.parse(sceneJson);
  lane.lighting ??= new engine.Lighting(lane.luts, world.sceneLightingOptions(frame));
  const { lighting } = lane;
  world.sceneCamera(camera, frame, width / height);
  world.applyScene(lighting, frame);
  if (lane.grade) lighting.colorGrading = lane.grade;
  lighting.debandDither = true;
  lighting.render(renderer, scene, camera, null, width, height);
  paint(lane.hud, items, width, height);
}

// Linear light to a CSS channel.
function srgb(value) {
  return Math.round(255 * (value <= 0.0031308 ? 12.92 * value : 1.055 * value ** (1 / 2.4) - 0.055));
}

let painted = new Float32Array();

/** Paints ten floats an item: tag, x, y, width, height, radius, r, g, b, a. */
function paint(ctx, items, width, height) {
  const { canvas } = ctx;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  } else if (painted.length === items.length && painted.every((value, i) => value === items[i])) {
    return;
  }
  painted = items.slice();
  ctx.clearRect(0, 0, width, height);
  for (let i = 0; i < items.length; i += 10) {
    const [tag, x, y, w, h, radius, r, g, b, a] = items.subarray(i, i + 10);
    ctx.fillStyle = `rgb(${srgb(r)} ${srgb(g)} ${srgb(b)} / ${a})`;
    if (tag < 0) {
      ctx.font = `600 ${w}px "Barlow Semi Condensed"`;
      ctx.fillText(String.fromCodePoint(-tag), x, y);
    } else if (tag > 0) {
      const { sheet, wide, high, columns } = lane.pictures;
      ctx.globalAlpha = a;
      ctx.drawImage(sheet, ((tag - 1) % columns) * wide, Math.floor((tag - 1) / columns) * high, wide, high, x, y, w, h);
      ctx.globalAlpha = 1;
    } else {
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, radius);
      ctx.fill();
    }
  }
}
