//! The GPU renderer (feature `gpu`), on wgpu: Vulkan, Metal, DX12 or OpenGL.
//!
//! Each frame, widgets paint into a `Canvas` that records a `DisplayList`
//! (see `render::list`); this module uploads what is new (glyphs, images,
//! CPU-drawn masks) and draws the list as instanced quads with one shader
//! (`shader.wgsl`). One `Gpu` serves every window.
//!
//! Like the CPU path (`render::frame`), a window is redrawn only where it
//! changed: a record pass hashes the drawing into tiles (`Damage`), and only
//! the dirty rectangles are recorded and drawn, scissored, into a picture
//! the window keeps on the GPU (`Layer`). That picture is then copied to
//! the swapchain image and presented. When nothing changed, nothing is
//! recorded, drawn or presented.

use std::collections::HashMap;
use std::sync::Arc;

use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window as OsWindow;

use crate::base::color::Color;
use crate::platform::backend::Backend;
use crate::render::canvas::Canvas;
use crate::render::frame::{Damage, PxRect};
use crate::render::list::{DisplayList, Inst, TexKey, ATLAS, DATA_TEX, DATA_WIDTH};
use crate::render::text::Text;

/// Textures unused for this many frames are freed.
const KEEP_FRAMES: u64 = 600;
/// Most bytes of cached textures (images, masks) kept on the GPU.
const TEXTURE_BUDGET: u64 = 64 << 20;

pub(crate) struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: wgpu::Adapter,
    instance: wgpu::Instance,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    atlas: wgpu::Texture,
    /// Bind group for commands without an image: the glyph atlas.
    plain: wgpu::BindGroup,
    textures: HashMap<TexKey, (wgpu::Texture, wgpu::BindGroup)>,
    instances: wgpu::Buffer,
    /// The frame's paint and polygon table (`DisplayList::data`) as an
    /// RGBA32Float texture `DATA_WIDTH` wide, its bind group (commands
    /// with `tex == DATA_TEX` use it), and how many rows it has room for.
    data: (wgpu::Texture, wgpu::BindGroup),
    data_rows: u32,
    list: DisplayList,
    format: wgpu::TextureFormat,
    /// Adapter name, for messages.
    pub(crate) name: String,
    /// Set (from wgpu's threads) when the device is lost or reports an
    /// error nothing handled: the GPU can't be trusted to draw any more.
    failed: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// Frames that recorded and drew anything (for tests: an unchanged
    /// frame must not add to it).
    pub(crate) frames_drawn: u64,
}

/// A picture kept on the GPU between frames and redrawn where it changed.
pub(crate) struct Layer {
    /// `None` until the first frame and after a change of size.
    texture: Option<wgpu::Texture>,
    damage: Damage,
}

impl Layer {
    pub(crate) fn new() -> Self {
        Layer { texture: None, damage: Damage::new() }
    }
}

/// One window's GPU surface.
pub(crate) struct WindowSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    window: Arc<OsWindow>,
    layer: Layer,
    /// The swapchain images can be copied into (else every frame that
    /// changed is drawn whole, straight into the swapchain image).
    copy: bool,
    /// The layer holds a picture the window doesn't show yet (a frame
    /// couldn't be presented, or the surface was reconfigured).
    unshown: bool,
    /// X11 may lose the window's contents without a compositor (and then
    /// asks for a redraw): show the picture again even if it didn't change,
    /// as the CPU path does. With `copy` it is only copied, not redrawn.
    x11: bool,
}

fn backends(b: Backend) -> wgpu::Backends {
    match b {
        Backend::Vulkan => wgpu::Backends::VULKAN,
        Backend::Metal => wgpu::Backends::METAL,
        Backend::Dx12 => wgpu::Backends::DX12,
        Backend::Gl => wgpu::Backends::GL,
        Backend::Cpu => wgpu::Backends::empty(),
    }
}

/// wgpu's default instance flags, minus checks of indirect draws: we make
/// none, and on OpenGL contexts without compute shaders in GLSL (NVIDIA's
/// GL 3.3 core context) setting those checks up fails, losing the device
/// as it is created ("Parent device is lost").
fn instance_flags(flags: wgpu::InstanceFlags) -> wgpu::InstanceFlags {
    flags - wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL
}

impl Gpu {
    /// Set up `backend` for drawing into `window`, or say why it can't.
    pub(crate) fn new(
        backend: Backend,
        window: Arc<OsWindow>,
        display: OwnedDisplayHandle,
    ) -> Result<(Gpu, WindowSurface), String> {
        let flags = backends(backend);
        if flags.is_empty() || (wgpu::Instance::enabled_backend_features() & flags).is_empty() {
            return Err(format!("{backend} is not supported on this platform"));
        }
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display));
        desc.backends = flags;
        desc.flags = instance_flags(desc.flags);
        let instance = wgpu::Instance::new(desc);
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!("only a software driver ({}) is available", info.name));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("limitless-ui"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;

        let caps = surface.get_capabilities(&adapter);
        // Blend in the same (non-sRGB) space as the CPU rasterizer, so
        // antialiased edges come out the same.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or_else(|| caps.formats.iter().copied().find(|f| f.remove_srgb_suffix() == *f))
            .or_else(|| caps.formats.first().copied())
            .ok_or("the surface supports no formats")?;
        let mut gpu = Gpu::build(instance, adapter, device, queue, format, info.name);
        let ws = gpu.configure(surface, window)?;
        Ok((gpu, ws))
    }

    /// A GPU without a window, drawing into textures (for tests and
    /// `Offscreen`).
    pub(crate) fn headless(backend: Backend) -> Result<Gpu, String> {
        let flags = backends(backend);
        if flags.is_empty() || (wgpu::Instance::enabled_backend_features() & flags).is_empty() {
            return Err(format!("{backend} is not supported on this platform"));
        }
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = flags;
        desc.flags = instance_flags(desc.flags);
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!("only a software driver ({}) is available", info.name));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("limitless-ui"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        Ok(Gpu::build(instance, adapter, device, queue, wgpu::TextureFormat::Rgba8Unorm, info.name))
    }

    fn build(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        name: String,
    ) -> Gpu {
        // Without these, wgpu panics on errors; report them instead, so
        // the runtime can switch to another backend.
        let failed = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let f = failed.clone();
        device.set_device_lost_callback(move |reason, msg| {
            f.lock().unwrap().get_or_insert(format!("GPU device lost ({reason:?}): {msg}"));
        });
        let f = failed.clone();
        device.on_uncaptured_error(std::sync::Arc::new(move |e: wgpu::Error| {
            f.lock().unwrap().get_or_insert(format!("GPU error: {e}"));
        }));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("limitless-ui"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("limitless-ui"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(1),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("limitless-ui"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Uint32x4
        ];
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("limitless-ui"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Inst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState { color: premultiplied, alpha: premultiplied }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("limitless-ui globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let atlas = device.create_texture(&texture_desc(ATLAS, ATLAS, wgpu::TextureFormat::R8Unorm));
        let atlas_view = atlas.create_view(&Default::default());
        let plain = bind_group(&device, &layout, &globals, &atlas_view);
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("limitless-ui instances"),
            size: 4096 * std::mem::size_of::<Inst>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let data = data_texture(&device, &layout, &globals, 1);

        Gpu {
            device,
            queue,
            adapter,
            instance,
            pipeline,
            layout,
            globals,
            atlas,
            plain,
            textures: HashMap::new(),
            instances,
            data,
            data_rows: 1,
            list: DisplayList::default(),
            format,
            name,
            failed,
            frames_drawn: 0,
        }
    }

    /// Why this GPU stopped working, if it did.
    pub(crate) fn failure(&self) -> Option<String> {
        self.failed.lock().unwrap().clone()
    }

    /// Make the device lost, as a driver reset would (for testing the
    /// fallback).
    pub(crate) fn lose(&self) {
        self.device.destroy();
    }

    /// A surface for another window on the same GPU.
    pub(crate) fn surface(&mut self, window: Arc<OsWindow>) -> Result<WindowSurface, String> {
        let surface = self.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        self.configure(surface, window)
    }

    fn configure(&mut self, surface: wgpu::Surface<'static>, window: Arc<OsWindow>) -> Result<WindowSurface, String> {
        let size = crate::platform::runtime::window_size(&window);
        let mut config = surface
            .get_default_config(&self.adapter, size.width.max(1), size.height.max(1))
            .ok_or("this GPU can't draw into the window")?;
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.formats.contains(&self.format) {
            return Err("the window needs a different pixel format".into());
        }
        config.format = self.format;
        let copy = caps.usages.contains(wgpu::TextureUsages::COPY_DST);
        if copy {
            config.usage |= wgpu::TextureUsages::COPY_DST;
        }
        config.present_mode = present_mode(crate::platform::backend::vsync(), &caps.present_modes);
        if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        }
        surface.configure(&self.device, &config);
        let x11 = crate::platform::runtime::is_x11(&window);
        Ok(WindowSurface { surface, config, window, layer: Layer::new(), copy, unshown: true, x11 })
    }

    /// Wait for the screen's refresh (`on`) or not, from the next frame.
    pub(crate) fn set_vsync(&self, ws: &mut WindowSurface, on: bool) {
        let modes = ws.surface.get_capabilities(&self.adapter).present_modes;
        ws.config.present_mode = present_mode(on, &modes);
        if !on {
            match ws.config.present_mode {
                wgpu::PresentMode::Fifo => {
                    eprintln!("limitless-ui: vsync off: this GPU and window system only offer vsync ({modes:?}); frames stay capped")
                }
                mode => eprintln!("limitless-ui: vsync off: presenting with {mode:?} (offered: {modes:?})"),
            }
        }
        ws.surface.configure(&self.device, &ws.config);
        ws.unshown = true;
    }

    /// Draw one frame of `ws`: `paint` draws it (it runs once to find what
    /// changed, then again if anything did). Returns whether a frame was
    /// presented: false when nothing changed (or the surface wasn't ready).
    pub(crate) fn render(
        &mut self,
        ws: &mut WindowSurface,
        width: u32,
        height: u32,
        scale: f32,
        text: &Text,
        mut paint: impl FnMut(&mut Canvas),
    ) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        if ws.config.width != width || ws.config.height != height {
            ws.config.width = width;
            ws.config.height = height;
            ws.surface.configure(&self.device, &ws.config);
            ws.unshown = true;
        }

        let encoder = if ws.copy {
            self.draw_layer(&mut ws.layer, width, height, scale, text, &mut paint)
        } else {
            // Swapchain images can't be copied into: whole frames are
            // drawn straight into them below, but only when something
            // changed.
            if !ws.layer.damage.dirty(width as usize, height as usize, scale, text, &mut paint).is_empty() {
                ws.unshown = true;
            }
            None
        };
        if encoder.is_none() && !ws.unshown && !ws.x11 {
            return false; // nothing changed: the window still shows it
        }

        let frame = match ws.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            status => {
                // Still draw into the layer: its tile hashes already say
                // it is up to date. Show it next frame.
                if let Some(encoder) = encoder {
                    self.queue.submit([encoder.finish()]);
                }
                ws.unshown = true;
                if matches!(status, wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost) {
                    ws.surface.configure(&self.device, &ws.config);
                    ws.window.request_redraw();
                }
                return false; // else timeout, hidden window, ...: try next frame
            }
        };
        let encoder = if ws.copy {
            let mut encoder = encoder.unwrap_or_else(|| self.device.create_command_encoder(&Default::default()));
            let layer = ws.layer.texture.as_ref().expect("drawn above");
            encoder.copy_texture_to_texture(
                layer.as_image_copy(),
                frame.texture.as_image_copy(),
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
            encoder
        } else {
            self.record(width, height, scale, text, &mut paint, None);
            self.frames_drawn += 1;
            let view = frame.texture.create_view(&Default::default());
            self.encode(&view, width, height, true)
        };
        self.queue.submit([encoder.finish()]);
        // On Wayland this makes winit hold the next redraw until the
        // compositor's next refresh: right with vsync, a cap without it.
        if ws.config.present_mode == wgpu::PresentMode::AutoVsync {
            ws.window.pre_present_notify();
        }
        self.queue.present(frame);
        ws.unshown = false;
        true
    }

    /// Bring `layer` up to date with what `paint` draws: commands that
    /// redraw the parts that changed, or `None` if nothing did.
    fn draw_layer(
        &mut self,
        layer: &mut Layer,
        width: u32,
        height: u32,
        scale: f32,
        text: &Text,
        paint: &mut impl FnMut(&mut Canvas),
    ) -> Option<wgpu::CommandEncoder> {
        let fits = layer.texture.as_ref().is_some_and(|t| t.width() == width && t.height() == height);
        if !fits {
            layer.texture = Some(self.device.create_texture(&wgpu::TextureDescriptor {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                ..texture_desc(width, height, self.format)
            }));
            layer.damage.invalidate();
        }
        let rects = layer.damage.dirty(width as usize, height as usize, scale, text, paint);
        if rects.is_empty() {
            return None;
        }
        let whole = rects == [PxRect { x: 0, y: 0, w: width as usize, h: height as usize }];
        self.record(width, height, scale, text, paint, Some(&rects));
        self.frames_drawn += 1;
        let view = layer.texture.as_ref().expect("made above").create_view(&Default::default());
        Some(self.encode(&view, width, height, whole))
    }

    /// Paint into the display list and upload what it needs: everything,
    /// or only what falls in `rects`, each cleared to black first (as a
    /// whole frame starts), so they come out as a whole frame would there.
    fn record(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        text: &Text,
        paint: &mut impl FnMut(&mut Canvas),
        rects: Option<&[PxRect]>,
    ) {
        let (w, h) = (width as usize, height as usize);
        // A full glyph atlas is cleared and the frame recorded again.
        for _ in 0..2 {
            self.list.begin();
            match rects {
                None => paint(&mut Canvas::display_list(&mut self.list, w, h, scale, text)),
                Some(rects) => {
                    for r in rects {
                        let clip = (r.x, r.y, r.x + r.w, r.y + r.h);
                        let mut canvas = Canvas::display_list(&mut self.list, w, h, scale, text).clipped(clip);
                        canvas.clear(Color::rgb(0));
                        paint(&mut canvas);
                    }
                }
            }
            if !self.list.atlas_full {
                break;
            }
            self.list.reset_atlas();
        }
        self.upload();
    }

    /// Commands drawing the recorded list into `view`, on black (`clear`)
    /// or on what it holds.
    fn encode(&mut self, view: &wgpu::TextureView, width: u32, height: u32, clear: bool) -> wgpu::CommandEncoder {
        let size = [width as f32, height as f32, 0.0, 0.0];
        self.queue.write_buffer(&self.globals, 0, as_bytes(&size));
        let insts: Vec<Inst> = self.list.cmds.iter().map(|c| c.inst).collect();
        let bytes = as_bytes(&insts);
        if bytes.len() as u64 > self.instances.size() {
            self.instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("limitless-ui instances"),
                size: (bytes.len() as u64).next_power_of_two(),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.instances, 0, bytes);
        }

        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("limitless-ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            // One draw per run of commands with the same texture and clip.
            let cmds = &self.list.cmds;
            let mut start = 0;
            while start < cmds.len() {
                let (tex, clip) = (cmds[start].tex, cmds[start].clip);
                let mut end = start + 1;
                while end < cmds.len() && cmds[end].tex == tex && cmds[end].clip == clip {
                    end += 1;
                }
                let group = match tex {
                    0 => Some(&self.plain),
                    DATA_TEX => Some(&self.data.1),
                    _ => self.textures.get(&tex).map(|(_, g)| g),
                };
                let (x0, y0) = (clip.0.min(width), clip.1.min(height));
                let (x1, y1) = (clip.2.min(width), clip.3.min(height));
                if let (Some(group), true) = (group, x0 < x1 && y0 < y1) {
                    pass.set_bind_group(0, group, &[]);
                    pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                    pass.draw(0..6, start as u32..end as u32);
                }
                start = end;
            }
        }
        encoder
    }

    /// Draw a frame offscreen and read it back as 0RGB pixels (for tests
    /// and `Offscreen`).
    pub(crate) fn render_offscreen(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        text: &Text,
        mut paint: impl FnMut(&mut Canvas),
    ) -> Vec<u32> {
        self.record(width, height, scale, text, &mut paint, None);
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ..texture_desc(width, height, self.format)
        });
        let view = target.create_view(&Default::default());
        let encoder = self.encode(&view, width, height, true);
        self.read_back(encoder, &target)
    }

    /// Bring `layer` up to date as a window's frame would (redrawing only
    /// what changed) and read it back as 0RGB pixels (for tests).
    #[cfg(test)]
    pub(crate) fn render_layer_offscreen(
        &mut self,
        layer: &mut Layer,
        width: u32,
        height: u32,
        scale: f32,
        text: &Text,
        mut paint: impl FnMut(&mut Canvas),
    ) -> Vec<u32> {
        let encoder = self.draw_layer(layer, width, height, scale, text, &mut paint);
        let encoder = encoder.unwrap_or_else(|| self.device.create_command_encoder(&Default::default()));
        self.read_back(encoder, layer.texture.as_ref().expect("drawn above"))
    }

    /// Run `encoder`, then copy `target` back as 0RGB pixels (for tests
    /// and `Offscreen`).
    fn read_back(&mut self, mut encoder: wgpu::CommandEncoder, target: &wgpu::Texture) -> Vec<u32> {
        let (width, height) = (target.width(), target.height());
        let row = (width * 4).div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("limitless-ui readback"),
            size: (row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);
        readback.map_async(wgpu::MapMode::Read, .., |r| r.expect("readback failed"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll failed");
        let data = readback.get_mapped_range(..).expect("readback not mapped");
        let bgra = self.format == wgpu::TextureFormat::Bgra8Unorm;
        let mut out = Vec::with_capacity((width * height) as usize);
        for y in 0..height as usize {
            for p in data[y * row as usize..][..width as usize * 4].as_chunks::<4>().0 {
                let (r, b) = if bgra { (p[2], p[0]) } else { (p[0], p[2]) };
                out.push((r as u32) << 16 | (p[1] as u32) << 8 | b as u32);
            }
        }
        out
    }

    /// Copy new glyphs and textures to the GPU; free unused textures.
    fn upload(&mut self) {
        for ((x, y, w, h), coverage) in self.list.glyph_uploads.drain(..) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &coverage,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        let max = self.device.limits().max_texture_dimension_2d;
        for up in self.list.uploads.drain(..) {
            if up.width == 0 || up.height == 0 || up.width > max || up.height > max {
                continue; // too big for this GPU: not drawn
            }
            let texture =
                self.device.create_texture(&texture_desc(up.width, up.height, wgpu::TextureFormat::Rgba8Unorm));
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &up.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(up.width * 4),
                    rows_per_image: Some(up.height),
                },
                wgpu::Extent3d { width: up.width, height: up.height, depth_or_array_layers: 1 },
            );
            let view = texture.create_view(&Default::default());
            let group = bind_group(&self.device, &self.layout, &self.globals, &view);
            self.textures.insert(up.key, (texture, group));
        }
        for key in self.list.evict(KEEP_FRAMES, TEXTURE_BUDGET) {
            self.textures.remove(&key);
        }
        self.upload_data();
    }

    /// Copy the frame's paint and polygon table to the data texture,
    /// growing it when needed.
    fn upload_data(&mut self) {
        let data = &self.list.data;
        let width = DATA_WIDTH as usize;
        let rows = data.len().div_ceil(width) as u32;
        if rows == 0 {
            return;
        }
        if rows > self.data_rows {
            self.data_rows = rows.next_power_of_two();
            self.data = data_texture(&self.device, &self.layout, &self.globals, self.data_rows);
        }
        // Whole rows, then what is left in a last partial one.
        let full = data.len() / width;
        let parts = [(0, full, width), (full, 1, data.len() % width)];
        for (y, height, w) in parts {
            if height == 0 || w == 0 {
                continue;
            }
            let bytes = as_bytes(&data[y * width..y * width + height * w]);
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.data.0,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: y as u32, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w as u32 * 16),
                    rows_per_image: Some(height as u32),
                },
                wgpu::Extent3d { width: w as u32, height: height as u32, depth_or_array_layers: 1 },
            );
        }
    }
}

/// A data texture with room for `rows` rows of `DATA_WIDTH`, and its bind group.
fn data_texture(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    rows: u32,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = device.create_texture(&texture_desc(DATA_WIDTH, rows, wgpu::TextureFormat::Rgba32Float));
    let group = bind_group(device, layout, globals, &texture.create_view(&Default::default()));
    (texture, group)
}

fn texture_desc(width: u32, height: u32, format: wgpu::TextureFormat) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("limitless-ui"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    texture: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("limitless-ui"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(texture) },
        ],
    })
}

/// The bytes of plain-old-data values (floats and integers only).
fn as_bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: only used with `f32` arrays, `[f32; 4]` rows and `Inst`,
    // which is `repr(C)` with only 4-byte fields: no padding, every byte
    // initialized.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

/// Vsync on: wait for the refresh. Off: mailbox where offered (draws as
/// fast as it can, the screen shows the newest whole frame: no tearing),
/// else immediate (may tear), else vsync after all.
fn present_mode(vsync: bool, offered: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    use wgpu::PresentMode::{AutoVsync, Fifo, Immediate, Mailbox};
    if vsync {
        return AutoVsync;
    }
    [Mailbox, Immediate].into_iter().find(|m| offered.contains(m)).unwrap_or(Fifo)
}

#[cfg(test)]
mod tests {
    //! The GPU must draw what the CPU draws. Skipped (passing) where no
    //! hardware GPU is available, e.g. on CI without one.

    use super::*;
    use crate::base::color::Color;
    use crate::base::geometry::{Point, Rect, Size};
    use crate::render::bitmap::Bitmap;
    use crate::render::canvas::{Arc as Ring, ImageStyle, Paint, Stops};
    use crate::render::list::kind;
    use crate::render::stroke::{Dash, LineCap, LineJoin, Shadow, Stroke};

    const W: u32 = 320;
    const H: u32 = 240;

    fn font() -> Text {
        Text::for_tests()
    }

    /// Every GPU backend that works here.
    fn gpus() -> Vec<(Backend, Gpu)> {
        let all: Vec<(Backend, Gpu)> = [Backend::Vulkan, Backend::Metal, Backend::Dx12, Backend::Gl]
            .into_iter()
            .filter_map(|b| Gpu::headless(b).map_err(|e| eprintln!("{b}: {e}")).ok().map(|g| (b, g)))
            .collect();
        if all.is_empty() {
            eprintln!("no GPU: skipping");
        }
        all
    }

    /// Draw `scene` on both and compare: (largest channel difference,
    /// pixels differing by more than 8).
    fn compare(gpu: &mut Gpu, scale: f32, scene: impl Fn(&mut Canvas)) -> (u32, usize) {
        let text = font();
        let got = gpu.render_offscreen(W, H, scale, &text, |c| scene(c));
        let mut want = vec![0u32; (W * H) as usize];
        scene(&mut Canvas::new(&mut want, W as usize, H as usize, scale, &text));
        let mut worst = 0;
        let mut bad = 0;
        for (a, b) in got.iter().zip(&want) {
            let d = [16, 8, 0].iter().map(|s| ((a >> s) & 0xFF).abs_diff((b >> s) & 0xFF)).max().unwrap();
            worst = worst.max(d);
            if d > 8 {
                bad += 1;
            }
        }
        (worst, bad)
    }

    fn check(name: &str, gpu: &mut Gpu, scene: impl Fn(&mut Canvas)) {
        for scale in [1.0, 1.5] {
            let (worst, bad) = compare(gpu, scale, &scene);
            eprintln!("{name} at {scale}: {bad} pixels differ by more than 8, worst by {worst} ({})", gpu.name);
            assert!(bad <= 4, "{name} at scale {scale}: {bad} pixels differ, worst by {worst}");
        }
    }

    /// `check`, and also that the GPU drew it all itself: no CPU masks.
    fn check_native(name: &str, gpu: &mut Gpu, scene: impl Fn(&mut Canvas)) {
        check(name, gpu, &scene);
        let masks = gpu.list.cmds.iter().filter(|c| c.inst.k[0] == kind::MASK).count();
        assert_eq!(masks, 0, "{name}: {masks} shapes drawn as CPU masks");
    }

    fn bg(c: &mut Canvas) {
        c.clear(Color::rgb(0x202830));
    }

    #[test]
    fn device_loss_is_reported_not_panicked() {
        for (backend, g) in gpus() {
            assert_eq!(g.failure(), None, "{backend}");
            g.lose();
            let _ = g.device.poll(wgpu::PollType::wait_indefinitely());
            let why = g.failure().expect("loss reported");
            assert!(why.contains("lost"), "{backend}: {why}");
        }
    }

    #[test]
    fn gpu_matches_cpu() {
        for (backend, mut g) in gpus() {
            eprintln!("-- {backend}");
            scenes(&mut g);
        }
    }

    fn scenes(g: &mut Gpu) {
        let r = |x, y, w, h| Rect::new(Point::new(x, y), Size::new(w, h));
        check("rects", g, |c| {
            bg(c);
            c.fill_rect(r(10.3, 10.6, 80.0, 30.2), Color::rgb(0xFF8800));
            c.fill_rounded_rect(r(100.0, 10.0, 90.0, 50.0), 12.0, Color::rgba(0x3366FF, 180));
            c.stroke_rounded_rect(r(200.0, 10.0, 100.0, 60.0), 10.0, 2.0, Color::rgb(0xFFFFFF));
            c.with_opacity(0.5, |c| c.fill_rect(r(20.0, 50.0, 60.0, 60.0), Color::rgb(0x00FF00)));
            c.with_clip(r(0.0, 80.0, 150.0, 40.0), |c| {
                c.fill_rounded_rect(r(10.0, 70.0, 200.0, 80.0), 20.0, Color::rgb(0xAA00AA))
            });
        });
        check("scaled", g, |c| {
            bg(c);
            c.with_scale(0.7, |c| {
                c.fill_rounded_rect(r(20.0, 20.0, 200.0, 90.0), 14.0, Color::rgb(0x3366FF));
                c.with_clip(r(40.0, 30.0, 120.0, 60.0), |c| {
                    c.draw_text("Scaled text", Point::new(30.0, 40.0), 24.0, Color::rgb(0xFFFFFF));
                    c.with_scale(2.0, |c| c.fill_circle(Point::new(70.0, 30.0), 12.0, Color::rgb(0xFF8800)));
                });
            });
        });
        check("emoji", g, |c| {
            bg(c);
            for (i, size) in [13.0, 20.0, 33.3].into_iter().enumerate() {
                let at = Point::new(10.4, 10.7 + i as f32 * 40.0);
                c.draw_text("a 😀 👍🏽 ❤️ 🇷🇸 1️⃣ b", at, size, Color::rgb(0xFFFFFF));
            }
            c.draw_text("half 😀🇷🇸", Point::new(10.0, 140.0), 40.0, Color::rgba(0xFFFFFF, 120));
            c.with_clip(r(0.0, 200.0, 40.0, 20.0), |c| {
                c.draw_text("😀🇷🇸", Point::new(5.0, 190.0), 40.0, Color::rgb(0xFFFFFF));
            });
        });
        // Other scripts: letters that join, stack and go from right to left,
        // from three fonts.
        #[cfg(feature = "shaping")]
        check("shaped text", g, |c| {
            bg(c);
            for (i, size) in [13.0, 20.0, 33.3].into_iter().enumerate() {
                let y = 5.7 + i as f32 * 45.0;
                c.draw_text("ab السلام (عليكم) 12", Point::new(10.4, y), size, Color::rgb(0xFFFFFF));
                c.draw_text("नमस्ते क्षि ที่นี้ e\u{301}", Point::new(10.4, y + 20.0), size, Color::rgba(0xFFCC00, 200));
            }
            let colors = [(3..11, Color::rgb(0xFF0000)), (13..20, Color::rgb(0x00FF00))];
            let at = Point::new(10.0, 170.0);
            c.draw_line("ab السلام 12 سلام", Some(true), at, 30.0, Color::rgb(0xFFFFFF), &colors);
        });
        check("arcs", g, |c| {
            bg(c);
            c.fill_circle(Point::new(40.0, 40.0), 25.0, Color::rgb(0xFF0000));
            c.fill_arc(Ring::ring(Point::new(120.0, 50.0), 30.0, 6.0), Color::rgb(0x00FFAA));
            c.fill_arc(
                Ring::stroke(Point::new(220.0, 60.0), 35.0, 8.0, 0.3, 4.0).with_round_caps(),
                Color::rgba(0xFFFF00, 200),
            );
            let slice = Ring {
                center: Point::new(80.0, 160.0),
                outer: 60.0,
                inner: 20.0,
                start: -1.0,
                sweep: 2.0,
                round_caps: false,
                inset: 3.0,
            };
            c.fill_arc(slice, Color::rgb(0x8888FF));
        });
        check("lines and triangles", g, |c| {
            bg(c);
            c.stroke_line(Point::new(10.0, 10.0), Point::new(300.0, 200.0), 2.5, Color::rgb(0xFFFFFF));
            c.stroke_line(Point::new(10.0, 200.0), Point::new(150.0, 20.0), 1.0, Color::rgb(0x00FF00));
            c.fill_triangle(
                Point::new(200.0, 30.0),
                Point::new(300.0, 120.0),
                Point::new(180.0, 150.0),
                Color::rgb(0xFF00FF),
            );
        });
        check_native("shadows", g, |c| {
            c.clear(Color::rgb(0xE8ECF0));
            let black = |a| Color::rgba(0x000000, a);
            // Without the boxes on top, so the cut-out edge is compared too.
            c.draw_shadow(r(30.0, 20.0, 90.0, 50.0), 8.0, Shadow::new(6.0, 20.0, black(200)));
            c.draw_shadow(r(150.3, 20.6, 60.0, 50.0), 0.0, Shadow::new(2.0, 8.0, black(255)).spread(3.0));
            c.draw_shadow(r(240.0, 20.0, 50.0, 50.0), 25.0, Shadow::new(0.0, 0.0, black(255)).offset(5.0, 7.0));
            // Smaller than its blur, smaller than its box, far away.
            c.draw_shadow(r(40.0, 110.0, 60.0, 6.0), 3.0, Shadow::new(4.0, 30.0, black(255)));
            c.draw_shadow(r(130.0, 110.0, 70.0, 40.0), 12.0, Shadow::new(10.0, 6.0, black(180)).spread(-8.0));
            c.draw_shadow(r(230.0, 100.0, 30.0, 30.0), 6.0, Shadow::new(0.0, 12.0, black(255)).offset(40.0, 45.0));
            c.with_clip(r(20.0, 170.0, 100.0, 40.0), |c| {
                c.with_opacity(0.6, |c| {
                    c.draw_shadow(r(40.0, 185.0, 100.0, 60.0), 10.0, Shadow::new(0.0, 24.0, Color::rgb(0x3366FF)))
                });
            });
        });
        check_native("sides", g, |c| {
            bg(c);
            let white = Color::rgb(0xFFFFFF);
            c.stroke_rounded_rect_sides(r(10.0, 10.0, 90.0, 60.0), 12.0, [6.0, 1.0, 1.0, 1.0], white);
            c.stroke_rounded_rect_sides(r(110.3, 10.7, 90.0, 60.0), 14.0, [0.0, 0.0, 0.0, 3.0], white);
            c.stroke_rounded_rect_sides(
                r(210.0, 10.0, 90.0, 60.0),
                0.0,
                [2.0, 8.0, 0.0, 4.0],
                Color::rgba(0xFF8800, 150),
            );
            c.stroke_rounded_rect_sides(r(10.0, 90.0, 90.0, 60.0), 30.0, [3.0, 10.0, 20.0, 40.0], white);
            let fade = Paint::linear(Point::new(110.0, 0.0), Point::new(300.0, 0.0), white, Color::rgb(0xFF0000));
            c.stroke_rounded_rect_sides(r(110.0, 90.0, 190.0, 60.0), 20.0, [10.0, 2.0, 10.0, 5.0], fade);
        });
        check_native("polylines", g, |c| {
            bg(c);
            let p = |x, y| Point::new(x, y);
            let half = Color::rgba(0xFFFFFF, 130);
            for (i, join) in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel].into_iter().enumerate() {
                let x = 15.0 + i as f32 * 100.0;
                let zigzag = [p(x, 60.0), p(x + 25.3, 15.0), p(x + 40.0, 60.6), p(x + 80.0, 55.0), p(x + 70.0, 90.0)];
                c.stroke_polyline(&zigzag, false, Stroke::new(9.0).join(join), half);
            }
            // Very sharp, turning back, and crossing itself.
            c.stroke_polyline(&[p(15.0, 110.0), p(90.0, 114.0), p(15.0, 118.0)], false, Stroke::new(6.0), half);
            c.stroke_polyline(&[p(110.0, 110.0), p(180.0, 110.0), p(140.0, 110.0)], false, Stroke::new(6.0), half);
            let star = [p(60.0, 130.0), p(90.0, 215.0), p(20.0, 160.0), p(100.0, 160.0), p(30.0, 215.0)];
            c.stroke_polyline(&star, true, Stroke::new(5.0), half);
            for (i, cap) in [LineCap::Butt, LineCap::Round, LineCap::Square].into_iter().enumerate() {
                let y = 140.0 + i as f32 * 20.0;
                c.stroke_polyline(&[p(130.0, y), p(200.0, y + 7.0)], false, Stroke::new(8.0).cap(cap), half);
                c.stroke_polyline(&[p(220.0, y)], false, Stroke::new(8.0).cap(cap), half);
            }
            let wave: Vec<Point> =
                (0..200).map(|i| p(10.0 + i as f32 * 1.5, 220.0 + (i as f32 * 0.2).sin() * 12.0)).collect();
            let fade = Paint::linear(p(10.0, 0.0), p(310.0, 0.0), Color::rgb(0xFF8800), Color::rgb(0x00AAFF));
            c.stroke_polyline(&wave, false, Stroke::new(2.0).join(LineJoin::Round), fade);
        });
        check_native("dashes", g, |c| {
            bg(c);
            let p = |x, y| Point::new(x, y);
            let white = Color::rgb(0xFFFFFF);
            c.stroke_polyline(&[p(10.0, 10.5), p(310.0, 10.5)], false, Stroke::new(1.0).dashed(5.0, 3.0), white);
            c.stroke_polyline(&[p(10.0, 20.0), p(310.0, 60.0)], false, Stroke::new(3.0).dashed(9.0, 5.0), white);
            let dots = Stroke::new(5.0).cap(LineCap::Round).dashed(0.0, 9.0);
            c.stroke_polyline(&[p(10.0, 40.0), p(150.0, 70.0), p(300.0, 70.0)], false, dots, white);
            let bent = [p(20.0, 90.0), p(80.0, 90.0), p(80.0, 130.0), p(20.0, 130.0)];
            c.stroke_polyline(&bent, true, Stroke::new(4.0).dash(Dash::new(12.0, 6.0).offset(5.0)), white);
            c.stroke_dashed_rounded_rect(r(110.0, 90.0, 90.0, 50.0), 14.0, 2.0, Dash::new(6.0, 4.0), white);
            c.stroke_dashed_rounded_rect(r(220.0, 90.0, 80.0, 50.0), 0.0, 3.0, Dash::new(8.0, 5.0), white);
            c.stroke_dashed_rounded_rect(
                r(20.4, 160.3, 120.0, 60.0),
                30.0,
                6.0,
                Dash::new(10.0, 7.0).offset(-4.0),
                Color::rgba(0xFF8800, 140),
            );
            c.stroke_dashed_sides(
                r(160.0, 160.0, 120.0, 60.0),
                12.0,
                3.0,
                Dash::new(7.0, 5.0),
                [true, false, false, true],
                white.into(),
            );
        });
        check("thin triangles", g, |c| {
            bg(c);
            // Lines as two triangles each, like the title bar's close
            // button: coverage near the sharp corners reaches past the
            // triangles' bounds, where the CPU doesn't draw.
            for i in 0..12 {
                let (x, y) = (10.0 + i as f32 * 25.3, 20.0 + (i % 3) as f32 * 0.37);
                for (a, b) in [((x, y), (x + 10.0, y + 10.0)), ((x + 10.0, y), (x, y + 10.0))] {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = (dx * dx + dy * dy).sqrt();
                    let (nx, ny) = (-dy / len * 0.5, dx / len * 0.5);
                    let p = |x: f32, y: f32| Point::new(x, y);
                    let color = Color::rgb(0xFFFFFF);
                    c.fill_triangle(p(a.0 + nx, a.1 + ny), p(a.0 - nx, a.1 - ny), p(b.0 - nx, b.1 - ny), color);
                    c.fill_triangle(p(a.0 + nx, a.1 + ny), p(b.0 - nx, b.1 - ny), p(b.0 + nx, b.1 + ny), color);
                }
            }
        });
        check("text", g, |c| {
            bg(c);
            c.draw_text("Hello, GPU! gjpqy 0123", Point::new(10.0, 10.0), 16.0, Color::rgb(0xFFFFFF));
            c.draw_text("Smaller text", Point::new(10.4, 50.7), 11.0, Color::rgba(0xFFCC00, 200));
        });
        check("masks", g, |c| {
            bg(c);
            let paint = Paint::linear(
                Point::new(10.0, 0.0),
                Point::new(200.0, 0.0),
                Color::rgb(0xFF0000),
                Color::rgba(0x0000FF, 128),
            );
            c.fill_rounded_rect(r(10.0, 10.0, 190.0, 60.0), 8.0, paint);
            c.fill_polygon(
                &[Point::new(20.0, 100.0), Point::new(120.0, 90.0), Point::new(80.0, 200.0)],
                Color::rgb(0x00FFFF),
            );
            let top = [Point::new(150.0, 150.0), Point::new(200.0, 100.0), Point::new(300.0, 130.0)];
            c.fill_area(&top, &[Point::new(150.0, 220.0), Point::new(300.0, 220.0)], Color::rgba(0x88FF88, 160));
            c.keyed(r(220.0, 20.0, 40.0, 40.0), 7u8, |c| {
                c.fill_shape(r(220.0, 20.0, 40.0, 40.0), Color::rgb(0xFFFFFF), |p| {
                    (p.x - 240.0).hypot(p.y - 40.0) < 15.0
                })
            });
            // Opacity applies to each shape, also inside a mask: where
            // these strokes overlap they show through each other.
            c.with_opacity(0.5, |c| {
                c.keyed(r(220.0, 70.0, 80.0, 40.0), 8u8, |c| {
                    for i in 0..4 {
                        let x = 225.0 + i as f32 * 18.0;
                        c.stroke_line(Point::new(x, 75.0), Point::new(x + 10.0, 105.0), 4.0, Color::rgb(0xFFFFFF));
                        c.stroke_line(
                            Point::new(x + 10.0, 105.0),
                            Point::new(x + 18.0, 75.0),
                            4.0,
                            Color::rgb(0xFFFFFF),
                        );
                    }
                })
            });
        });
        check("areas", g, |c| {
            bg(c);
            // Chart-like: jagged top, flat bottom, gradient fading down.
            let top: Vec<Point> = (0..60)
                .map(|i| Point::new(10.3 + i as f32 * 4.9, 60.0 + ((i * 37 % 23) as f32 - 11.0) * 2.7))
                .collect();
            let fade = Paint::linear(
                Point::new(0.0, 30.0),
                Point::new(0.0, 110.0),
                Color::rgba(0x33CC88, 220),
                Color::rgba(0x33CC88, 20),
            );
            c.fill_area(&top, &[Point::new(10.3, 110.0), Point::new(299.4, 110.0)], fade);
            // Top and bottom cross; bottom has its own breakpoints.
            let a = [Point::new(20.0, 150.0), Point::new(120.0, 210.0), Point::new(220.0, 140.0)];
            let b =
                [Point::new(20.0, 200.0), Point::new(90.0, 160.0), Point::new(170.0, 190.0), Point::new(220.0, 170.0)];
            c.fill_area(&a, &b, Color::rgba(0xFF8844, 180));
            c.with_opacity(0.5, |c| {
                c.fill_area(
                    &[Point::new(240.0, 130.0), Point::new(310.0, 180.0)],
                    &[Point::new(240.0, 230.0)],
                    Color::rgb(0x4488FF),
                )
            });
        });
        let rgb = |v, a| Color::rgba(v, a);
        let stops3 = Stops::new(&[(0.0, rgb(0xFF0000, 255)), (0.5, rgb(0x00FF00, 200)), (1.0, rgb(0x0000FF, 255))]);
        // Uneven, not starting at 0 nor ending at 1, with a hard step (two
        // stops at 0.6) and translucent colors.
        let stops5 = Stops::new(&[
            (0.15, rgb(0xFFCC00, 255)),
            (0.3, rgb(0x00CCFF, 120)),
            (0.6, rgb(0xFF00FF, 255)),
            (0.6, rgb(0x113355, 255)),
            (0.9, rgb(0xFFFFFF, 60)),
        ]);
        let rainbow = [0xFF0000, 0xFF8800, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0x8800FF, 0xFF00FF];
        let stops8 = Stops::even(&rainbow.map(|v| rgb(v, 255)));
        check_native("gradients", g, |c| {
            bg(c);
            let lin = |a: (f32, f32), b: (f32, f32), stops| Paint::Linear {
                from: Point::new(a.0, a.1),
                to: Point::new(b.0, b.1),
                stops,
            };
            c.fill_rounded_rect(r(10.0, 10.0, 140.0, 50.0), 10.0, lin((10.0, 10.0), (150.0, 60.0), stops3));
            c.fill_rounded_rect(r(160.0, 10.3, 150.0, 50.0), 0.0, lin((170.0, 70.0), (290.0, 5.0), stops5));
            c.fill_rounded_rect(r(10.5, 70.0, 300.0, 24.0), 12.0, lin((10.0, 0.0), (310.0, 0.0), stops8));
            c.stroke_rounded_rect(r(10.0, 100.0, 140.0, 60.0), 14.0, 5.0, lin((10.0, 160.0), (80.0, 100.0), stops8));
            c.stroke_rounded_rect(r(160.0, 100.0, 150.0, 60.0), 6.0, 2.5, lin((160.0, 100.0), (310.0, 100.0), stops5));
            let top: Vec<Point> = (0..30)
                .map(|i| Point::new(10.0 + i as f32 * 10.0, 190.0 + ((i * 7 % 11) as f32 - 5.0) * 3.0))
                .collect();
            c.fill_area(
                &top,
                &[Point::new(10.0, 235.0), Point::new(300.0, 235.0)],
                lin((0.0, 170.0), (60.0, 240.0), stops3),
            );
            // A degenerate gradient (from == to): the first stop everywhere.
            c.fill_rounded_rect(r(280.0, 170.0, 30.0, 20.0), 4.0, lin((290.0, 180.0), (290.0, 180.0), stops5));
            // One stop: one color.
            c.fill_rounded_rect(
                r(280.0, 200.0, 30.0, 20.0),
                0.0,
                lin((0.0, 0.0), (1.0, 0.0), Stops::new(&[(0.5, rgb(0xFF8800, 200))])),
            );
        });
        check_native("checker and stripes", g, |c| {
            bg(c);
            let checker = Paint::Checker {
                origin: Point::new(10.3, 10.7),
                cell: 7.0,
                a: rgb(0xFFFFFF, 255),
                b: rgb(0x888888, 255),
            };
            let fine = Paint::Checker {
                origin: Point::new(-3.1, 2.2),
                cell: 2.5,
                a: rgb(0xFF0000, 200),
                b: rgb(0x0000FF, 90),
            };
            let stripes = Paint::Stripes { period: 12.0, offset: 3.3, color: rgb(0xFFDD00, 255) };
            let thin = Paint::Stripes { period: 5.0, offset: -1.7, color: rgb(0x55FFAA, 180) };
            c.fill_rounded_rect(r(10.3, 10.7, 100.0, 60.0), 9.0, checker);
            c.fill_rounded_rect(r(120.0, 10.0, 90.0, 60.0), 0.0, fine);
            c.fill_rounded_rect(r(220.0, 10.0, 90.0, 60.0), 16.0, stripes);
            c.stroke_rounded_rect(r(10.0, 80.0, 140.0, 60.0), 12.0, 6.0, checker);
            c.stroke_rounded_rect(r(160.0, 80.0, 150.0, 60.0), 8.0, 4.0, thin);
            let top = [Point::new(10.0, 170.0), Point::new(80.0, 150.0), Point::new(150.0, 190.0)];
            c.fill_area(&top, &[Point::new(10.0, 230.0), Point::new(150.0, 225.0)], fine);
            let top = [Point::new(160.0, 160.0), Point::new(240.0, 190.0), Point::new(310.0, 150.0)];
            c.fill_area(&top, &[Point::new(160.0, 230.0), Point::new(310.0, 230.0)], stripes);
        });
        check_native("polygons", g, |c| {
            bg(c);
            // Convex, concave, self-intersecting (a star: its middle is
            // outside under even-odd), and one sharing a vertical edge
            // with sample-aligned coordinates.
            let hex: Vec<Point> = (0..6)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 6.0 + 0.2;
                    Point::new(60.0 + 45.0 * a.cos(), 60.0 + 45.0 * a.sin())
                })
                .collect();
            c.fill_polygon(&hex, rgb(0x33AAFF, 255));
            let arrow = [
                Point::new(120.0, 20.0),
                Point::new(200.0, 60.3),
                Point::new(120.0, 100.0),
                Point::new(140.5, 60.0),
                Point::new(110.0, 40.0),
            ];
            c.fill_polygon(&arrow, rgb(0xFF8844, 200));
            let star: Vec<Point> = (0..5)
                .map(|i| {
                    let a = i as f32 * 2.0 * std::f32::consts::TAU / 5.0 - std::f32::consts::FRAC_PI_2;
                    Point::new(260.0 + 50.0 * a.cos(), 60.0 + 50.0 * a.sin())
                })
                .collect();
            c.fill_polygon(&star, rgb(0xFFFF66, 255));
            let bowtie =
                [Point::new(20.0, 130.0), Point::new(140.0, 220.0), Point::new(140.0, 130.0), Point::new(20.0, 220.0)];
            c.fill_polygon(&bowtie, rgb(0x66FF99, 230));
            c.fill_polygon(
                &[
                    Point::new(160.0, 130.0),
                    Point::new(200.0, 130.0),
                    Point::new(200.0, 180.0),
                    Point::new(160.25, 180.0),
                ],
                rgb(0xFF00AA, 255),
            );
            // Radar-chart like: many corners, translucent, overlapping.
            let radar: Vec<Point> = (0..40)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 40.0;
                    let d = 25.0 + ((i * 13 % 7) as f32) * 4.0;
                    Point::new(260.0 + d * a.cos(), 180.0 + d * a.sin())
                })
                .collect();
            c.fill_polygon(&radar, rgb(0x8888FF, 140));
        });
        check_native("paint opacity and clips", g, |c| {
            bg(c);
            let lin = Paint::Linear { from: Point::new(0.0, 0.0), to: Point::new(150.0, 100.0), stops: stops8 };
            let checker =
                Paint::Checker { origin: Point::ZERO, cell: 9.0, a: rgb(0xFFFFFF, 255), b: rgb(0x000000, 255) };
            let stripes = Paint::Stripes { period: 9.0, offset: 0.0, color: rgb(0xFF3366, 255) };
            c.with_opacity(0.6, |c| {
                c.fill_rounded_rect(r(10.0, 10.0, 140.0, 90.0), 12.0, lin);
                c.stroke_rounded_rect(r(160.0, 10.0, 150.0, 90.0), 10.0, 7.0, checker);
                c.fill_area(&[Point::new(10.0, 120.0), Point::new(150.0, 110.0)], &[Point::new(10.0, 160.0)], stripes);
                c.fill_polygon(
                    &[Point::new(170.0, 110.0), Point::new(300.0, 120.0), Point::new(220.0, 170.0)],
                    rgb(0x00FFFF, 255),
                );
            });
            c.with_clip(r(30.5, 170.0, 230.0, 50.0), |c| {
                c.fill_rounded_rect(r(10.0, 160.0, 120.0, 75.0), 20.0, checker);
                c.with_opacity(0.4, |c| c.stroke_rounded_rect(r(140.0, 160.0, 120.0, 75.0), 15.0, 8.0, lin));
                c.fill_polygon(
                    &[Point::new(200.0, 150.0), Point::new(310.0, 200.0), Point::new(200.0, 235.0)],
                    rgb(0xFFAA00, 255),
                );
                c.fill_area(
                    &[Point::new(100.0, 165.0), Point::new(300.0, 190.0)],
                    &[Point::new(100.0, 230.0)],
                    stripes,
                );
            });
        });
        check_native("many paints", g, |c| {
            // More paint rows than one row of the data texture holds.
            bg(c);
            for i in 0..400 {
                let (x, y) = ((i % 25) as f32 * 12.5 + 3.0, (i / 25) as f32 * 14.5 + 3.0);
                let lin = Paint::Linear { from: Point::new(x, y), to: Point::new(x + 10.0, y + 12.0), stops: stops8 };
                c.fill_rounded_rect(r(x, y, 10.0, 12.0), 3.0, lin);
            }
        });
        assert!(g.list.data.len() > crate::render::list::DATA_WIDTH as usize, "spans several texture rows");
        let image = Bitmap::from_fn(64, 48, |x, y| Color {
            r: (x * 4) as u8,
            g: (y * 5) as u8,
            b: 128,
            a: if (x + y) % 7 == 0 { 80 } else { 255 },
        });
        check("images", g, |c| {
            bg(c);
            c.draw_image(&image, r(10.0, 10.0, 64.0, 48.0), ImageStyle { smooth: false, ..ImageStyle::default() });
            c.draw_image(&image, r(90.0, 10.0, 128.0, 96.0), ImageStyle::default());
            c.draw_image(&image, r(230.0, 10.0, 30.0, 22.0), ImageStyle::default());
            let style = ImageStyle { radius: 12.0, opacity: 0.7, ..ImageStyle::default() };
            c.draw_image(&image, r(20.0, 120.0, 100.0, 80.0), style);
        });
    }
}

#[cfg(test)]
mod partial {
    //! Partial GPU redraws (`Layer`) must give exactly the picture a whole
    //! GPU frame gives, frame after frame, as `tests/partial_redraw.rs`
    //! checks for the CPU. Skipped (passing) without a hardware GPU.

    use super::*;
    use crate::prelude::*;
    use crate::ui::animation;
    use std::time::{Duration, Instant};

    fn font() -> Text {
        Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap()
    }

    fn page() -> Stack {
        let page = Stack::vertical().spacing(12.0).padding(16.0);
        let toolbar = Flow::new().spacing(8.0);
        for i in 0..6 {
            toolbar.add(&Button::new(format!("Action {i}")));
        }
        page.add(&toolbar);
        let row = Stack::horizontal().spacing(12.0);
        row.add(&ProgressRing::new()); // spins: a small change every frame
        row.add(&CheckBox::new("Check"));
        row.add(&Slider::new(0.0, 100.0));
        row.add(&ColorPicker::new());
        page.add(&row);
        let form = Grid::new(4).spacing(8.0);
        for i in 0..4 {
            form.add(&Label::new(format!("Field {i}")));
            form.add(&TextBox::new());
        }
        page.add(&form);
        let rows: Vec<[String; 2]> = (0..30).map(|i| [format!("row {i}"), format!("{}", i * 7)]).collect();
        page.add(&Table::new(["Name", "Value"]).rows(rows));
        page
    }

    fn paint(page: &Stack, c: &mut Canvas, input: &Input, marker: f32) {
        c.clear(Color::rgb(0xf0f0f0));
        page.paint(c, input);
        // Shapes drawn on the GPU and as CPU masks, moving a little.
        c.fill_circle(Point::new(marker, 380.0), 9.5, Color::rgba(0xFF3300, 200));
        let fade = Paint::linear(
            Point::new(marker, 0.0),
            Point::new(marker + 60.0, 0.0),
            Color::rgb(0x3366FF),
            Color::rgba(0x33CC88, 90),
        );
        c.fill_rounded_rect(Rect::new(Point::new(marker, 395.0), Size::new(60.3, 20.6)), 5.0, fade);
        let card = Rect::new(Point::new(marker + 80.0, 390.0), Size::new(70.0, 30.0));
        c.draw_shadow(card, 6.0, Shadow::new(6.0, 20.0, Color::rgba(0x000000, 120)));
        c.stroke_dashed_rounded_rect(card, 6.0, 2.0, Dash::new(5.0, 4.0), Color::rgb(0x3366FF));
    }

    #[test]
    fn partial_gpu_redraws_match_full_gpu_redraws() {
        let Ok(mut g) = Gpu::headless(Backend::Vulkan).map_err(|e| eprintln!("no GPU: skipping ({e})")) else {
            return;
        };
        let text = font();
        let page = page();
        let mut layer = Layer::new();
        let start = Instant::now();
        let mut frame = 0u32;
        // Size changes (a new layer texture) and a scale change redraw whole.
        for (w, h, scale) in [(900u32, 700u32, 1.0f32), (900, 700, 1.5), (720, 650, 1.5)] {
            let logical = Size::new(w as f32 / scale, h as f32 / scale);
            page.layout(&text, Point::ZERO, Constraints::tight(logical));
            let (mut partial_frames, mut skipped) = (0, 0);
            // The pointer sweeps across the page, hovering one widget after
            // another; every third frame nothing moves.
            let path: Vec<Option<Point>> = (0..30)
                .map(|i| Some(Point::new(20.0 + (i / 3 * 3) as f32 * 21.0, 20.0 + (i / 3 * 3) as f32 * 16.0)))
                .chain([None, None])
                .collect();
            for (i, mouse) in path.into_iter().enumerate() {
                let input = Input { mouse, ..Input::default() };
                let marker = 40.0 + (i / 2) as f32 * 3.7;
                // The clock (spinner) only moves on even frames.
                frame += (i % 2 == 0) as u32;
                animation::begin_frame(start + Duration::from_millis(16 * frame as u64));
                let drawn = g.frames_drawn;
                let got = g.render_layer_offscreen(&mut layer, w, h, scale, &text, |c| paint(&page, c, &input, marker));
                let cmds = g.list.cmds.len();
                let unchanged = g.frames_drawn == drawn;
                let want = g.render_offscreen(w, h, scale, &text, |c| paint(&page, c, &input, marker));
                animation::end_frame();
                if unchanged {
                    skipped += 1;
                } else if cmds < g.list.cmds.len() / 2 {
                    partial_frames += 1;
                }
                let diff = got.iter().zip(&want).filter(|(a, b)| a != b).count();
                assert_eq!(diff, 0, "{w}x{h} at {scale}, frame {i}: {diff} pixels differ ({})", g.name);
            }
            eprintln!("{w}x{h} at {scale}: {partial_frames} partial frames, {skipped} unchanged ({})", g.name);
            assert!(partial_frames > 10, "only {partial_frames} frames were partial");
            assert!(skipped > 0, "no frame was unchanged");
        }
    }

    #[test]
    fn unchanged_frame_does_no_gpu_work() {
        let Ok(mut g) = Gpu::headless(Backend::Vulkan).map_err(|e| eprintln!("no GPU: skipping ({e})")) else {
            return;
        };
        let text = font();
        let page = page();
        page.layout(&text, Point::ZERO, Constraints::tight(Size::new(900.0, 700.0)));
        animation::begin_frame(Instant::now());
        let mut layer = Layer::new();
        let input = Input::default();
        let draw = |g: &mut Gpu, layer: &mut Layer| {
            let (frames, recorded) = (g.frames_drawn, g.list.frame);
            let enc = g.draw_layer(layer, 900, 700, 1.0, &text, &mut |c: &mut Canvas| paint(&page, c, &input, 50.0));
            (enc.is_some(), g.frames_drawn - frames, g.list.frame - recorded)
        };
        assert_eq!(draw(&mut g, &mut layer), (true, 1, 1), "first frame draws");
        // Nothing changed: no display list recorded, nothing encoded.
        assert_eq!(draw(&mut g, &mut layer), (false, 0, 0));
        assert_eq!(draw(&mut g, &mut layer), (false, 0, 0));
        animation::end_frame();
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::prelude::*;

    #[test]
    #[ignore]
    fn time_dashboard() {
        let Ok(mut g) = Gpu::headless(Backend::Vulkan) else { return };
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let page = Stack::vertical().spacing(12.0).padding(16.0);
        let toolbar = Flow::new().spacing(8.0);
        for i in 0..12 {
            toolbar.add(&Button::new(format!("Action {i}")));
        }
        page.add(&toolbar);
        let rows: Vec<[String; 3]> =
            (0..500).map(|i| [format!("row {i}"), format!("{}", i * 7), "ok".into()]).collect();
        page.add(&Table::new(["Name", "Value", "Status"]).rows(rows));
        page.layout(&text, Point::ZERO, Constraints::tight(Size::new(1920.0, 1080.0)));
        let paint = |c: &mut Canvas| {
            c.clear(Color::rgb(0xffffff));
            page.paint(c, &Input::default());
        };
        let _ = g.render_offscreen(1920, 1080, 1.0, &text, paint);
        let t = std::time::Instant::now();
        for _ in 0..20 {
            g.record(1920, 1080, 1.0, &text, &mut |c: &mut Canvas| paint(c), None);
        }
        let rec = t.elapsed() / 20;
        let t = std::time::Instant::now();
        for _ in 0..20 {
            let _ = g.render_offscreen(1920, 1080, 1.0, &text, paint);
        }
        let full = t.elapsed() / 20;
        let mut buf = vec![0u32; 1920 * 1080];
        let t = std::time::Instant::now();
        for _ in 0..20 {
            paint(&mut Canvas::new(&mut buf, 1920, 1080, 1.0, &text));
        }
        eprintln!("GPU record {rec:?}, GPU frame incl. 8MB readback {full:?}, CPU full frame {:?}", t.elapsed() / 20);
    }

    /// CPU time per frame on a big window: the whole frame (record the
    /// display list, encode, submit) against an unchanged frame and one
    /// where a hovered button changes. Run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_partial() {
        let Ok(mut g) = Gpu::headless(Backend::Vulkan) else { return };
        let text = Text::from_bytes(include_bytes!("../../../tests/fonts/DejaVuSans.ttf").to_vec()).unwrap();
        let (w, h) = (2560u32, 1040u32);
        let page = Stack::vertical().spacing(12.0).padding(16.0);
        let toolbar = Flow::new().spacing(8.0);
        for i in 0..12 {
            toolbar.add(&Button::new(format!("Action {i}")));
        }
        page.add(&toolbar);
        let rows: Vec<[String; 3]> =
            (0..500).map(|i| [format!("row {i}"), format!("{}", i * 7), "ok".into()]).collect();
        page.add(&Table::new(["Name", "Value", "Status"]).rows(rows));
        page.layout(&text, Point::ZERO, Constraints::tight(Size::new(w as f32, h as f32)));
        let paint = |c: &mut Canvas, input: &Input| {
            c.clear(Color::rgb(0xffffff));
            page.paint(c, input);
        };
        let target = g.device.create_texture(&wgpu::TextureDescriptor {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ..texture_desc(w, h, g.format)
        });
        let view = target.create_view(&Default::default());
        let none = Input::default();
        let n = 50;
        let mut whole = || {
            let t = std::time::Instant::now();
            for _ in 0..n {
                g.record(w, h, 1.0, &text, &mut |c: &mut Canvas| paint(c, &none), None);
                let enc = g.encode(&view, w, h, true);
                g.queue.submit([enc.finish()]);
            }
            let _ = g.device.poll(wgpu::PollType::wait_indefinitely());
            t.elapsed() / n
        };
        let full = whole();
        let mut layer = Layer::new();
        let frame = |g: &mut Gpu, layer: &mut Layer, input: &Input| {
            if let Some(enc) = g.draw_layer(layer, w, h, 1.0, &text, &mut |c: &mut Canvas| paint(c, input)) {
                g.queue.submit([enc.finish()]);
            }
        };
        frame(&mut g, &mut layer, &none);
        let t = std::time::Instant::now();
        for _ in 0..n {
            frame(&mut g, &mut layer, &none);
        }
        let unchanged = t.elapsed() / n;
        // The pointer goes back and forth between two toolbar buttons.
        let at = [
            Input { mouse: Some(Point::new(40.0, 30.0)), ..none },
            Input { mouse: Some(Point::new(160.0, 30.0)), ..none },
        ];
        let drawn = g.frames_drawn;
        let t = std::time::Instant::now();
        for i in 0..n {
            frame(&mut g, &mut layer, &at[i as usize % 2]);
        }
        let _ = g.device.poll(wgpu::PollType::wait_indefinitely());
        let small = t.elapsed() / n;
        assert_eq!(g.frames_drawn - drawn, n as u64, "every hover frame changed something");
        eprintln!("{w}x{h}: whole frame {full:?}, unchanged {unchanged:?}, hover change {small:?} ({})", g.name);
    }
}
