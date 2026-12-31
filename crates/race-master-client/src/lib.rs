//! The game's client: one crate for the native window and the browser page. [`game`] plays runs and
//! shows them; [`app`] gives it a window, [`run`] also offscreen frames for captures.

/// What the game is called, wherever the client shows it.
pub const NAME: &str = "Race Master";

mod app;
mod audio;
mod bent;
mod build;
mod camera;
mod controls;
mod effects;
mod exchange;
mod game;
mod gamepad;
mod gpu;
mod hud;
mod kit;
mod land;
mod marks;
mod models;
#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
mod palette;
mod pictures;
mod prepare;
mod records;
mod rocks;
mod scatter;
mod sea;
mod settings;
mod shape;
mod share;
mod shelf;
mod stage;
mod store;
mod telling;
mod tours;
mod trackside;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web;

use winit::event_loop::EventLoop;

/// Opens the window (or the page's canvas) and plays until it closes; with `--frames` it plays
/// offscreen instead.
///
/// # Panics
///
/// If the platform has no event loop.
pub fn run() {
    #[cfg(not(target_arch = "wasm32"))]
    let options = match offscreen::Args::parse(std::env::args().skip(1)) {
        Ok(args) if args.frames.is_some() => {
            if let Err(error) = offscreen::run(&args) {
                fail(&error);
                std::process::exit(1);
            }
            return;
        }
        Ok(args) => args.options,
        Err(error) => {
            fail(&error);
            std::process::exit(2);
        }
    };
    #[cfg(target_arch = "wasm32")]
    let options = game::Options::read(web::query);
    let event_loop = EventLoop::<app::GpuReady>::with_user_event()
        .build()
        .expect("an event loop");
    #[allow(unused_mut)]
    let mut app = app::App::new(event_loop.create_proxy(), options);
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = event_loop.run_app(&mut app) {
        fail(&error.to_string());
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
    }
}

/// A seed from the clock, for a player who wants any track.
fn any_seed() -> u32 {
    let now = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .unwrap_or_default();
    now.subsec_micros()
        .wrapping_mul(7)
        .wrapping_add(u32::try_from(now.as_secs() % 86_400).unwrap_or(0))
        % 1_000_000
}

fn log(message: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&message.into());
}

/// A fatal error: logged, and shown on the page in the browser.
fn fail(message: &str) {
    log(message);
    #[cfg(target_arch = "wasm32")]
    web::show_error(message);
}
