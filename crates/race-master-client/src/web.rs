//! The page around the canvas (`web/index.html`).

use wasm_bindgen::prelude::{JsValue, wasm_bindgen};
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        console_error_panic_hook::hook(info);
        show_error(&info.to_string());
    }));
    super::run();
}

/// What stands behind the `#` of the address, if it is a track somebody sent.
pub fn sent() -> Option<String> {
    let hash = web_sys::window()?.location().hash().ok()?;
    hash.contains("code=").then_some(hash)
}

/// The address without what is behind it.
pub fn page() -> Option<String> {
    let location = web_sys::window()?.location();
    Some(location.origin().ok()? + &location.pathname().ok()?)
}

/// A parameter of the page's address. `sent` is a track that came with it: behind the `#`, or as
/// links of older versions have it.
pub fn query(name: &str) -> Option<String> {
    if name == "sent" {
        let older = || query("code").map(|code| format!("code={code}"));
        return sent().or_else(older);
    }
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)
}

fn body() -> Option<web_sys::HtmlElement> {
    web_sys::window()?.document()?.body()
}

/// Puts what is driven into the page's address, so the link leads to it; `sent` goes
/// behind the `#`.
pub fn remember(parameters: &[(&str, String)], sent: Option<&str>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let search = window.location().search().unwrap_or_default();
    let (Ok(now), Ok(history)) = (
        web_sys::UrlSearchParams::new_with_str(&search),
        window.history(),
    ) else {
        return;
    };
    for name in ["track", "seed", "level", "code", "own", "build", "day"] {
        now.delete(name);
    }
    for (name, value) in parameters {
        now.set(name, value);
    }
    let address = format!("?{}{}", String::from(now.to_string()), sent.unwrap_or(""));
    let null = JsValue::NULL;
    let _ = history.replace_state_with_url(&null, "", Some(&address));
}

/// The archive of the models, which the page began to fetch before the program was there.
///
/// # Errors
///
/// If it did not arrive.
pub async fn kit() -> Result<Vec<u8>, String> {
    let failed = |error: JsValue| format!("the models did not arrive: {error:?}");
    let window = web_sys::window().ok_or("no window")?;
    let kit = js_sys::Reflect::get(&window, &"kit".into()).map_err(failed)?;
    let kit = JsFuture::from(js_sys::Promise::resolve(&kit));
    Ok(js_sys::Uint8Array::new(&kit.await.map_err(failed)?).to_vec())
}

/// The file of a biome, which the page fetches when a track first lies there.
///
/// # Errors
///
/// If it did not arrive.
pub async fn biome(id: &str) -> Result<Vec<u8>, String> {
    asked("biome", id).await
}

/// What the page's function of this name fetches.
async fn asked(function: &str, id: &str) -> Result<Vec<u8>, String> {
    let failed = |error: JsValue| format!("{error:?}");
    let window = web_sys::window().ok_or("no window")?;
    let ask = js_sys::Reflect::get(&window, &function.into()).map_err(failed)?;
    let ask: js_sys::Function = ask.into();
    let file = ask.call1(&window, &id.into()).map_err(failed)?;
    let file = JsFuture::from(js_sys::Promise::resolve(&file));
    Ok(js_sys::Uint8Array::new(&file.await.map_err(failed)?).to_vec())
}

/// One of the game's own kits, which the page fetches with a biome's file.
///
/// # Errors
///
/// If it did not arrive.
pub async fn own(id: &str) -> Result<Vec<u8>, String> {
    asked("own", id).await
}

/// The first frame is on its way: the page takes its loading note away.
pub fn ready() {
    if let Some(body) = body() {
        let _ = body.set_attribute("data-ready", "");
    }
}

/// Shows `message` instead of the game.
pub fn show_error(message: &str) {
    let note = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("note"));
    if let (Some(body), Some(note)) = (body(), note) {
        let _ = body.set_attribute("data-failed", "");
        note.set_text_content(Some(&format!("{} could not run: {message}", crate::NAME)));
    }
}

/// Puts the game's state on the page (`window.game`, JSON) for its checks.
pub fn publish(state: &str) {
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::set(&window, &"game".into(), &state.into());
    }
}

/// Both views load and draw while the split-screen host holds the clock at the start.
pub fn waiting() -> bool {
    web_sys::window()
        .and_then(|window| js_sys::Reflect::get(&window, &"splitWaiting".into()).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}
