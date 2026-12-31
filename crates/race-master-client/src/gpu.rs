//! Window, page and offscreen rendering through render-engine: WebGPU or a native backend, and
//! in a browser without WebGPU the engine's WebGL 2 mirror ([`webgl`]).

use crate::pictures::Sheet;
use crate::ui::{Atlas, Item};
use render_engine::grading::ColorGrading;
use render_engine::material::WaterReflections;
use render_engine::renderer::{
    AmbientOcclusion, AmbientOcclusionDepth, AmbientOcclusionQuality, Msaa, Renderer, Viewport,
    Warmup,
};
use render_engine::scene::Scene;
use render_engine::wgpu;
use render_engine::world::World;
use std::sync::Arc;
use winit::window::Window;

#[cfg(target_arch = "wasm32")]
mod webgl;

/// Where frames go.
enum Target {
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    /// A texture to read back ([`Gpu::read_frame`]).
    #[cfg(not(target_arch = "wasm32"))]
    Offscreen(wgpu::Texture),
}

struct Device {
    ui: Atlas,
    target: Target,
    /// The sRGB view of the target the renderer writes (WebGPU canvases are not sRGB).
    view_format: wgpu::TextureFormat,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Box<Renderer>,
    viewport: Box<Viewport>,
}

enum Output {
    Device(Box<Device>),
    #[cfg(target_arch = "wasm32")]
    WebGl(webgl::Hud),
}

pub struct Gpu {
    output: Output,
    pub world: World,
    size: (u32, u32),
    /// The seconds by which particles have to go on before the next frame.
    owed: f32,
}

/// Contact shadows under the car, the rails and the gates.
const AMBIENT_OCCLUSION: AmbientOcclusion = AmbientOcclusion {
    quality: AmbientOcclusionQuality::High,
    radius: 0.9,
    thickness: 0.4,
    depth: AmbientOcclusionDepth::MainPass,
};

/// The adapter's device, with what the engine uses beyond the defaults where the adapter has it.
async fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), String> {
    // The ambient occlusion's passes bind 5 storage textures; the default limits allow 4.
    let storage = adapter
        .limits()
        .max_storage_textures_per_shader_stage
        .min(8);
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("race-master"),
            required_features: adapter.features()
                & (wgpu::Features::DEPTH_CLIP_CONTROL
                    | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
                    | wgpu::Features::FLOAT32_FILTERABLE),
            required_limits: wgpu::Limits {
                max_storage_textures_per_shader_stage: storage
                    .max(wgpu::Limits::default().max_storage_textures_per_shader_stage),
                ..wgpu::Limits::default()
            },
            ..Default::default()
        })
        .await
        .map_err(|error| format!("no GPU device: {error}"))
}

#[cfg(target_arch = "wasm32")]
fn has_webgpu() -> bool {
    web_sys::window().is_some_and(|window| {
        js_sys::Reflect::get(&window.navigator(), &"gpu".into())
            .is_ok_and(|gpu| !gpu.is_undefined() && !gpu.is_null())
    })
}

impl Device {
    fn new(
        (device, queue): (wgpu::Device, wgpu::Queue),
        target: Target,
        view_format: wgpu::TextureFormat,
        (width, height): (u32, u32),
    ) -> (Self, World) {
        let renderer = Renderer::new(&device, &queue, view_format);
        let mut world = World::new(&renderer);
        let mut viewport = Viewport::new(&renderer, width, height);
        viewport.set_msaa(&renderer, Msaa::Sample4);
        if let Err(error) = viewport.set_ambient_occlusion(&renderer, Some(AMBIENT_OCCLUSION)) {
            crate::log(&format!("no ambient occlusion: {error}"));
        }
        // The road, its columns and the rocks stand mirrored in the sea.
        let mirrored = WaterReflections {
            max_planes: 1,
            ..WaterReflections::default()
        };
        viewport.set_water_reflections(&renderer, Some(mirrored));
        viewport.set_deband_dither(true);
        let ui = Atlas::new(&mut world);
        let this = Self {
            ui,
            target,
            view_format,
            device,
            queue,
            renderer: Box::new(renderer),
            viewport: Box::new(viewport),
        };
        (this, world)
    }

    fn render(
        &mut self,
        world: &mut World,
        scene: &mut Scene,
        ui: &[Item],
        seconds: f32,
    ) -> Result<(), String> {
        scene.overlay = self.ui.quads(world, ui, 1.0);
        let view_of = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.view_format),
                ..Default::default()
            })
        };
        let (view, frame) = match &self.target {
            Target::Surface { surface, config } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    (view_of(&frame.texture), Some(frame))
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    surface.configure(&self.device, config);
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Lost => return Err("GPU surface lost".into()),
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err("GPU surface validation failed".into());
                }
            },
            #[cfg(not(target_arch = "wasm32"))]
            Target::Offscreen(texture) => (view_of(texture), None),
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if seconds > 0.0 {
            world.step_particles(&mut encoder, seconds, None);
        }
        self.renderer.prepare(&mut self.viewport, world, scene, &[]);
        self.renderer
            .encode(&mut encoder, &self.viewport, world, &view, None);
        self.queue.submit([encoder.finish()]);
        match frame {
            Some(frame) => self.queue.present(frame),
            // Nothing presents an offscreen frame, so wait for it as presenting would.
            None => {
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|error| format!("GPU frame failed: {error}"))?;
            }
        }
        Ok(())
    }
}

impl Gpu {
    pub async fn new(window: Arc<Window>) -> Result<Self, String> {
        // A canvas cannot switch context types: find a device before creating a surface.
        #[cfg(target_arch = "wasm32")]
        if !has_webgpu() || crate::web::query("renderer").as_deref() == Some("webgl2") {
            return Self::webgl(&window).await;
        }
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        #[cfg(not(target_arch = "wasm32"))]
        let instance = wgpu::Instance::default();
        let request = async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                })
                .await
                .map_err(|error| format!("no GPU adapter: {error}"))?;
            let device = device(&adapter).await?;
            Ok::<_, String>((adapter, device))
        }
        .await;
        #[cfg(target_arch = "wasm32")]
        if let Err(error) = &request {
            crate::log(&format!("WebGPU unavailable ({error}), trying WebGL 2"));
            return Self::webgl(&window).await;
        }
        let (adapter, device) = request?;
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("no GPU surface: {error}"))?;
        let info = adapter.get_info();
        crate::log(&format!(
            "render-engine on {} ({:?})",
            info.name, info.backend
        ));
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the surface has no format the adapter supports")?;
        let formats = surface.get_capabilities(&adapter).formats;
        if let Some(srgb) = formats.into_iter().find(wgpu::TextureFormat::is_srgb) {
            config.format = srgb;
        }
        let view_format = config.format.add_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device.0, &config);
        let size = (config.width, config.height);
        Ok(Self::on(
            Device::new(
                device,
                Target::Surface { surface, config },
                view_format,
                size,
            ),
            size,
        ))
    }

    fn on((device, world): (Device, World), size: (u32, u32)) -> Self {
        Self {
            output: Output::Device(Box::new(device)),
            world,
            size,
            owed: 0.0,
        }
    }

    #[cfg(target_arch = "wasm32")]
    async fn webgl(window: &Window) -> Result<Self, String> {
        use winit::platform::web::WindowExtWebSys;
        let canvas = window.canvas().ok_or("missing game canvas")?;
        webgl::start(canvas.into()).await.map_err(webgl::error)?;
        let size = window.inner_size();
        let mut world = World::mirrored();
        // One batch per mesh and material over the whole field, not one per grid cell.
        world.set_mirror_cell(f32::INFINITY);
        crate::log("render-engine on WebGL 2");
        Ok(Self {
            output: Output::WebGl(webgl::Hud::default()),
            world,
            size: (size.width.max(1), size.height.max(1)),
            owed: 0.0,
        })
    }

    /// A `width`×`height` offscreen target on the adapter wgpu picks without a window.
    /// `WGPU_FORCE_FALLBACK_ADAPTER=1` picks the software one (lavapipe).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen(width: u32, height: u32) -> Result<Self, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let force_fallback_adapter = std::env::var("WGPU_FORCE_FALLBACK_ADAPTER")
            .is_ok_and(|v| !(v.is_empty() || v == "0" || v == "false"));
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter,
            ..Default::default()
        }))
        .map_err(|error| format!("no GPU adapter: {error}"))?;
        crate::log(&format!("offscreen on {}", adapter.get_info().name));
        let device = pollster::block_on(device(&adapter))?;
        let view_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.0.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen frame"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: view_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let size = (width, height);
        Ok(Self::on(
            Device::new(device, Target::Offscreen(texture), view_format, size),
            size,
        ))
    }

    /// The drawn frame's width and height in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Which path draws, for the page's state.
    #[must_use]
    pub fn renderer(&self) -> &'static str {
        match self.output {
            Output::Device(_) if cfg!(target_arch = "wasm32") => "webgpu",
            Output::Device(_) => "native",
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(_) => "webgl2",
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        match &mut self.output {
            Output::Device(gpu) => {
                #[cfg_attr(target_arch = "wasm32", allow(irrefutable_let_patterns))]
                let Target::Surface { surface, config } = &mut gpu.target else {
                    return;
                };
                let limit = gpu.device.limits().max_texture_dimension_2d;
                self.size = (width.min(limit), height.min(limit));
                (config.width, config.height) = self.size;
                surface.configure(&gpu.device, config);
                gpu.viewport
                    .resize(&gpu.renderer, config.width, config.height);
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(_) => self.size = (width, height),
        }
    }

    pub fn set_grading(&mut self, grading: ColorGrading) {
        match &mut self.output {
            Output::Device(gpu) => gpu.viewport.set_color_grading(grading),
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(hud) => hud.1 = grading,
        }
    }

    /// Takes the pictures the UI shows.
    pub fn set_pictures(&mut self, sheet: &Sheet) {
        match &mut self.output {
            Output::Device(gpu) => gpu.ui.show(&mut self.world, sheet),
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(_) => webgl::pictures(
                &sheet.pixels,
                sheet.size.0,
                crate::pictures::WIDTH,
                crate::pictures::HEIGHT,
            ),
        }
    }

    /// Compiles the pipelines the world needs before its first frame.
    pub fn warm_up(&self) {
        match &self.output {
            Output::Device(gpu) => {
                gpu.renderer
                    .warm_up(&gpu.viewport, &Warmup::of(&self.world));
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(_) => {}
        }
    }

    /// Lets the particles go on by so many seconds in the next frame.
    pub fn pass(&mut self, seconds: f32) {
        self.owed += seconds;
    }

    /// Draws `scene` with `ui` over it.
    pub fn render(&mut self, scene: &mut Scene, ui: &[Item]) -> Result<(), String> {
        let seconds = std::mem::take(&mut self.owed);
        match &mut self.output {
            Output::Device(gpu) => gpu.render(&mut self.world, scene, ui, seconds),
            #[cfg(target_arch = "wasm32")]
            Output::WebGl(hud) => {
                if seconds > 0.0 {
                    self.world.mirror_step_particles(seconds);
                }
                webgl::render(hud, &mut self.world, scene, ui, self.size)
            }
        }
    }

    /// The last offscreen frame: width, height and tightly packed sRGB RGBA8 rows.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_frame(&self) -> Result<(u32, u32, Vec<u8>), String> {
        let Output::Device(gpu) = &self.output;
        let Target::Offscreen(texture) = &gpu.target else {
            return Err("only an offscreen frame can be read back".into());
        };
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame read-back"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| format!("frame read-back failed: {error}"))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("frame read-back failed: {error:?}"))?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for line in mapped.chunks(row as usize) {
            pixels.extend_from_slice(&line[..(width * 4) as usize]);
        }
        Ok((width, height, pixels))
    }
}
