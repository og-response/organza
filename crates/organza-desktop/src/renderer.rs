//! wgpu: one pipeline, one vertex buffer per layer that is written only when
//! the layer's version changes, one draw per plan item. Each frame is encoded
//! and submitted at once, so one uniform buffer serves every item.
//!
//! On a software adapter (WARP, lavapipe, llvmpipe) the CPU shades every
//! pixel, and three things change: the kinds that read no texture draw with a
//! second pipeline whose shader reads none, each call's instances are drawn in
//! batches of one pipeline ([`crate::batch`]), and a frame is drawn over the
//! last one only where it changed ([`crate::damage`]). None changes a pixel.

use std::io;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use organza::hash::FastMap;
use organza::scene::{Instance, buffer_room};
use organza::{Color, ImageId, Trim, Ui};

use crate::atlas::{Atlas, Kind, SharedAtlas};
use organza_shell::damage::{Frame, Px, Tracker};

/// The bytes one item's uniforms take, and the stride they are placed at:
/// a dynamic offset must be a multiple of the adapter's alignment, and 256
/// is a multiple of every alignment an adapter reports.
const UNIFORM_SIZE: usize = 80;
const UNIFORM_STRIDE: usize = 256;
/// The smallest vertex buffer: a layer with no instances still gets one.
const MIN_BUFFER: u64 = 64;
const INSTANCE_SIZE: usize = std::mem::size_of::<Instance>();
/// A write to a buffer costs about as much as copying this many more instances,
/// so closer changes share one write.
const WRITE_GAP: u32 = 256;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Uint32, 4 => Uint32, 5 => Float32, 6 => Uint32,
];

/// The vertex buffer of one layer, and the layer version it holds.
#[derive(Default)]
struct GpuLayer {
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
    version: u64,
    /// On a software adapter: the instance each position of the buffer holds
    /// (the layer's instances in batch order, see [`crate::batch`]), and the
    /// batches of each draw call, by its first instance: its length and its
    /// batches as (from, to, reads a texture), positions in the buffer.
    order: Vec<u32>,
    batches: Batches,
}

/// The batches of a layer's draw calls, by their first instance: the call's
/// length and its batches as (from, to, reads a texture), buffer positions.
type Batches = FastMap<u32, (u32, Vec<(u32, u32, bool)>)>;

/// Draws a [`Ui`] with wgpu. One `Renderer` draws one `Ui` for its whole
/// life: it keeps the GPU buffers of that Ui's layers and its image textures.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The formats a window's surface can take, empty when there is no window.
    surface_formats: Vec<wgpu::TextureFormat>,
    /// The surface has a size and wgpu took it, so it can be drawn.
    configured: bool,
    alpha_mode: wgpu::CompositeAlphaMode,
    pipeline: wgpu::RenderPipeline,
    /// On a software adapter, the pipeline of the kinds that read no texture
    /// (`fs_shape`): see [`crate::batch`].
    shape_pipeline: Option<wgpu::RenderPipeline>,
    uniform_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The glyph atlases, shared with the text system that writes them.
    mask_atlas: SharedAtlas,
    colour_atlas: SharedAtlas,
    /// The groups of the atlases (0 and 1), made again when an atlas changes.
    /// Before an atlas is made its group reads a one-texel placeholder that
    /// is clear, so glyph instances draw nothing.
    mask_group: wgpu::BindGroup,
    colour_group: wgpu::BindGroup,
    empty_mask: wgpu::TextureView,
    empty_colour: wgpu::TextureView,
    /// The atlases' generations when their groups were last made.
    generations: (u64, u64),
    /// The picture group (2) for items with no image.
    blank: wgpu::BindGroup,
    /// The picture group of each image. A group holds its view, and the view
    /// its texture. It is made once and no atlas change makes it again.
    images: FastMap<ImageId, wgpu::BindGroup>,
    /// How many images may be alive at once: what the DX12 descriptor heap holds,
    /// see [`image_capacity`]. No cap on other backends.
    image_cap: usize,
    /// Images removed whose bind groups the GPU may still read, so that their
    /// descriptors are not free yet. Counted against the cap until the work
    /// that could read them is done.
    retiring: Arc<AtomicUsize>,
    layers: Vec<GpuLayer>,
    /// The uniform buffer, its capacity and its group (3), which holds the
    /// buffer and the sampler. Made again only when the buffer grows.
    uniforms: Option<(wgpu::Buffer, u64, wgpu::BindGroup)>,
    clear: wgpu::Color,
    /// The texture [`Renderer::draw_offscreen`] draws into, kept between calls.
    offscreen: Option<(wgpu::Texture, wgpu::TextureView, (usize, usize))>,
    /// Uncaptured wgpu errors. Kept, not panicked on, so that they reach a test.
    errors: Arc<Mutex<Vec<String>>>,
    /// Partial redraw, on a software adapter only: see [`crate::damage`].
    partial: Option<Partial>,
    /// Off in a test that draws the same page without the shortcuts that must
    /// not change a pixel: the backdrop clear and the shader's early returns.
    #[cfg(test)]
    shortcuts: Shortcuts,
    #[cfg(test)]
    layer_uploads: usize,
    #[cfg(test)]
    written_bytes: usize,
    #[cfg(test)]
    image_uploads: usize,
    #[cfg(test)]
    atlas_groups: usize,
    #[cfg(test)]
    partial_frames: usize,
}

/// What a renderer that redraws only the damage keeps between frames.
struct Partial {
    tracker: Tracker,
    /// The last frame of the window, drawn over and copied to the surface.
    canvas: Option<(wgpu::Texture, wgpu::TextureView, (usize, usize))>,
    /// One instance, the backdrop's colour over the whole target, that
    /// stands in for the clear inside the damage.
    ground: wgpu::Buffer,
    /// The target the tracker follows: the window (true) or the offscreen texture.
    window: bool,
}

/// Whether a renderer on a `software` adapter redraws only what changed: on a
/// software adapter (WARP, lavapipe, llvmpipe) every pixel shaded costs CPU
/// time; on a GPU a whole frame costs less than the bookkeeping saves.
/// `ORGANZA_PARTIAL_REDRAW=1` turns it on everywhere, `=0` off.
fn wants_partial(software: bool) -> bool {
    setting("ORGANZA_PARTIAL_REDRAW").unwrap_or(software)
}

/// Whether `info` is a software adapter, which shades on the CPU: WARP,
/// lavapipe, llvmpipe. `ORGANZA_SOFTWARE=1` treats any adapter as one, `=0` none.
fn is_software(info: &wgpu::AdapterInfo) -> bool {
    setting("ORGANZA_SOFTWARE").unwrap_or(info.device_type == wgpu::DeviceType::Cpu)
}

/// `name` set to 1 (true) or 0 (false). In tests, the test's own setting:
/// tests run alike on every adapter, and turn these on themselves.
fn setting(name: &str) -> Option<bool> {
    #[cfg(test)]
    return Some(if name == "ORGANZA_SOFTWARE" { SOFTWARE.get() } else { PARTIAL.get() });
    #[cfg(not(test))]
    match std::env::var(name).as_deref() {
        Ok("1") => Some(true),
        Ok("0") => Some(false),
        _ => None,
    }
}

/// The instance of every renderer that has no window.
static INSTANCE: OnceLock<wgpu::Instance> = OnceLock::new();

/// Held while an adapter is requested and a device is made. On Linux the
/// Vulkan loader crashes (SIGSEGV in `vkEnumeratePhysicalDevices`) when several
/// threads enumerate adapters at once, so only one thread does it at a time.
static SETUP: Mutex<()> = Mutex::new(());

fn io_error(what: &str, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{what}: {error}"))
}

/// Whether a lost device ends the process. Only a device the app destroyed
/// itself is left alone.
fn exits_on_device_loss(reason: wgpu::DeviceLostReason) -> bool {
    !matches!(reason, wgpu::DeviceLostReason::Destroyed)
}

/// The alpha mode of a surface: opaque when the surface offers it, since the
/// window has no transparency, and otherwise the first mode it lists.
fn pick_alpha_mode(modes: &[wgpu::CompositeAlphaMode]) -> wgpu::CompositeAlphaMode {
    if modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        return wgpu::CompositeAlphaMode::Opaque;
    }
    modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto)
}

/// The size of the DX12 descriptor heap on Windows. wgpu sizes the heap by
/// `max_non_sampler_bindings`, one million by default, and the heap is paid for
/// whether it is used or not. See [`image_capacity`] for the images it holds.
const DX12_BINDINGS: u32 = 16_384;

/// Descriptors kept free for the other groups: the uniform group, the two atlas
/// groups and the blank one take one each, and a group that an atlas change
/// or a bigger uniform buffer replaces keeps its descriptor until the GPU is
/// done with the frames that read it.
const DX12_RESERVED_DESCRIPTORS: usize = 256;

/// How many images may be alive at once with a DX12 descriptor heap of
/// `bindings` descriptors. An image group holds one texture, so one descriptor
/// (wgpu-hal 30.0.2 `dx12/device.rs` `create_bind_group`, line 1634: a texture
/// takes one view; a sampler would add a view of a buffer of sampler indices,
/// line 1762). Every group the renderer makes holds one descriptor, so the heap
/// cannot be too fragmented to take the next one. A full heap makes wgpu lose
/// the device, so the renderer never asks for a bind group past this number.
fn image_capacity(bindings: u32) -> usize {
    (bindings as usize).saturating_sub(DX12_RESERVED_DESCRIPTORS)
}

/// The device a renderer asks for, with the adapter's limits. Windows asks for
/// less memory, see [`device_descriptor_for`]. Other systems keep wgpu's defaults.
fn device_descriptor(limits: wgpu::Limits) -> wgpu::DeviceDescriptor<'static> {
    device_descriptor_for(limits, cfg!(windows))
}

/// The device for `limits`. With `windows`, DX12 gets a descriptor heap of
/// [`DX12_BINDINGS`] (a lower limit of the adapter stays) and device memory in
/// blocks of 1 to 4 MiB, where wgpu reserves large blocks up front.
///
/// An app with more live images than the heap holds does not lose the device:
/// the renderer stops at [`image_capacity`] and the images past it are not
/// drawn, see `Renderer::upload_image`.
fn device_descriptor_for(mut limits: wgpu::Limits, windows: bool) -> wgpu::DeviceDescriptor<'static> {
    let mut memory_hints = wgpu::MemoryHints::default();
    if windows {
        limits.max_non_sampler_bindings = limits.max_non_sampler_bindings.min(DX12_BINDINGS);
        memory_hints = wgpu::MemoryHints::Manual { suballocated_device_memory_block_size: (1 << 20)..(4 << 20) };
    }
    wgpu::DeviceDescriptor { required_limits: limits, memory_hints, ..Default::default() }
}

/// `descriptor` without the validation of indirect draws. Organza draws no
/// indirect, and the validation compiles extra shaders when the instance starts.
/// Every other flag stays.
pub(crate) fn without_indirect_validation(mut descriptor: wgpu::InstanceDescriptor) -> wgpu::InstanceDescriptor {
    descriptor.flags.remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    descriptor
}

/// The window's size in device pixels: the viewport in logical pixels times the scale.
fn pixel_size(ui: &Ui) -> (usize, usize) {
    let viewport = ui.viewport();
    let scale = f64::from(ui.scale());
    let pixels = |points: f32| (f64::from(points) * scale).round() as usize;
    (pixels(viewport.w), pixels(viewport.h))
}

impl Renderer {
    /// A renderer on the first GPU that wgpu finds. An error when there is no
    /// usable adapter, device, shader or pipeline. Safe to call from several
    /// threads at once: they share one instance and set up one at a time.
    pub fn new() -> io::Result<Renderer> {
        let instance = INSTANCE.get_or_init(|| {
            let _setup = SETUP.lock().unwrap_or_else(PoisonError::into_inner);
            wgpu::Instance::new(without_indirect_validation(wgpu::InstanceDescriptor::new_without_display_handle()))
        });
        Renderer::on(instance, None)
    }

    /// A renderer on a GPU that can present to `surface`, for a window. The
    /// surface must have the format the pipeline draws, checked by
    /// [`Renderer::configure`].
    pub(crate) fn for_surface(instance: &wgpu::Instance, surface: &wgpu::Surface<'_>) -> io::Result<Renderer> {
        Renderer::on(instance, Some(surface))
    }

    /// A renderer on the GPU that `instance` finds, compatible with `surface`
    /// when one is given.
    fn on(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> io::Result<Renderer> {
        let setup = SETUP.lock().unwrap_or_else(PoisonError::into_inner);
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        };
        let adapter =
            pollster::block_on(instance.request_adapter(&options)).map_err(|e| io_error("no usable GPU", e))?;
        let (surface_formats, alpha_mode, copies_in) = match surface {
            Some(surface) => {
                let caps = surface.get_capabilities(&adapter);
                let copies_in = caps.usages.contains(wgpu::TextureUsages::COPY_DST);
                (caps.formats, pick_alpha_mode(&caps.alpha_modes), copies_in)
            }
            None => (Vec::new(), wgpu::CompositeAlphaMode::Auto, true),
        };
        let software = is_software(&adapter.get_info());
        let partial = wants_partial(software) && copies_in;
        let descriptor = device_descriptor(adapter.limits());
        let image_cap = if adapter.get_info().backend == wgpu::Backend::Dx12 {
            image_capacity(descriptor.required_limits.max_non_sampler_bindings)
        } else {
            usize::MAX
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&descriptor)).map_err(|e| io_error("no GPU device", e))?;
        drop(setup);
        if surface.is_some() {
            device.set_device_lost_callback(|reason, message| {
                if exits_on_device_loss(reason) {
                    eprintln!("organza: the GPU device was lost: {message}");
                    std::process::exit(1);
                }
            });
        }

        let errors = Arc::new(Mutex::new(Vec::new()));
        let sink = errors.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            if let Ok(mut list) = sink.lock() {
                list.push(error.to_string());
            }
        }));

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("organza"),
            source: wgpu::ShaderSource::Wgsl(shader_source()),
        });
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("organza uniforms"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_SIZE as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("organza texture"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("organza"),
            bind_group_layouts: &[
                Some(&texture_layout),
                Some(&texture_layout),
                Some(&texture_layout),
                Some(&uniform_layout),
            ],
            immediate_size: 0,
        });
        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: INSTANCE_SIZE as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        };
        let make_pipeline = |fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("organza"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(instance_layout.clone())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make_pipeline("fs");
        let shape_pipeline = software.then(|| make_pipeline("fs_shape"));
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(io_error("the shader does not build", error));
        }

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let empty_mask = placeholder(&device, wgpu::TextureFormat::R8Unorm);
        let empty_colour = placeholder(&device, wgpu::TextureFormat::Rgba8Unorm);
        let blank = texture_group(&device, &texture_layout, &empty_mask);
        let mask_group = texture_group(&device, &texture_layout, &empty_mask);
        let colour_group = texture_group(&device, &texture_layout, &empty_colour);
        let partial = partial.then(|| Partial {
            tracker: tracker(),
            canvas: None,
            ground: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("organza ground"),
                size: INSTANCE_SIZE as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            window: false,
        });
        let mask_atlas = Atlas::shared(&device, &queue, Kind::Mask);
        let colour_atlas = Atlas::shared(&device, &queue, Kind::Colour);
        Ok(Renderer {
            device,
            queue,
            surface_formats,
            configured: false,
            alpha_mode,
            pipeline,
            shape_pipeline,
            uniform_layout,
            texture_layout,
            sampler,
            mask_atlas,
            colour_atlas,
            mask_group,
            colour_group,
            empty_mask,
            empty_colour,
            generations: (0, 0),
            blank,
            images: FastMap::default(),
            image_cap,
            retiring: Arc::new(AtomicUsize::new(0)),
            layers: Vec::new(),
            uniforms: None,
            clear: wgpu::Color { r: 1., g: 1., b: 1., a: 1. },
            offscreen: None,
            errors,
            partial,
            #[cfg(test)]
            shortcuts: SHORTCUTS.get(),
            #[cfg(test)]
            layer_uploads: 0,
            #[cfg(test)]
            written_bytes: 0,
            #[cfg(test)]
            image_uploads: 0,
            #[cfg(test)]
            atlas_groups: 0,
            #[cfg(test)]
            partial_frames: 0,
        })
    }

    /// The device and queue the atlases are made and written with.
    #[cfg(test)]
    pub(crate) fn gpu(&self) -> (&wgpu::Device, &wgpu::Queue) {
        (&self.device, &self.queue)
    }

    /// The two glyph atlases, for the text system to write into.
    pub(crate) fn atlases(&self) -> (SharedAtlas, SharedAtlas) {
        (self.mask_atlas.clone(), self.colour_atlas.clone())
    }

    /// Makes the group of an atlas again when its texture has changed: a new
    /// texture, a grown one or one that started over. One group per changed
    /// atlas, and no image group: an image's picture is a group of its own.
    fn sync_atlases(&mut self) {
        let generations = (self.mask_atlas.borrow().generation(), self.colour_atlas.borrow().generation());
        if generations.0 != self.generations.0 {
            let view = self.mask_atlas.borrow().view().cloned().unwrap_or_else(|| self.empty_mask.clone());
            self.mask_group = texture_group(&self.device, &self.texture_layout, &view);
            #[cfg(test)]
            {
                self.atlas_groups += 1;
            }
        }
        if generations.1 != self.generations.1 {
            let view = self.colour_atlas.borrow().view().cloned().unwrap_or_else(|| self.empty_colour.clone());
            self.colour_group = texture_group(&self.device, &self.texture_layout, &view);
            #[cfg(test)]
            {
                self.atlas_groups += 1;
            }
        }
        self.generations = generations;
    }

    /// Sets the colour that each frame is cleared to before it is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = wgpu::Color { r: colour.r as f64, g: colour.g as f64, b: colour.b as f64, a: colour.a as f64 };
    }

    /// Writes `layer`'s instances to its vertex buffer, unless the buffer
    /// already holds this version. The buffer grows to [`buffer_room`],
    /// and is made smaller when the layer has shrunk by four times.
    /// An old buffer gets the ranges that changed since its version, and a new
    /// one gets every instance.
    fn upload(&mut self, ui: &Ui, layer: u32, plan: &[organza::scene::DrawItem]) {
        let (instances, version) = ui.layer_instances(layer);
        let gpu = &mut self.layers[layer as usize];
        if gpu.buffer.is_some() && gpu.version == version {
            return;
        }
        let bytes = (instances.len() * INSTANCE_SIZE).max(MIN_BUFFER as usize) as u64;
        let mut since = gpu.version;
        if gpu.buffer.is_none() || gpu.capacity < bytes || gpu.capacity > 4 * bytes {
            gpu.capacity = buffer_room(bytes as usize) as u64;
            gpu.buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("organza layer"),
                size: gpu.capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            // No version of a new buffer is kept by the layer, so 0 has no answer: every instance is copied.
            since = 0;
        }
        if self.shape_pipeline.is_some() {
            // In batch order the whole layer is written again: on a software
            // adapter that copy is a small part of the frame.
            let calls = plan.iter().filter(|item| item.layer == layer);
            let (order, batches) = batch_order(instances, calls, ui.scale());
            let ordered: Vec<Instance> = order.iter().map(|&i| instances[i as usize]).collect();
            if let Some(buffer) = &gpu.buffer {
                self.queue.write_buffer(buffer, 0, &instance_bytes(&ordered));
            }
            (gpu.order, gpu.batches) = (order, batches);
            gpu.version = version;
            return;
        }
        let ranges =
            ui.layer_changes(layer, since).unwrap_or_else(|| std::iter::once(0..instances.len() as u32).collect());
        if let Some(buffer) = &gpu.buffer {
            for range in join_close(ranges).iter().filter(|r| !r.is_empty()) {
                let bytes = instance_bytes(&instances[range.start as usize..range.end as usize]);
                self.queue.write_buffer(buffer, range.start as u64 * INSTANCE_SIZE as u64, &bytes);
                #[cfg(test)]
                {
                    self.written_bytes += bytes.len();
                }
            }
        }
        gpu.version = version;
        #[cfg(test)]
        {
            self.layer_uploads += 1;
        }
    }

    /// Drops the buffers of removed layers and the textures of removed images.
    fn release(&mut self, ui: &Ui) {
        self.layers.resize_with(ui.layer_slots(), Default::default);
        for (slot, gpu) in self.layers.iter_mut().enumerate() {
            if !ui.layer_live(slot as u32) {
                *gpu = GpuLayer::default();
            }
        }
        let before = self.images.len();
        self.images.retain(|id, _| ui.image(*id).is_some());
        let removed = before - self.images.len();
        self.retire(removed);
    }

    /// Counts `removed` images against the cap until the GPU is done with them.
    fn retire(&self, removed: usize) {
        if removed > 0 {
            self.retiring.fetch_add(removed, Ordering::Relaxed);
            let retiring = self.retiring.clone();
            self.queue.on_submitted_work_done(move || {
                retiring.fetch_sub(removed, Ordering::Relaxed);
            });
        }
    }

    /// Gives GPU memory back that a window at rest does not need: the
    /// offscreen target and the buffers of every layer, and for
    /// [`Trim::Hidden`] the images and the kept canvas too. The next frame
    /// copies the instances it draws from the `Ui` again. Call it
    /// right after [`Ui::trim_memory`], which empties the atlases.
    pub fn trim(&mut self, how: Trim) {
        self.offscreen = None;
        self.layers = Vec::new();
        if how == Trim::Hidden {
            self.uniforms = None;
            let images = std::mem::take(&mut self.images).len();
            self.retire(images);
            if let Some(partial) = &mut self.partial {
                partial.canvas = None;
                partial.tracker = tracker();
            }
            self.sync_atlases();
        }
        // wgpu frees what was dropped when it next looks, and no frame comes to make it look.
        // An error here is a lost device, which the next frame reports.
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// Makes the picture group of an image, uploading its pixels the first
    /// time it is drawn. An image that has no pixels is not drawn. An image
    /// past the cap (on DX12, what the descriptor heap holds, counting the
    /// removed images the GPU may still read) is not drawn either, and is tried
    /// again on the next frame. The cap is ours because a full heap would make
    /// wgpu lose the device. The other images are not affected.
    fn upload_image(&mut self, ui: &Ui, id: ImageId) {
        if self.images.contains_key(&id) {
            return;
        }
        let Some(image) = ui.image(id) else { return };
        let (width, height) = (image.width, image.height);
        if width == 0 || height == 0 {
            return;
        }
        if self.images.len() + self.retiring.load(Ordering::Relaxed) >= self.image_cap {
            return;
        }
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let texture = texture(&self.device, "organza image", (width, height), wgpu::TextureFormat::Rgba8Unorm, usage);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = texture_group(&self.device, &self.texture_layout, &view);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.images.insert(id, group);
        #[cfg(test)]
        {
            self.image_uploads += 1;
        }
    }

    /// Draws the plan of `ui` into a new texture of `width` by `height`
    /// pixels and returns its bytes: BGRA, premultiplied, rows packed, top
    /// first. An empty size gives no bytes. A size above the largest texture
    /// is an `InvalidInput` error.
    pub fn capture(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let largest = self.device.limits().max_texture_dimension_2d as usize;
        if width > largest || height > largest {
            let message = format!("{width} by {height} is larger than the largest texture, {largest} by {largest}");
            return Err(io::Error::new(io::ErrorKind::InvalidInput, message));
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let target = texture(&self.device, "organza capture", (width as u32, height as u32), FORMAT, usage);

        self.release(ui);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("organza") });
        self.record(ui, &view, &mut encoder, (width, height), None);
        let bytes = read_back(&self.device, &self.queue, encoder, &target, (0, 0), (width as u32, height as u32), 4)?;
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(io_error("wgpu reported an error", error));
        }
        let uncaptured = self.take_errors();
        if !uncaptured.is_empty() {
            return Err(io::Error::other(format!("wgpu reported: {}", uncaptured.join("; "))));
        }
        Ok(bytes)
    }

    /// Draws the plan into a kept texture of `width` by `height` pixels and
    /// waits until the GPU is done, reading nothing back. A benchmark of the
    /// GPU's share of a frame times this call.
    pub fn draw_offscreen(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        if self.offscreen.as_ref().is_none_or(|(_, _, size)| *size != (width, height)) {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
            let target = texture(&self.device, "organza offscreen", (width as u32, height as u32), FORMAT, usage);
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            self.offscreen = Some((target, view, (width, height)));
        }
        self.release(ui);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("organza offscreen") });
        let view = self.offscreen.as_ref().map(|(_, view, _)| view.clone()).expect("made above");
        match self.partial.take() {
            Some(mut partial) => {
                if partial.window {
                    partial.tracker = tracker();
                    partial.window = false;
                }
                let frame = self.next_frame(&mut partial.tracker, ui, (width, height));
                self.record(ui, &view, &mut encoder, (width, height), Some((&partial, &frame)));
                self.partial = Some(partial);
            }
            None => self.record(ui, &view, &mut encoder, (width, height), None),
        }
        self.queue.submit([encoder.finish()]);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| io::Error::other(format!("wgpu could not wait: {error}")))?;
        let uncaptured = self.take_errors();
        if !uncaptured.is_empty() {
            return Err(io::Error::other(format!("wgpu reported: {}", uncaptured.join("; "))));
        }
        Ok(())
    }

    /// Sizes `surface` to `width` by `height` pixels, with the pipeline's
    /// format and a frame latency of two, paced by the display (Fifo). A zero
    /// size configures nothing, and nothing is drawn until a size that is not
    /// zero. A surface that cannot take the pipeline's format is an error, and
    /// so is a configuration wgpu refuses.
    pub(crate) fn configure(&mut self, surface: &wgpu::Surface<'_>, width: u32, height: u32) -> io::Result<()> {
        self.configured = false;
        if width == 0 || height == 0 {
            return Ok(());
        }
        if !self.surface_formats.contains(&FORMAT) {
            return Err(io::Error::other("the window has no BGRA8 surface format, which the renderer draws"));
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(
            &self.device,
            &wgpu::SurfaceConfiguration {
                usage: if self.partial.is_some() {
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST
                } else {
                    wgpu::TextureUsages::RENDER_ATTACHMENT
                },
                format: FORMAT,
                width,
                height,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: self.alpha_mode,
                color_space: wgpu::SurfaceColorSpace::Auto,
                view_formats: vec![],
            },
        );
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(io_error("the window's surface cannot be configured", error));
        }
        self.configured = true;
        Ok(())
    }

    /// Draws the plan of `ui` into the surface's next texture and presents it.
    /// Returns false when no texture was given this time (the surface has no
    /// size yet, it was lost or outdated, which is configured again, or the display is busy), so the
    /// caller asks for the frame again.
    pub(crate) fn present(&mut self, ui: &Ui, surface: &wgpu::Surface<'_>) -> io::Result<bool> {
        if !self.configured {
            return Ok(false);
        }
        let texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                let (width, height) = pixel_size(ui);
                self.configure(surface, width as u32, height as u32)?;
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            other => return Err(io::Error::other(format!("the surface is unusable: {other:?}"))),
        };
        let (width, height) = pixel_size(ui);
        self.release(ui);
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("organza window") });
        match self.partial.take() {
            Some(mut partial) => {
                if !partial.window {
                    partial.tracker = tracker();
                    partial.window = true;
                }
                // The canvas has the surface's size, so that the copy covers it.
                let size = texture.texture.size();
                let size = (size.width as usize, size.height as usize);
                if partial.canvas.as_ref().is_none_or(|(_, _, at)| *at != size) {
                    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
                    let canvas =
                        self::texture(&self.device, "organza canvas", (size.0 as u32, size.1 as u32), FORMAT, usage);
                    let view = canvas.create_view(&wgpu::TextureViewDescriptor::default());
                    partial.canvas = Some((canvas, view, size));
                }
                let (canvas, view, _) = partial.canvas.clone().expect("made above");
                let frame = self.next_frame(&mut partial.tracker, ui, size);
                self.record(ui, &view, &mut encoder, size, Some((&partial, &frame)));
                encoder.copy_texture_to_texture(
                    canvas.as_image_copy(),
                    texture.texture.as_image_copy(),
                    wgpu::Extent3d { width: size.0 as u32, height: size.1 as u32, depth_or_array_layers: 1 },
                );
                self.partial = Some(partial);
            }
            None => {
                let view = texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
                self.record(ui, &view, &mut encoder, (width, height), None);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        let uncaptured = self.take_errors();
        if !uncaptured.is_empty() {
            return Err(io::Error::other(format!("wgpu reported: {}", uncaptured.join("; "))));
        }
        Ok(true)
    }

    /// Records the draw calls of the plan into `encoder`, clearing `target`
    /// first. Uploads what the plan needs before any pass borrows the buffers.
    fn record(
        &mut self,
        ui: &Ui,
        target: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        size: (usize, usize),
        partial: Option<(&Partial, &Frame)>,
    ) {
        self.sync_atlases();
        let _ = self.device.poll(wgpu::PollType::Poll);
        let plan = ui.plan();
        for item in plan {
            self.upload(ui, item.layer, plan);
            if let Some(id) = item.image {
                self.upload_image(ui, id);
            }
        }
        let scale = ui.scale();
        let (tw, th) = size;
        let atlas_sizes = (self.mask_atlas.borrow().size(), self.colour_atlas.borrow().size());
        let uniform_group = self.uniform_group(&uniform_bytes(plan, scale, size, atlas_sizes));
        // A page's background usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(tw, th);
        #[cfg(test)]
        let backdrop = backdrop.filter(|_| self.shortcuts.backdrop);
        let clear = backdrop.map_or(self.clear, |c| {
            let channel = |shift: u32| f64::from((c >> shift) & 0xff) / 255.;
            wgpu::Color { r: channel(0), g: channel(8), b: channel(16), a: 1. }
        });

        // A partial frame draws over the last one, inside its damage only. The
        // ground, the backdrop's colour well past every edge, stands in for the
        // clear there: each pixel of it is its colour exactly, as the clear's are.
        let damage = match partial {
            Some((partial, Frame::Rects(rects))) if backdrop.is_some() && !plan.is_empty() => {
                if let (Some(colour), Some(first)) = (backdrop, plan.first()) {
                    let margin = 2.;
                    let ground = Instance {
                        rect: [
                            -first.offset.x - margin,
                            -first.offset.y - margin,
                            tw as f32 / scale + 2. * margin,
                            th as f32 / scale + 2. * margin,
                        ],
                        clip: organza::scene::NO_CLIP,
                        color: colour,
                        ..Default::default()
                    };
                    self.queue.write_buffer(&partial.ground, 0, &one_instance_bytes(&ground));
                }
                Some((partial, rects.as_slice()))
            }
            _ => None,
        };
        let load = if damage.is_some() { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(clear) };
        #[cfg(test)]
        {
            self.partial_frames += usize::from(damage.is_some());
        }
        let pass_descriptor = wgpu::RenderPassDescriptor {
            label: Some("organza"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let stride = INSTANCE_SIZE as u64;
        let mut pass = encoder.begin_render_pass(&pass_descriptor);
        pass.set_pipeline(&self.pipeline);
        let mut bound = &self.pipeline;
        pass.set_bind_group(0, &self.mask_group, &[]);
        pass.set_bind_group(1, &self.colour_group, &[]);
        let whole = [(0, 0, tw as u32, th as u32)];
        let rects: &[Px] = damage.map_or(&whole, |(_, rects)| rects);
        pass.set_bind_group(2, &self.blank, &[]);
        let mut picture = Some(None);
        for &rect in rects {
            if let Some((partial, _)) = damage {
                pass.set_bind_group(3, &uniform_group, &[0]);
                pass.set_vertex_buffer(0, partial.ground.slice(..));
                pass.set_scissor_rect(rect.0, rect.1, rect.2, rect.3);
                pass.draw(0..4, 0..1);
            }
            for (index, item) in plan.iter().enumerate() {
                let Some(clip) = device_clip(item.clip, scale, (tw, th)) else { continue };
                let Some(clip) = meet(clip, rect) else { continue };
                let Some(gpu) = self.layers.get(item.layer as usize).and_then(|l| l.buffer.as_ref()) else { continue };
                let count = ui.layer_instances(item.layer).0.len() as u32;
                let Some((start, len)) = clamp_range(item.start, item.len, count) else { continue };
                let layer = &self.layers[item.layer as usize];
                // On a software adapter the call's batches, each with its pipeline; else one draw of every kind.
                let batched = self.shape_pipeline.as_ref().and(layer.batches.get(&item.start));
                let one = [(start, start + len, true)];
                let segments = match batched {
                    Some((n, batches)) if *n == item.len => batches.as_slice(),
                    _ => &one,
                };
                let group = match item.image {
                    None => &self.blank,
                    Some(id) => match self.images.get(&id) {
                        Some(group) => group,
                        None => continue,
                    },
                };
                if picture != Some(item.image) {
                    pass.set_bind_group(2, group, &[]);
                    picture = Some(item.image);
                }
                pass.set_bind_group(3, &uniform_group, &[(index * UNIFORM_STRIDE) as u32]);
                let (x, y, w, h) = clip;
                pass.set_scissor_rect(x, y, w, h);
                for &(from, to, reads) in segments {
                    let (mut from, mut to) = (from.max(start), to.min(start + len));
                    if let Some((partial, _)) = damage {
                        // Only the instances that reach into the damage.
                        let Some(reach) = partial.tracker.reach(item, scale, clip, (from, to), &layer.order) else {
                            continue;
                        };
                        (from, to) = reach;
                    }
                    if index == 0 && backdrop.is_some() && from == item.start {
                        from += 1;
                    }
                    if from >= to {
                        continue;
                    }
                    let wants = match &self.shape_pipeline {
                        Some(shape) if !reads => shape,
                        _ => &self.pipeline,
                    };
                    if !std::ptr::eq(wants, bound) {
                        pass.set_pipeline(wants);
                        bound = wants;
                    }
                    pass.set_vertex_buffer(0, gpu.slice(from as u64 * stride..));
                    pass.draw(0..4, 0..to - from);
                }
            }
        }
    }

    /// What to draw of the next frame of `ui` on a target of `size`: whole
    /// when the page has no backdrop to stand in for the clear.
    fn next_frame(&self, tracker: &mut Tracker, ui: &Ui, size: (usize, usize)) -> Frame {
        let generations = (self.mask_atlas.borrow().generation(), self.colour_atlas.borrow().generation());
        let backdrop = ui.backdrop(size.0, size.1);
        let state = [generations.0 ^ generations.1.rotate_left(32), backdrop.map_or(u64::MAX, u64::from)];
        let frame = tracker.next(ui, size, state);
        if backdrop.is_none() { Frame::Whole } else { frame }
    }

    /// The group (3) of the uniform buffer and the sampler, with `bytes`
    /// written to the buffer for the dynamic offsets. The group is kept while
    /// the buffer is.
    fn uniform_group(&mut self, bytes: &[u8]) -> wgpu::BindGroup {
        let needed = bytes.len().max(UNIFORM_STRIDE) as u64;
        let (buffer, capacity, group) = match self.uniforms.take() {
            Some(kept) if kept.1 >= needed => kept,
            _ => {
                let capacity = needed.next_power_of_two();
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("organza uniforms"),
                    size: capacity,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("organza uniforms"),
                    layout: &self.uniform_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &buffer,
                                offset: 0,
                                size: wgpu::BufferSize::new(UNIFORM_SIZE as u64),
                            }),
                        },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    ],
                });
                (buffer, capacity, group)
            }
        };
        self.queue.write_buffer(&buffer, 0, bytes);
        self.uniforms = Some((buffer, capacity, group.clone()));
        group
    }

    /// The uncaptured wgpu errors since the last call, and forgets them.
    fn take_errors(&self) -> Vec<String> {
        self.errors.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default()
    }
}

/// A one-texel texture, clear. Stands in for an atlas or image that is not there.
fn placeholder(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let texture = texture(device, "organza placeholder", (1, 1), format, wgpu::TextureUsages::TEXTURE_BINDING);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// A group of one texture: an atlas, or the picture of an image. One texture
/// and nothing else, so that a group takes one DX12 descriptor.
fn texture_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("organza texture"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }],
    })
}

#[cfg(test)]
thread_local! {
    /// Whether a renderer made on this thread redraws only the damage. Off
    /// unless a test turns it on, so that tests run alike on every adapter.
    static PARTIAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a renderer made on this thread takes its adapter for a software
    /// one. Off unless a test turns it on.
    static SOFTWARE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    /// The shortcuts a renderer made on this thread takes.
    static SHORTCUTS: std::cell::Cell<Shortcuts> = const { std::cell::Cell::new(Shortcuts::ALL) };
}

/// The shortcuts that must not change a pixel, each of which a test can turn off.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shortcuts {
    /// The page's background becomes the clear.
    backdrop: bool,
    /// The shader's early returns.
    shader: bool,
}

#[cfg(test)]
impl Shortcuts {
    const ALL: Shortcuts = Shortcuts { backdrop: true, shader: true };
}

/// The shader. A test can make one without the shortcuts, the code between
/// `// shortcut:` and `// end shortcut` lines, to check they change no pixel.
fn shader_source() -> std::borrow::Cow<'static, str> {
    let source = include_str!("shader.wgsl");
    #[cfg(test)]
    if !SHORTCUTS.get().shader {
        let mut kept = String::new();
        let mut skipping = false;
        for line in source.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("// shortcut:") {
                skipping = true;
            } else if trimmed == "// end shortcut" {
                skipping = false;
            } else if !skipping {
                kept.push_str(line);
                kept.push('\n');
            }
        }
        return kept.into();
    }
    source.into()
}

/// An empty 2D texture of `width` by `height` pixels.
pub(crate) fn texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// Finishes `encoder` with a copy of the `w` by `h` pixels at `origin` of `texture` (`pixel` bytes each)
/// and returns their bytes from the GPU, rows packed tightly.
pub(crate) fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut encoder: wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    (x, y): (u32, u32),
    (w, h): (u32, u32),
    pixel: usize,
) -> io::Result<Vec<u8>> {
    let (width, height) = (w as usize, h as usize);
    let row = (width * pixel).next_multiple_of(256);
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("organza readback"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);

    let slice = staging.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| io_error("the frame did not finish", e))?;
    receiver
        .recv()
        .map_err(|e| io_error("the readback did not run", e))?
        .map_err(|e| io_error("the readback failed", e))?;
    let mut bytes = Vec::with_capacity(width * height * pixel);
    {
        let mapped = slice.get_mapped_range().map_err(|e| io_error("the readback is not mapped", e))?;
        for line in mapped.chunks_exact(row).take(height) {
            bytes.extend_from_slice(&line[..width * pixel]);
        }
    }
    staging.unmap();
    Ok(bytes)
}

/// The bytes of each instance, as the vertex layout reads them.
fn instance_bytes(instances: &[Instance]) -> Vec<u8> {
    instances.iter().flat_map(one_instance_bytes).collect()
}

/// The fields of an instance in order, as bytes. The fixed size lets the
/// compiler turn this into plain copies.
fn one_instance_bytes(i: &Instance) -> [u8; INSTANCE_SIZE] {
    let floats = i.rect.iter().chain(&i.data).chain(&i.clip).map(|f| f.to_bits());
    let words = floats.chain([i.color, i.border_color, i.border.to_bits(), i.kind]);
    let mut bytes = [0; INSTANCE_SIZE];
    for (out, word) in bytes.as_chunks_mut().0.iter_mut().zip(words) {
        *out = word.to_ne_bytes();
    }
    bytes
}

/// Joins sorted `ranges` with less than [`WRITE_GAP`] instances between them.
/// Copying what lies between is cheaper than one more write.
fn join_close(ranges: Vec<Range<u32>>) -> Vec<Range<u32>> {
    let mut joined: Vec<Range<u32>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match joined.last_mut() {
            Some(last) if range.start - last.end < WRITE_GAP => last.end = range.end,
            _ => joined.push(range),
        }
    }
    joined
}

/// The uniforms of each plan item, each at its dynamic offset. Per item:
/// `a` is the target size and the layer offset, `b` the scale, the mask
/// atlas size and the zoom, `c` the colour atlas size and the opacity, `cut` the cut of a turned
/// call as its corners, and `turn` the cosine and sine, then 1 for a turned call. Both atlases are square.
fn uniform_bytes(
    plan: &[organza::scene::DrawItem],
    scale: f32,
    (tw, th): (usize, usize),
    (mask, colour): (usize, usize),
) -> Vec<u8> {
    let mut bytes = vec![0u8; plan.len() * UNIFORM_STRIDE];
    for (index, item) in plan.iter().enumerate() {
        let (mask, colour) = (mask as f32, colour as f32);
        let [x0, y0, x1, y1] = item.cut.map_or(organza::scene::NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]);
        let values = [
            tw as f32,
            th as f32,
            item.offset.x,
            item.offset.y,
            scale,
            mask,
            mask,
            item.zoom,
            colour,
            colour,
            item.opacity,
            0.,
            x0,
            y0,
            x1,
            y1,
            item.turn[0],
            item.turn[1],
            f32::from(u8::from(item.is_turned())),
            0.,
        ];
        let at = index * UNIFORM_STRIDE;
        for (k, v) in values.iter().enumerate() {
            bytes[at + 4 * k..at + 4 * k + 4].copy_from_slice(&v.to_ne_bytes());
        }
    }
    bytes
}

/// The device pixels a draw is cut to, as (x, y, width, height), or `None`
/// when nothing of it lies inside the target.
fn device_clip(clip: organza::Rect, scale: f32, (tw, th): (usize, usize)) -> Option<(u32, u32, u32, u32)> {
    let x0 = (clip.x * scale).floor().max(0.) as usize;
    let y0 = (clip.y * scale).floor().max(0.) as usize;
    let x1 = ((clip.x + clip.w) * scale).ceil().max(0.) as usize;
    let y1 = ((clip.y + clip.h) * scale).ceil().max(0.) as usize;
    let (x0, y0, x1, y1) = (x0.min(tw), y0.min(th), x1.min(tw), y1.min(th));
    (x1 > x0 && y1 > y0).then(|| (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// The order a software adapter draws a layer's `instances` in, as the
/// instance at each position, and the batches of each of its draw calls in
/// `calls`, by their first instance (see [`crate::batch`]). Instances that no
/// call draws keep their place.
fn batch_order<'a>(
    instances: &[Instance],
    calls: impl Iterator<Item = &'a organza::scene::DrawItem>,
    scale: f32,
) -> (Vec<u32>, Batches) {
    let mut order: Vec<u32> = (0..instances.len() as u32).collect();
    let mut batches = FastMap::default();
    for item in calls {
        let Some((start, len)) = clamp_range(item.start, item.len, instances.len() as u32) else { continue };
        if batches.contains_key(&start) {
            continue;
        }
        let margin = 1.5 / (scale * item.zoom).max(1e-3);
        let (within, runs) =
            organza_shell::batch::batches(&instances[start as usize..(start + len) as usize], margin, item.is_turned());
        for (at, i) in within.iter().enumerate() {
            order[start as usize + at] = start + i;
        }
        let runs = runs.into_iter().map(|(from, to, reads)| (start + from, start + to, reads)).collect();
        batches.insert(start, (item.len, runs));
    }
    (order, batches)
}

/// The pixels two rectangles share, or `None` when they share none.
fn meet(a: Px, b: Px) -> Option<Px> {
    let (x0, y0) = (a.0.max(b.0), a.1.max(b.1));
    let (x1, y1) = ((a.0 + a.2).min(b.0 + b.2), (a.1 + a.3).min(b.1 + b.3));
    (x1 > x0 && y1 > y0).then(|| (x0, y0, x1 - x0, y1 - y0))
}

/// A draw call's range of instances, cut to the `count` the layer holds.
/// `None` when no instance is left to draw.
fn clamp_range(start: u32, len: u32, count: u32) -> Option<(u32, u32)> {
    let len = len.min(count.saturating_sub(start));
    (len > 0).then_some((start, len))
}

/// The tracker of a new canvas. The tests draw small pages, where most changes
/// cover more than a small share: they check the pixels of partial frames, so
/// they let more frames be partial.
fn tracker() -> Tracker {
    Tracker::new(if cfg!(test) { 0.6 } else { organza_shell::damage::MAX_SHARE })
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Image, Slot, div, img, rgb, size};

    use super::*;

    #[test]
    fn the_image_map_uses_the_workspace_hasher() {
        fn fx<K, V>(_: &FastMap<K, V>) {}
        fx(&Renderer::new().unwrap().images);
    }

    #[test]
    fn windows_asks_for_a_small_descriptor_heap_and_small_memory_blocks() {
        let descriptor = device_descriptor_for(wgpu::Limits::default(), true);
        assert_eq!(descriptor.required_limits.max_non_sampler_bindings, DX12_BINDINGS);
        match descriptor.memory_hints {
            wgpu::MemoryHints::Manual { suballocated_device_memory_block_size } => {
                assert_eq!(suballocated_device_memory_block_size, (1 << 20)..(4 << 20))
            }
            _ => panic!("Windows takes manual memory hints"),
        }
        let mut rest = descriptor.required_limits;
        rest.max_non_sampler_bindings = wgpu::Limits::default().max_non_sampler_bindings;
        assert_eq!(rest, wgpu::Limits::default(), "only the bindings differ");
    }

    #[test]
    fn a_clip_cuts_a_box_and_a_box_without_a_clip_or_border_keeps_its_colour_and_its_soft_edge() {
        let root = div()
            .size_full()
            .child(div().absolute().left(2.).top(2.).w(40.).h(40.).rounded(10.).bg(rgb(0xff0000)))
            .child(
                div()
                    .absolute()
                    .left(50.)
                    .top(0.)
                    .w(20.)
                    .h(40.)
                    .overflow_hidden()
                    .child(div().absolute().left(-30.).top(0.).w(100.).h(40.).bg(rgb(0x0000ff))),
            )
            .child(
                div()
                    .absolute()
                    .left(0.)
                    .top(50.)
                    .w(30.)
                    .h(30.)
                    .border(4.)
                    .border_color(rgb(0x00ff00))
                    .bg(rgb(0xff0000)),
            );
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., root);
        ui.prepare();
        let mut renderer = Renderer::new().unwrap();
        let bytes = renderer.capture(&ui, 100, 100).unwrap();
        assert_eq!(pixel(&bytes, 100, 22, 22), [0x00, 0x00, 0xff, 0xff], "well inside the rounded box");
        assert_eq!(pixel(&bytes, 100, 2, 2), [255, 255, 255, 255], "the cut corner shows the page");
        let edge = pixel(&bytes, 100, 5, 4);
        assert!(
            edge != [255, 255, 255, 255] && edge != [0x00, 0x00, 0xff, 0xff],
            "a soft pixel on the corner curve: {edge:?}"
        );
        assert_eq!(pixel(&bytes, 100, 60, 20), [0xff, 0x00, 0x00, 0xff], "inside the clip");
        assert_eq!(pixel(&bytes, 100, 45, 20), [255, 255, 255, 255], "left of the clip");
        assert_eq!(pixel(&bytes, 100, 75, 20), [255, 255, 255, 255], "right of the clip");
        assert_eq!(pixel(&bytes, 100, 2, 65), [0x00, 0xff, 0x00, 0xff], "the border");
        assert_eq!(pixel(&bytes, 100, 15, 65), [0x00, 0x00, 0xff, 0xff], "inside the border");
        assert!(renderer.take_errors().is_empty());
    }

    /// A page like an app's: a background over the whole window, cards with
    /// a border and no fill, filled cards with borders, at whole and
    /// fractional places, in a clip, under a backdrop that is not opaque, at
    /// three scales.
    fn shortcut_page(backdrop: u32, alpha: f32) -> organza::El {
        let mut root = div().size_full().bg(rgb(backdrop).opacity(alpha));
        for (n, (x, y)) in [(4., 4.), (60.5, 7.25), (10.3, 70.6), (90., 90.)].into_iter().enumerate() {
            let w = 40. + n as f32 * 7.5;
            root = root
                .child(
                    div()
                        .absolute()
                        .left(x)
                        .top(y)
                        .w(w)
                        .h(36.5)
                        .rounded(2. + n as f32 * 3.)
                        .border(1. + n as f32 * 0.5)
                        .border_color(rgb(0x3060c0)),
                )
                .child(
                    div()
                        .absolute()
                        .left(x + 3.)
                        .top(y + 45.)
                        .w(w - 6.)
                        .h(20.)
                        .rounded(4.)
                        .border(1.)
                        .border_color(rgb(0x202020).opacity(0.4))
                        .bg(rgb(0xf0e0d0)),
                );
        }
        root.child(div().absolute().left(120.).top(10.).w(30.).h(50.).overflow_hidden().child(
            div().absolute().left(-10.).top(-5.).w(60.).h(70.).rounded(6.).border(2.).border_color(rgb(0x00a000)),
        ))
    }

    #[test]
    fn the_shortcuts_change_no_pixel() {
        for (backdrop, alpha) in [(0xfafafa, 1.), (0xfafafa, 0.5), (0x101418, 1.)] {
            for scale in [1., 1.5, 2.] {
                let (w, h) = (160., 140.);
                let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
                let draw = |shortcuts: Shortcuts| {
                    SHORTCUTS.set(shortcuts);
                    let mut renderer = Renderer::new().unwrap();
                    SHORTCUTS.set(Shortcuts::ALL);
                    let mut ui =
                        Ui::new(Box::new(FakeText::default()), size(w, h), scale, shortcut_page(backdrop, alpha));
                    ui.prepare();
                    let bytes = renderer.capture(&ui, pw, ph).unwrap();
                    assert!(renderer.take_errors().is_empty());
                    bytes
                };
                let without = draw(Shortcuts { backdrop: false, shader: false });
                for shortcuts in
                    [Shortcuts { backdrop: true, shader: false }, Shortcuts { backdrop: false, shader: true }]
                {
                    let with = draw(shortcuts);
                    // Inside the window every byte is the same. A GPU may compute
                    // the coverage of the background's outermost pixels a hair
                    // under 1, so that the clear showed through by up to 1/255
                    // there; drawn by the clear they are the background exactly.
                    let mut inside = Vec::new();
                    for (at, (a, b)) in with.chunks(4).zip(without.chunks(4)).enumerate() {
                        let (x, y) = (at % pw, at / pw);
                        let on_edge = x == 0 || y == 0 || x == pw - 1 || y == ph - 1;
                        let off_by_one = a.iter().zip(b).all(|(p, q)| p.abs_diff(*q) <= 1);
                        if a != b && !(on_edge && off_by_one) {
                            inside.push((x, y, a.to_vec(), b.to_vec()));
                        }
                    }
                    assert!(
                        inside.is_empty(),
                        "{shortcuts:?}, backdrop {backdrop:06x} alpha {alpha} scale {scale}: {} pixels differ, \
                         the first (x, y, with, without): {:?}",
                        inside.len(),
                        &inside[..inside.len().min(8)]
                    );
                }
            }
        }
    }

    /// A page with a scrolled list of rows, cards with shadows and borders,
    /// text and a small square that a spinner would be.
    fn damage_page(list: &Slot, card: &Slot, square: &Slot, row: &Slot, label: &Slot) -> organza::El {
        let mut rows = div().absolute().left(8.).top(8.).w(90.).h(110.).overflow_y_scroll().slot(list);
        for n in 0..30 {
            let mut item =
                div().h(9.5).bg(rgb(0x204060 + n * 0x030507)).rounded(2.).border(0.5).border_color(rgb(0x808080));
            if n == 3 {
                item = item.slot(row);
            }
            rows = rows.child(item);
        }
        div()
            .size_full()
            .bg(rgb(0xf4f2ee))
            .child(rows)
            .child(
                div()
                    .absolute()
                    .left(110.)
                    .top(14.)
                    .w(70.)
                    .h(40.)
                    .rounded(6.)
                    .bg(rgb(0xffffff))
                    .shadow(rgb(0x000000).opacity(0.3), organza::point(0., 2.), 6., 0.)
                    .slot(card)
                    .child(organza::text("Price 101.25").slot(label)),
            )
            .child(div().absolute().left(130.).top(90.).w(12.).h(12.).rounded(6.).bg(rgb(0x3060c0)).slot(square))
    }

    /// A page of what a node draws, each turned: a filled and bordered box, a
    /// gradient, a shadow, an image, a text, and a box that cuts its child.
    fn turned_page(ui: &mut Ui, degrees: f32) {
        let pixels: Vec<u8> =
            (0..64u32).flat_map(|i| [(i * 4) as u8, 255 - (i * 3) as u8, (i % 8 * 30) as u8, 255]).collect();
        let picture = ui.add_image(Image::new(8, 8, pixels).unwrap());
        let at = |x: f32, y: f32| div().absolute().left(x).top(y).w(40.).h(24.).rotate(degrees);
        let page = div()
            .size_full()
            .bg(rgb(0xf4f2ee))
            .child(at(12., 20.).rounded(5.).border(2.).border_color(rgb(0x3060c0)).bg(rgb(0xf0e0d0)))
            .child(at(76., 20.).bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)))
            .child(at(140., 20.).bg(rgb(0xffffff)).shadow(rgb(0x000000).opacity(0.4), organza::point(0., 2.), 6., 0.))
            .child(img(picture).absolute().left(12.).top(84.).w(40.).h(24.).rounded(4.).rotate(degrees))
            .child(at(76., 84.).child(organza::text("Turn")))
            .child(
                at(140., 84.)
                    .overflow_hidden()
                    .child(div().absolute().left(-10.).top(6.).w(90.).h(60.).bg(rgb(0x30a060))),
            );
        ui.append(ui.root(), page);
    }

    fn turned_ui(scale: f32, degrees: f32) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), scale, div().size_full());
        turned_page(&mut ui, degrees);
        ui.prepare();
        ui
    }

    /// Every pixel `a` has more than `off` away from `b`.
    fn far(a: &[u8], b: &[u8], width: usize, off: u8) -> Vec<(usize, usize)> {
        let pixels = a.chunks(4).zip(b.chunks(4)).enumerate();
        pixels
            .filter(|(_, (a, b))| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > off))
            .map(|(at, _)| (at % width, at / width))
            .collect()
    }

    #[test]
    fn a_half_turn_draws_each_box_upside_down_pixel_for_pixel() {
        for scale in [1., 2.] {
            let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
            let mut renderer = Renderer::new().unwrap();
            let upright = renderer.capture(&turned_ui(scale, 0.), w, h).unwrap();
            let turned = renderer.capture(&turned_ui(scale, 180.), w, h).unwrap();
            assert!(renderer.take_errors().is_empty());
            for (x, y) in [(12, 20), (76, 20), (12, 84), (140, 84)] {
                let s = scale as usize;
                let (x, y, bw, bh) = (x * s, y * s, 40 * s, 24 * s);
                for i in 0..bw {
                    for j in 0..bh {
                        let a = pixel(&upright, w, x + i, y + j);
                        let b = pixel(&turned, w, x + bw - 1 - i, y + bh - 1 - j);
                        let same = a.iter().zip(&b).all(|(p, q)| p.abs_diff(*q) <= 2);
                        assert!(same, "scale {scale}, box at {x}, {y}, pixel {i}, {j}: {a:?} and {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_software_adapter_draws_turned_nodes_as_the_gpu_path_does() {
        for scale in [1., 1.5, 2.] {
            let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
            for degrees in [17., 45., 90., 251.] {
                let ui = turned_ui(scale, degrees);
                let draw = |software: bool| {
                    SOFTWARE.set(software);
                    let mut renderer = Renderer::new().unwrap();
                    SOFTWARE.set(false);
                    let bytes = renderer.capture(&ui, w, h).unwrap();
                    assert!(renderer.take_errors().is_empty());
                    bytes
                };
                let differ = far(&draw(true), &draw(false), w, 0);
                assert!(differ.is_empty(), "scale {scale}, {degrees} degrees: {:?}", &differ[..differ.len().min(8)]);
            }
        }
    }

    #[test]
    fn a_box_of_no_width_in_a_turned_one_cuts_away_all_it_holds() {
        for (w, h) in [(0., 40.), (40., 0.), (0., 0.)] {
            for degrees in [17., 45., 90.] {
                let cut = div().absolute().left(20.).top(10.).w(w).h(h).overflow_hidden();
                let held = div().absolute().left(-20.).top(-20.).w(80.).h(80.).bg(rgb(0x000000));
                let turned = div().absolute().left(20.).top(20.).size(60.).rotate(degrees).child(cut.child(held));
                let page = div().size_full().bg(rgb(0xffffff)).child(turned);
                let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
                ui.prepare();
                for software in [false, true] {
                    SOFTWARE.set(software);
                    let mut renderer = Renderer::new().unwrap();
                    SOFTWARE.set(false);
                    let bytes = renderer.capture(&ui, 100, 100).unwrap();
                    let least = bytes.iter().min().unwrap();
                    assert_eq!(*least, 255, "{w} by {h}, {degrees} degrees, software {software}");
                }
            }
        }
    }

    /// The pixels `renderer` holds after it drew a frame offscreen.
    fn last_frame(renderer: &Renderer) -> Vec<u8> {
        let (target, _, (w, h)) = renderer.offscreen.as_ref().unwrap();
        let encoder = renderer.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        read_back(&renderer.device, &renderer.queue, encoder, target, (0, 0), (*w as u32, *h as u32), 4).unwrap()
    }

    #[test]
    fn a_thin_cut_in_a_turned_box_leaves_no_more_than_its_width() {
        for (w, h) in [(0.05, 40.), (40., 0.05), (0.05, 0.05)] {
            for degrees in [17., 45., 90.] {
                let cut = div().absolute().left(20.).top(10.).w(w).h(h).overflow_hidden();
                let held = div().absolute().left(-20.).top(-20.).w(80.).h(80.).bg(rgb(0x000000));
                let turned = div().absolute().left(20.).top(20.).size(60.).rotate(degrees).child(cut.child(held));
                let page = div().size_full().bg(rgb(0xffffff)).child(turned);
                let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
                ui.prepare();
                for software in [false, true] {
                    SOFTWARE.set(software);
                    let mut renderer = Renderer::new().unwrap();
                    SOFTWARE.set(false);
                    let bytes = renderer.capture(&ui, 100, 100).unwrap();
                    let least = *bytes.iter().min().unwrap();
                    // A twentieth of a pixel, and one step of rounding.
                    assert!(least >= 241, "{w} by {h}, {degrees} degrees, software {software}: {least}");
                }
            }
        }
    }

    #[test]
    fn what_fades_into_its_clip_from_outside_of_it_leaves_no_trail() {
        let square = r#"<svg viewBox="0 0 8 8"><rect width="8" height="8"/></svg>"#;
        for mask in [true, false] {
            for degrees in [45., 90., 200.] {
                let page = |renderer: &Renderer, color: u32| {
                    let text = Box::new(crate::Text::new(renderer));
                    let mut ui = Ui::new(text, size(200., 200.), 1., div().size_full().bg(rgb(0xffffff)));
                    let id = ui.add_icon(organza::Icon::from_svg(square).unwrap());
                    // Its right edge is the left edge of the clip.
                    let ink = if mask {
                        organza::icon(id).size(8.).left(-40.).top(36.).scale(9.).text_color(rgb(color))
                    } else {
                        div().size(72.).left(-72.).top(4.).bg(rgb(color))
                    };
                    let clip = div().absolute().left(100.).top(0.).w(90.).h(80.).overflow_hidden();
                    let turned = div().absolute().left(10.).top(60.).w(190.).h(80.).rotate(degrees);
                    ui.append(ui.root(), turned.child(clip.child(ink.absolute())));
                    ui.prepare();
                    ui
                };
                PARTIAL.set(true);
                SOFTWARE.set(true);
                let mut renderer = Renderer::new().unwrap();
                PARTIAL.set(false);
                SOFTWARE.set(false);
                let mut ui = page(&renderer, 0x000000);
                let clip = ui.children(ui.children(ui.root())[0])[0];
                let ink = ui.children(clip)[0];
                for color in [0x000000, 0xd02020, 0x2020d0] {
                    ui.set_paint(ink, |p| {
                        if mask {
                            p.text_color = Some(rgb(color));
                        } else {
                            p.bg = rgb(color);
                        }
                    });
                    ui.prepare();
                    renderer.draw_offscreen(&ui, 200, 200).unwrap();
                    let mut fresh = Renderer::new().unwrap();
                    let whole = page(&fresh, color);
                    let whole = fresh.capture(&whole, 200, 200).unwrap();
                    // At 90 degrees the edge of a box is on the pixel grid.
                    let fades = mask || degrees != 90.;
                    assert_eq!(whole.iter().any(|&v| v != 255), fades, "mask {mask}, {degrees} degrees");
                    let differ = far(&last_frame(&renderer), &whole, 200, 0);
                    assert!(differ.is_empty(), "mask {mask}, {degrees} degrees, {color:x}: {} pixels", differ.len());
                }
                assert_eq!(renderer.partial_frames, 2, "mask {mask}, {degrees} degrees");
            }
        }
    }

    #[test]
    fn an_enlarged_icon_that_turns_leaves_no_trail() {
        let square = r#"<svg viewBox="0 0 8 8"><rect width="8" height="8"/></svg>"#;
        // The icon is enlarged by its own transform, or by that of the box around it.
        for own in [true, false] {
            for zoom in [5., 9.] {
                let page = |renderer: &Renderer, degrees: f32| {
                    let text = Box::new(crate::Text::new(renderer));
                    let mut ui = Ui::new(text, size(200., 200.), 1., div().size_full().bg(rgb(0xffffff)));
                    let id = ui.add_icon(organza::Icon::from_svg(square).unwrap());
                    let picture = organza::icon(id).size(8.).text_color(rgb(0x202020));
                    let place = |el: organza::El| el.absolute().left(96.).top(96.).scale(zoom);
                    let el = if own {
                        place(picture).rotate(degrees)
                    } else {
                        place(div().w(8.).h(8.)).child(picture.rotate(degrees))
                    };
                    ui.append(ui.root(), el);
                    ui.prepare();
                    ui
                };
                PARTIAL.set(true);
                SOFTWARE.set(true);
                let mut renderer = Renderer::new().unwrap();
                PARTIAL.set(false);
                SOFTWARE.set(false);
                let mut ui = page(&renderer, 1.);
                let outer = ui.children(ui.root())[0];
                let turning = if own { outer } else { ui.children(outer)[0] };
                for degrees in [1., 46., 91., 20., 60., 5.] {
                    ui.set_paint(turning, |p| p.transform.rotate = degrees);
                    ui.prepare();
                    renderer.draw_offscreen(&ui, 200, 200).unwrap();
                    let mut fresh = Renderer::new().unwrap();
                    let whole = page(&fresh, degrees);
                    let whole = fresh.capture(&whole, 200, 200).unwrap();
                    let differ = far(&last_frame(&renderer), &whole, 200, 0);
                    assert!(differ.is_empty(), "own {own}, zoom {zoom}, {degrees} degrees: {} pixels", differ.len());
                }
                assert_eq!(renderer.partial_frames, 5);
            }
        }
    }

    #[test]
    fn turning_nodes_leave_no_trail_and_repaint_only_around_them() {
        for scale in [1., 1.5] {
            let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
            let mut ui = turned_ui(scale, 0.);
            let nodes = ui.children(ui.children(ui.root())[0]);
            PARTIAL.set(true);
            SOFTWARE.set(true);
            let mut renderer = Renderer::new().unwrap();
            PARTIAL.set(false);
            SOFTWARE.set(false);
            for step in 0..30 {
                let turning = nodes[step % nodes.len()];
                // In the end each node goes back to 0, away from it, and back.
                let degrees = if step < 12 { step as f32 * 37. } else { (step / 6 % 2) as f32 * 90. };
                ui.set_paint(turning, |p| p.transform.rotate = degrees);
                ui.prepare();
                renderer.draw_offscreen(&ui, w, h).unwrap();
                let whole = Renderer::new().unwrap().capture(&ui, w, h).unwrap();
                let differ = far(&last_frame(&renderer), &whole, w, 0);
                assert!(differ.is_empty(), "scale {scale} step {step}: {:?}", &differ[..differ.len().min(8)]);
                assert!(renderer.take_errors().is_empty());
            }
            // The first frame is whole, and so is the first that turns each of
            // the six nodes, as its paint gets draw calls of its own.
            assert_eq!(renderer.partial_frames, 30 - 1 - 6);
        }
    }

    #[test]
    fn split_draws_on_a_software_adapter_change_no_pixel() {
        let slots: Vec<Slot> = (0..5).map(|_| Slot::default()).collect();
        let pages = [shortcut_page(0xfafafa, 1.), damage_page(&slots[0], &slots[1], &slots[2], &slots[3], &slots[4])];
        for page in pages {
            let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 140.), 1.5, page);
            ui.prepare();
            let draw = |software: bool| {
                SOFTWARE.set(software);
                PARTIAL.set(false);
                let mut renderer = Renderer::new().unwrap();
                SOFTWARE.set(false);
                PARTIAL.set(false);
                assert_eq!(renderer.shape_pipeline.is_some(), software);
                let bytes = renderer.capture(&ui, 300, 210).unwrap();
                assert!(renderer.take_errors().is_empty());
                bytes
            };
            assert!(draw(true) == draw(false));
        }
    }

    #[test]
    fn frames_drawn_over_the_damage_equal_whole_frames() {
        for scale in [1., 1.5] {
            let (w, h) = (200., 130.);
            let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
            let slots: Vec<Slot> = (0..5).map(|_| Slot::default()).collect();
            let mut ui = Ui::new(
                Box::new(FakeText::default()),
                size(w, h),
                scale,
                damage_page(&slots[0], &slots[1], &slots[2], &slots[3], &slots[4]),
            );
            PARTIAL.set(true);
            SOFTWARE.set(true);
            let mut renderer = Renderer::new().unwrap();
            PARTIAL.set(false);
            SOFTWARE.set(false);
            let [list, card, square, row, label] = [0, 1, 2, 3, 4].map(|k| slots[k].get().unwrap());
            for step in 0..14 {
                match step {
                    1 => ui.set_bg(row, rgb(0xc03020)),
                    2 => ui.scroll_to(list, 13.5),
                    3 => ui.scroll_to(list, 40.),
                    4 => ui.set_paint(square, |p| p.bg = rgb(0x30c060)),
                    5 => ui.set_text(label, "Price 99.5"),
                    6 => ui.set_paint(card, |p| p.opacity = 0.5),
                    7 => ui.set_style(square, |s| s.inset.left = organza::style::LengthPercentageAuto::Length(150.)),
                    8 => ui.set_paint(card, |p| p.shadows = Default::default()),
                    9 => ui.set_style(card, |s| s.size.width = organza::style::Dimension::Length(60.)),
                    10 => ui.set_style(square, |s| s.display = organza::style::Display::None),
                    12 => ui.scroll_to(list, 0.),
                    _ => {}
                }
                ui.prepare();
                renderer.draw_offscreen(&ui, pw, ph).unwrap();
                let (target, _, _) = renderer.offscreen.as_ref().unwrap();
                let encoder = renderer.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let drawn =
                    read_back(&renderer.device, &renderer.queue, encoder, target, (0, 0), (pw as u32, ph as u32), 4)
                        .unwrap();
                PARTIAL.set(false);
                SOFTWARE.set(false);
                let whole = Renderer::new().unwrap().capture(&ui, pw, ph).unwrap();
                PARTIAL.set(false);
                SOFTWARE.set(false);
                let differ: Vec<(usize, usize)> = drawn
                    .chunks(4)
                    .zip(whole.chunks(4))
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(at, _)| (at % pw, at / pw))
                    .collect();
                assert!(
                    differ.is_empty(),
                    "scale {scale} step {step}: {} pixels differ, first {:?}",
                    differ.len(),
                    &differ[..differ.len().min(8)]
                );
                assert!(renderer.take_errors().is_empty());
            }
            assert!(renderer.partial_frames >= 8, "only {} frames were partial", renderer.partial_frames);
        }
    }

    #[test]
    fn an_opaque_background_over_the_whole_window_becomes_the_clear() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(50., 40.), 2., shortcut_page(0x204060, 1.));
        ui.prepare();
        assert_eq!(ui.backdrop(100, 80), Some(0xff60_4020), "the page's background");
        assert_eq!(ui.backdrop(102, 80), None, "a target wider than the quad");
        let mut ui = Ui::new(Box::new(FakeText::default()), size(50., 40.), 2., shortcut_page(0x204060, 0.5));
        ui.prepare();
        assert_eq!(ui.backdrop(100, 80), None, "a background that is not opaque");
    }

    #[test]
    fn the_image_capacity_of_a_heap_is_its_descriptors_less_the_reserve() {
        assert_eq!(image_capacity(DX12_BINDINGS), 16_128);
        assert_eq!(image_capacity(DX12_BINDINGS) + DX12_RESERVED_DESCRIPTORS, DX12_BINDINGS as usize);
        assert_eq!(image_capacity(1_000_000), 1_000_000 - DX12_RESERVED_DESCRIPTORS);
        assert_eq!(image_capacity(DX12_RESERVED_DESCRIPTORS as u32), 0);
        assert_eq!(image_capacity(100), 0);
        assert_eq!(image_capacity(0), 0);
    }

    #[test]
    fn images_past_the_cap_are_not_drawn_and_one_is_drawn_when_another_goes() {
        let mut renderer = Renderer::new().unwrap();
        renderer.image_cap = 3;
        let colour = |n: u8| [n * 40, 10, 200, 255];
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 2.), 1., div());
        let ids: Vec<_> = (0..5u8)
            .map(|n| {
                let id = ui.add_image(Image::new(1, 1, colour(n + 1).to_vec()).unwrap());
                ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(f32::from(n)).top(0.));
                id
            })
            .collect();
        let draw = |renderer: &mut Renderer, ui: &mut Ui| {
            ui.prepare();
            let bytes = renderer.capture(ui, 10, 2).unwrap();
            (0..5).map(|x| pixel(&bytes, 10, x, 0)).collect::<Vec<_>>()
        };
        let exact = |n: u8| {
            let [r, g, b, a] = colour(n + 1);
            [b, g, r, a]
        };
        let white = [255, 255, 255, 255];
        let first = draw(&mut renderer, &mut ui);
        assert_eq!(&first[..3], &[exact(0), exact(1), exact(2)]);
        assert_eq!(&first[3..], &[white, white], "past the cap");
        assert_eq!(renderer.images.len(), 3);
        assert_eq!(draw(&mut renderer, &mut ui), first, "the next frame is the same");
        ui.remove_image(ids[1]);
        draw(&mut renderer, &mut ui);
        let after = draw(&mut renderer, &mut ui);
        assert_eq!(after[0], exact(0));
        assert_eq!(after[1], white, "the removed image");
        assert_eq!(after[2], exact(2));
        assert_eq!(after[3], exact(3), "drawn now that there is room");
        assert_eq!(after[4], white);
        assert_eq!(renderer.retiring.load(Ordering::Relaxed), 0);
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn images_added_and_removed_every_frame_stay_within_the_cap() {
        let mut renderer = Renderer::new().unwrap();
        renderer.image_cap = 3;
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 2.), 1., div());
        let mut live = std::collections::VecDeque::new();
        for frame in 0..40u8 {
            let id = ui.add_image(Image::new(1, 1, vec![frame, 0, 0, 255]).unwrap());
            ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(f32::from(frame % 10)).top(0.));
            live.push_back(id);
            if live.len() > 3 {
                ui.remove_image(live.pop_front().unwrap());
            }
            ui.prepare();
            let bytes = renderer.capture(&ui, 10, 2).unwrap();
            let held = renderer.images.len() + renderer.retiring.load(Ordering::Relaxed);
            assert!(held <= 3, "frame {frame}: {held} images held, live or still read by the GPU");
            if frame > 0 {
                assert_eq!(
                    pixel(&bytes, 10, usize::from(frame - 1) % 10, 0),
                    [0, 0, frame - 1, 255],
                    "frame {frame}: the newest image but one"
                );
            }
        }
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn an_atlas_change_makes_its_own_group_and_no_image_group_and_the_images_still_draw() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 2.), 1., div());
        for n in 0..5u8 {
            let id = ui.add_image(Image::new(1, 1, vec![n * 40, 10, 200, 255]).unwrap());
            ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(f32::from(n)).top(0.));
        }
        let draw = |renderer: &mut Renderer, ui: &mut Ui| {
            ui.prepare();
            renderer.capture(ui, 10, 2).unwrap()
        };
        let first = draw(&mut renderer, &mut ui);
        assert_eq!(pixel(&first, 10, 3, 0), [200, 10, 120, 255]);
        assert_eq!((renderer.image_uploads, renderer.atlas_groups), (5, 0));
        let (mask, colour) = renderer.atlases();
        let mut expected = 0;
        let mut after = |renderer: &mut Renderer, ui: &mut Ui, groups: usize| {
            expected += groups;
            assert_eq!(draw(renderer, ui), first);
            assert_eq!(renderer.atlas_groups, expected);
            assert_eq!(renderer.image_uploads, 5, "no image group is made again");
        };
        mask.borrow_mut().allocate(10, 10);
        after(&mut renderer, &mut ui, 1);
        after(&mut renderer, &mut ui, 0);
        colour.borrow_mut().allocate(10, 10);
        after(&mut renderer, &mut ui, 1);
        mask.borrow_mut().allocate(600, 600);
        after(&mut renderer, &mut ui, 1);
        mask.borrow_mut().allocate(4000, 4000);
        mask.borrow_mut().allocate(4000, 4000);
        assert!(mask.borrow_mut().start_over_if_full());
        colour.borrow_mut().allocate(600, 600);
        after(&mut renderer, &mut ui, 2);
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn the_windows_limit_holds_sixteen_thousand_images_and_never_raises_a_lower_limit() {
        assert!(image_capacity(DX12_BINDINGS) >= 16_000);
        let small = wgpu::Limits { max_non_sampler_bindings: 1_000, ..wgpu::Limits::default() };
        assert_eq!(device_descriptor_for(small.clone(), true).required_limits, small);
    }

    #[test]
    fn other_systems_keep_the_limits_and_hints_of_wgpu() {
        let descriptor = device_descriptor_for(wgpu::Limits::default(), false);
        assert_eq!(descriptor.required_limits, wgpu::Limits::default());
        assert!(matches!(descriptor.memory_hints, wgpu::MemoryHints::Performance));
        assert!(matches!(wgpu::MemoryHints::default(), wgpu::MemoryHints::Performance));
        assert_eq!(
            matches!(device_descriptor(wgpu::Limits::default()).memory_hints, wgpu::MemoryHints::Manual { .. }),
            cfg!(windows)
        );
    }

    #[test]
    fn the_instance_skips_indirect_call_validation_and_keeps_every_other_flag() {
        let base = wgpu::InstanceDescriptor::new_without_display_handle();
        assert!(
            base.flags.contains(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL),
            "wgpu still turns it on by default"
        );
        let before = base.flags;
        let flags = without_indirect_validation(base).flags;
        assert_eq!(flags, before - wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    }

    #[test]
    fn sixteen_thousand_images_alive_at_once_draw_right_with_no_error() {
        const SIDE: usize = 128;
        const COUNT: usize = 16_000;
        let mut renderer = Renderer::new().unwrap();
        let colour = |n: usize| [(n % 251) as u8, (n / 251 % 251) as u8, 77, 255];
        let mut ui = Ui::new(Box::new(FakeText::default()), size(SIDE as f32, SIDE as f32), 1., div());
        for n in 0..COUNT {
            let id = ui.add_image(Image::new(1, 1, colour(n).to_vec()).unwrap());
            let (x, y) = ((n % SIDE) as f32, (n / SIDE) as f32);
            ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(x).top(y));
        }
        ui.prepare();
        let bytes = renderer.capture(&ui, SIDE, SIDE).unwrap();
        assert_eq!(renderer.images.len(), COUNT);
        for n in [0, 1, 127, 128, 5_000, COUNT - 1] {
            let [r, g, b, a] = colour(n);
            assert_eq!(pixel(&bytes, SIDE, n % SIDE, n / SIDE), [b, g, r, a], "image {n}");
        }
        assert_eq!(pixel(&bytes, SIDE, 0, COUNT / SIDE + 1), [255, 255, 255, 255], "below the last row");
        assert!(renderer.take_errors().is_empty());
    }

    /// A UI whose root holds one cached layer of `quads` red quads, and the
    /// slots of the quads and of the layer. The UI is prepared once.
    fn layered(quads: usize) -> (Ui, Vec<Slot>, Slot) {
        let quad_slots: Vec<Slot> = (0..quads).map(|_| Slot::default()).collect();
        let layer_slot = Slot::default();
        let mut layer = div().layer().slot(&layer_slot);
        for slot in &quad_slots {
            layer = layer.child(div().h(2.).bg(rgb(0xff0000)).slot(slot));
        }
        let root = div().size_full().child(layer);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., root);
        ui.prepare();
        (ui, quad_slots, layer_slot)
    }

    /// The first live layer that is not the root.
    fn cached_layer(ui: &Ui) -> usize {
        (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).expect("a cached layer") as usize
    }

    /// Prepares and captures `frames` frames, each one after the last.
    fn run(renderer: &mut Renderer, ui: &mut Ui, frames: usize) {
        for _ in 0..frames {
            ui.prepare();
            renderer.capture(ui, 100, 100).unwrap();
        }
    }

    /// The BGRA bytes of the pixel at (x, y) of a `width` pixel wide capture.
    fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let at = (y * width + x) * 4;
        [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
    }

    #[test]
    fn renderers_made_on_several_threads_at_once_each_capture_a_page() {
        std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        let mut renderer = Renderer::new().unwrap();
                        let (ui, _, _) = layered(3);
                        let bytes = renderer.capture(&ui, 100, 100).unwrap();
                        assert_eq!(bytes.len(), 100 * 100 * 4);
                        assert_eq!(pixel(&bytes, 100, 50, 0), [0x00, 0x00, 0xff, 0xff], "the red quad");
                    })
                })
                .collect();
            for thread in threads {
                thread.join().unwrap();
            }
        });
    }

    #[test]
    fn a_layer_that_does_not_change_is_uploaded_once() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 1);
        let uploads = renderer.layer_uploads;
        run(&mut renderer, &mut ui, 8);
        assert_eq!(renderer.layer_uploads, uploads);
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn a_new_buffer_gets_every_instance() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, 3 * INSTANCE_SIZE);
    }

    #[test]
    fn a_patch_writes_only_the_bytes_of_its_instance() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4000);
        run(&mut renderer, &mut ui, 1);
        renderer.written_bytes = 0;
        ui.set_bg(quads[1].get().unwrap(), rgb(0x00ff00));
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, INSTANCE_SIZE);
    }

    #[test]
    fn close_changes_share_one_write_and_far_ones_do_not() {
        assert_eq!(
            join_close(vec![0..2, 4..5, 5 + WRITE_GAP..6 + WRITE_GAP]),
            vec![0..5, 5 + WRITE_GAP..6 + WRITE_GAP]
        );
        assert!(join_close(Vec::new()).is_empty());
    }

    #[test]
    fn instance_bytes_hold_the_fields_in_order() {
        let i = Instance {
            rect: [1., 2., 3., 4.],
            data: [5., 6., 7., 8.],
            clip: [9., 10., 11., 12.],
            color: 13,
            border_color: 14,
            border: 15.,
            kind: 16,
        };
        let words: Vec<u32> = instance_bytes(&[i, i]).as_chunks().0.iter().map(|w| u32::from_ne_bytes(*w)).collect();
        let floats = |from: u32| (from..from + 4).map(|k| (k as f32).to_bits());
        let one: Vec<u32> = floats(1).chain(floats(5)).chain(floats(9)).chain([13, 14, 15f32.to_bits(), 16]).collect();
        assert_eq!(words, [one.clone(), one].concat());
    }

    #[test]
    fn pictures_after_partial_copies_equal_a_new_renderers_picture() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4);
        for step in 0..12u32 {
            ui.set_bg(quads[step as usize % 4].get().unwrap(), rgb(step * 0x111111));
            if step % 3 == 2 {
                continue;
            }
            ui.prepare();
            let partial = renderer.capture(&ui, 100, 100).unwrap();
            let whole = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
            assert!(partial == whole, "step {step}");
        }
    }

    #[test]
    fn a_layer_that_changes_keeps_one_buffer_that_fits_it() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(3);
        for step in 0..12u32 {
            ui.set_bg(quads[0].get().unwrap(), rgb(step * 0x0a0a0a));
            run(&mut renderer, &mut ui, 1);
        }
        let gpu = &renderer.layers[cached_layer(&ui)];
        assert!(gpu.buffer.is_some());
        assert_eq!(gpu.capacity, (3 * INSTANCE_SIZE as u64).next_power_of_two());
    }

    #[test]
    fn a_layer_that_grew_gets_a_larger_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, layer_slot) = layered(3);
        run(&mut renderer, &mut ui, 1);
        let layer = cached_layer(&ui);
        let before = renderer.layers[layer].capacity;
        let parent = layer_slot.get().unwrap();
        for _ in 0..40 {
            ui.append(parent, div().h(2.).bg(rgb(0x00ff00)));
        }
        run(&mut renderer, &mut ui, 1);
        assert!(renderer.layers[layer].capacity > before);
        assert_eq!(renderer.layers[layer].capacity, (43 * INSTANCE_SIZE as u64).next_power_of_two());
    }

    #[test]
    fn a_window_at_rest_holds_no_layer_buffer_and_the_next_frame_is_the_same() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4000);
        run(&mut renderer, &mut ui, 2);
        ui.trim_memory(Trim::Idle);
        renderer.trim(Trim::Idle);
        assert!(renderer.layers.is_empty());
        ui.set_bg(quads[1].get().unwrap(), rgb(0x00ff00));
        ui.prepare();
        let after = renderer.capture(&ui, 100, 100).unwrap();
        let new = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
        assert!(after == new, "a change after the rest is drawn");
    }

    #[test]
    fn a_removed_layer_releases_its_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, layer_slot) = layered(3);
        run(&mut renderer, &mut ui, 2);
        let layer = cached_layer(&ui);
        assert!(renderer.layers[layer].buffer.is_some());
        ui.remove(layer_slot.get().unwrap());
        run(&mut renderer, &mut ui, 1);
        assert!(!ui.layer_live(layer as u32));
        assert!(renderer.layers[layer].buffer.is_none());
    }

    #[test]
    fn a_layer_that_became_much_smaller_gets_a_smaller_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(40);
        run(&mut renderer, &mut ui, 1);
        for slot in &quads[1..] {
            ui.remove(slot.get().unwrap());
        }
        run(&mut renderer, &mut ui, 1);
        let layer = cached_layer(&ui);
        let bytes = std::mem::size_of_val(ui.layer_instances(layer as u32).0);
        assert_eq!(renderer.layers[layer].capacity, bytes.max(64).next_power_of_two() as u64);
    }

    #[test]
    fn capture_of_an_empty_size_is_empty_and_not_an_error() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        ui.prepare();
        assert!(renderer.capture(&ui, 0, 10).unwrap().is_empty());
        assert!(renderer.capture(&ui, 10, 0).unwrap().is_empty());
    }

    #[test]
    fn capture_above_the_largest_texture_is_invalid_input() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        ui.prepare();
        let largest = renderer.device.limits().max_texture_dimension_2d as usize;
        let Err(err) = renderer.capture(&ui, largest + 1, 1) else { panic!("an error") };
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_red_quad_is_captured_red_in_bgra() {
        let mut renderer = Renderer::new().unwrap();
        let root = div().size_full().child(div().w(10.).h(10.).bg(rgb(0xff0000)));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(20., 20.), 1., root);
        ui.prepare();
        let bytes = renderer.capture(&ui, 20, 20).unwrap();
        assert_eq!(pixel(&bytes, 20, 5, 5), [0, 0, 255, 255]);
        assert_eq!(pixel(&bytes, 20, 15, 15), [255, 255, 255, 255]);
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn an_image_is_uploaded_once_and_dropped_when_removed() {
        let mut renderer = Renderer::new().unwrap();
        let image = Image::new(2, 2, vec![255; 16]).unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        let id = ui.add_image(image);
        ui.append(ui.root(), img(id).w(10.).h(10.));
        for _ in 0..3 {
            ui.prepare();
            renderer.capture(&ui, 10, 10).unwrap();
        }
        assert_eq!(renderer.image_uploads, 1);
        assert_eq!(renderer.images.len(), 1);
        ui.remove_image(id);
        ui.prepare();
        renderer.capture(&ui, 10, 10).unwrap();
        assert!(renderer.images.is_empty());
    }

    #[test]
    fn a_glyph_kind_draws_nothing_and_causes_no_error() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(20., 20.), 1., div());
        ui.prepare();
        let bytes = renderer.capture(&ui, 20, 20).unwrap();
        assert!(bytes.iter().all(|&b| b == 0 || b == 255));
        assert!(renderer.take_errors().is_empty());
    }

    #[test]
    fn a_draw_range_is_cut_to_the_instances_uploaded() {
        assert_eq!(clamp_range(2, 3, 10), Some((2, 3)));
        assert_eq!(clamp_range(8, 5, 10), Some((8, 2)));
        assert_eq!(clamp_range(10, 5, 10), None);
        assert_eq!(clamp_range(12, 1, 10), None);
        assert_eq!(clamp_range(0, 4, 0), None);
    }

    #[test]
    fn an_instance_is_64_bytes_with_its_rect_first() {
        assert_eq!(INSTANCE_SIZE, 64);
        let instance = Instance { rect: [1., 2., 3., 4.], kind: 7, ..Default::default() };
        let bytes = instance_bytes(&[instance, instance]);
        assert_eq!(bytes.len(), 128);
        assert_eq!(&bytes[0..4], &1f32.to_ne_bytes());
        assert_eq!(&bytes[60..64], &7u32.to_ne_bytes());
    }
}

#[cfg(test)]
mod surface_policy_tests {
    use super::*;

    #[test]
    fn only_a_device_destroyed_by_the_app_is_left_alone() {
        assert!(!exits_on_device_loss(wgpu::DeviceLostReason::Destroyed));
        assert!(exits_on_device_loss(wgpu::DeviceLostReason::Unknown));
    }

    #[test]
    fn the_surface_is_opaque_when_it_can_be() {
        use wgpu::CompositeAlphaMode::{Inherit, Opaque, PreMultiplied};
        assert_eq!(pick_alpha_mode(&[PreMultiplied, Opaque]), Opaque);
        assert_eq!(pick_alpha_mode(&[PreMultiplied, Inherit]), PreMultiplied);
        assert_eq!(pick_alpha_mode(&[]), wgpu::CompositeAlphaMode::Auto);
    }
}

#[cfg(test)]
mod props {
    use super::clamp_range;

    // 65aeb3d: a draw call asked for more instances than the layer had uploaded.
    #[test]
    fn a_draw_range_is_the_part_of_it_that_was_uploaded() {
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % u64::from(n)) as u32
        };
        for _ in 0..2000 {
            let (start, len, count) = (next(50), next(50), next(50));
            let want = (start < count && len > 0).then(|| (start, len.min(count - start)));
            assert_eq!(clamp_range(start, len, count), want, "range {start}+{len} of {count}");
        }
    }
}
