//! The window (or the page's canvas): it feeds the pointer and keys to the [`Game`] and
//! draws a frame whenever the display wants one.

use crate::audio::Sounds;
use crate::game::{Game, Options, Press};
use crate::gpu::Gpu;
use render_engine::glam::Vec2;
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{Key, PhysicalKey};
use winit::window::{Window, WindowId};

/// The GPU, and the archive of the models.
pub type GpuReady = Result<(Gpu, Vec<u8>), String>;

pub struct App {
    proxy: EventLoopProxy<GpuReady>,
    window: Option<Arc<Window>>,
    /// The GPU comes later in a browser.
    playing: Option<(Gpu, Game)>,
    options: Options,
    pointer: Vec2,
    last: Option<Instant>,
    #[cfg(target_arch = "wasm32")]
    parked: bool,
}

#[allow(clippy::cast_possible_truncation)]
fn point(at: PhysicalPosition<f64>) -> Vec2 {
    Vec2::new(at.x as f32, at.y as f32)
}

impl App {
    pub fn new(proxy: EventLoopProxy<GpuReady>, options: Options) -> Self {
        Self {
            proxy,
            window: None,
            playing: None,
            options,
            pointer: Vec2::ZERO,
            last: None,
            #[cfg(target_arch = "wasm32")]
            parked: false,
        }
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some((gpu, game))) = (&self.window, &mut self.playing) else {
            return;
        };
        let size = window.inner_size();
        let resized = (size.width, size.height) != gpu.size();
        if resized {
            gpu.resize(size.width, size.height);
        }
        #[allow(clippy::cast_possible_truncation)]
        game.set_density(window.scale_factor() as f32);
        let now = Instant::now();
        let seconds = self
            .last
            .replace(now)
            .map_or(0.0, |last| (now - last).as_secs_f32().min(game.catch_up()));
        #[cfg(target_arch = "wasm32")]
        let seconds = {
            let waiting = crate::web::waiting();
            // Keep the last picture while the host pairs phones or pauses both views.
            if waiting && self.parked && !resized {
                window.request_redraw();
                return;
            }
            self.parked = waiting && game.is_ready();
            if waiting { 0.0 } else { seconds }
        };
        game.play(gpu, seconds);
        if let Err(error) = game.draw(gpu) {
            crate::fail(&error);
            event_loop.exit();
            return;
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::publish(&game.state(gpu.renderer()));
        window.request_redraw();
    }

    fn button(&mut self, button: MouseButton, down: bool) {
        let Some((gpu, game)) = &mut self.playing else {
            return;
        };
        game.unlock_sound();
        let press = match button {
            MouseButton::Left => Press::Left,
            MouseButton::Right => Press::Right,
            MouseButton::Middle => Press::Middle,
            _ => return,
        };
        if down {
            game.press(gpu, self.pointer, press);
        } else {
            game.release();
        }
    }
}

impl ApplicationHandler<GpuReady> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = Window::default_attributes()
            .with_title(crate::NAME)
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use winit::platform::web::WindowAttributesExtWebSys;
            // The page's style sizes the canvas.
            Window::default_attributes().with_append(true)
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                crate::fail(&format!("no window: {error}"));
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        let proxy = self.proxy.clone();
        let create = async move {
            let ready = async {
                let gpu = Gpu::new(window).await?;
                #[cfg(target_arch = "wasm32")]
                let kit = crate::web::kit().await?;
                #[cfg(not(target_arch = "wasm32"))]
                let kit = crate::kit::read()?;
                Ok((gpu, kit))
            };
            let _ = proxy.send_event(ready.await);
        };
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(create);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(create);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, gpu: GpuReady) {
        let ready = gpu.and_then(|(mut gpu, kit)| {
            let sounds = Some(Sounds::new());
            // Paired views use the default bindings and never share solo records or profiles.
            #[cfg(target_arch = "wasm32")]
            let keep = crate::web::query("seat").is_none();
            #[cfg(not(target_arch = "wasm32"))]
            let keep = true;
            let game = Game::new(&mut gpu, self.options.clone(), sounds, keep, &kit)?;
            Ok((gpu, game))
        });
        match ready {
            Ok((gpu, game)) => {
                gpu.warm_up();
                self.playing = Some((gpu, game));
                #[cfg(target_arch = "wasm32")]
                crate::web::ready();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(error) => {
                crate::fail(&error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            WindowEvent::MouseInput { button, state, .. } => {
                self.button(button, state.is_pressed());
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some((_, game)) = &mut self.playing {
                    game.wheel(match delta {
                        MouseScrollDelta::LineDelta(_, lines) => lines,
                        #[allow(clippy::cast_possible_truncation)]
                        MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 100.0,
                    });
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DroppedFile(path) => {
                if let Err(error) = crate::exchange::drop(&path) {
                    crate::log(&error);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = point(position);
                if let Some((_, game)) = &mut self.playing {
                    game.point(self.pointer);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some((_, game)), PhysicalKey::Code(code)) =
                    (&mut self.playing, event.physical_key)
                {
                    let down = event.state.is_pressed();
                    if down {
                        game.unlock_sound();
                        if game.type_key(code, event.text.as_deref()) {
                            return;
                        }
                    }
                    let written = match &event.logical_key {
                        Key::Character(letters) => letters.chars().next(),
                        _ => None,
                    };
                    game.key(code, written, down, event.repeat);
                }
            }
            WindowEvent::Focused(false) => {
                if let Some((_, game)) = &mut self.playing {
                    game.release_all();
                }
            }
            _ => {}
        }
    }
}
