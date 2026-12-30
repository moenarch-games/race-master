//! The page's bridge to render-engine's WebGL 2 `WorldMirror` (`web/webgl.js`). The mirror owns
//! the scene; the page paints the UI items over it in frame pixels.

use crate::ui::Item;
use render_engine::grading::ColorGrading;
use render_engine::renderer::ViewSettings;
use render_engine::{scene::Scene, world::World};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./webgl.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub async fn start(canvas: JsValue) -> Result<JsValue, JsValue>;
    pub fn pictures(pixels: &[u8], width: u32, wide: u32, high: u32);
    #[wasm_bindgen(catch)]
    fn draw(
        commands: &str,
        data: &[u8],
        scene: &str,
        ui: &[f32],
        width: u32,
        height: u32,
    ) -> Result<(), JsValue>;
}

pub fn error(reason: JsValue) -> String {
    format!("WebGL 2: {}", js_sys::Error::from(reason).to_string())
}

/// The reused packing buffer of the UI items, and how the frames are graded.
#[derive(Default)]
pub struct Hud(Vec<f32>, pub ColorGrading);

#[allow(clippy::cast_precision_loss)]
pub fn render(
    hud: &mut Hud,
    world: &mut World,
    scene: &Scene,
    ui: &[Item],
    size: (u32, u32),
) -> Result<(), String> {
    let view = ViewSettings {
        color_grading: hud.1,
        deband_dither: true,
        ..ViewSettings::default()
    };
    let changes = world.mirror_frame(scene, &view, &[]);
    // Ten floats an item: a negative tag is a glyph's character, zero a filled rectangle, and
    // a positive one a picture's number and one.
    hud.0.clear();
    for &item in ui {
        let (tag, at, extent, radius, color) = match item {
            Item::Glyph {
                pen,
                character,
                size,
                color,
            } => (
                -(character as u32 as f32),
                pen,
                render_engine::glam::Vec2::splat(size),
                0.0,
                color,
            ),
            Item::Rect {
                position,
                size,
                radius,
                color,
            } => (0.0, position, size, radius, color),
            Item::Picture {
                position,
                size,
                index,
                alpha,
            } => {
                let white = render_engine::glam::Vec4::new(1.0, 1.0, 1.0, alpha);
                ((index + 1) as f32, position, size, 0.0, white)
            }
        };
        hud.0.extend([
            tag, at.x, at.y, extent.x, extent.y, radius, color.x, color.y, color.z, color.w,
        ]);
    }
    draw(
        &changes.commands,
        &changes.data.contiguous(),
        &render_engine::mirror::scene_json(scene),
        &hud.0,
        size.0,
        size.1,
    )
    .map_err(error)
}
