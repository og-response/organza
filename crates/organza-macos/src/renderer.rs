//! Metal: a few pipelines of one shader, per-layer instance buffers that are
//! uploaded only when a layer's version changes, one instanced draw per plan
//! item, and before them a depth pass for the middles of borders with no fill.

use std::io;
use std::ops::Range;
use std::ptr::NonNull;

use dispatch2::DispatchSemaphore;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSError, NSString};
use objc2_metal::{
    MTLBlendFactor, MTLBuffer, MTLClearColor, MTLColorWriteMask, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue,
    MTLCompareFunction, MTLDataType, MTLDepthStencilDescriptor, MTLDepthStencilState, MTLDevice, MTLDrawable,
    MTLFunctionConstantValues, MTLGPUFamily, MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState,
    MTLResourceOptions, MTLScissorRect, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use organza::scene::{Instance, KIND_ARC, KIND_GLYPH, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADOW, buffer_room};
use organza::{Color, ImageId, Trim, Ui};
use rustc_hash::FxHashMap;

use crate::atlas::{self, Atlas, Kind, SharedAtlas};

pub const FRAMES_IN_FLIGHT: usize = 3;

/// The bit of a kind of instance in a set of kinds.
const fn bit(kind: u32) -> u32 {
    1 << kind
}

/// The sets of kinds there is a pipeline for, smallest first. A draw call
/// runs the first that holds every kind in its layer. Its shader has no code
/// for the kinds left out, and a smaller shader shades a pixel faster: boxes
/// and text, which most layers hold, take about a fifth less GPU time alone.
/// The last holds every kind, and everything else.
const PIPELINE_KINDS: [u32; 4] = [
    bit(KIND_QUAD) | bit(KIND_GLYPH),
    bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SHADOW),
    bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SEGMENT) | bit(KIND_POLY4) | bit(KIND_ARC),
    u32::MAX,
];

/// In a set of kinds: a border with no fill and a large middle is among the
/// instances. A frame with such a layer draws the middles of its borders
/// with no fill in a depth pass first. Past every kind there is.
const HOLLOW: u32 = 1 << 31;

/// The area of a middle, in logical pixels, that is worth a depth pass: a
/// square of 128. The pass and the depth test cost some GPU time across the
/// whole target, so a frame whose borders have small middles does without.
const LARGE_MIDDLE: f32 = 128. * 128.;

/// The index in [`PIPELINE_KINDS`] of the pipeline that draws `kinds`.
fn pipeline_for(kinds: u32) -> usize {
    let kinds = kinds & !HOLLOW;
    PIPELINE_KINDS.iter().position(|&p| kinds & !p == 0).unwrap_or(PIPELINE_KINDS.len() - 1)
}

/// Whether the shader discards the whole middle of `instance`: a quad with a
/// border and no fill. The shader's `hollow` says the same.
fn hollow(instance: &Instance) -> bool {
    instance.kind == KIND_QUAD && instance.color == 0 && instance.border > 0.
}

/// The area of the middle the depth pass draws for a hollow `instance`, in
/// logical pixels: inset by its border or its largest corner, as the shader's
/// `vs_hole` insets it, less its last device pixel, which is left out here.
fn middle_area(instance: &Instance) -> f32 {
    let inset = instance.data.iter().fold(instance.border, |a, &r| a.max(r));
    let (w, h) = (instance.rect[2] - 2. * inset, instance.rect[3] - 2. * inset);
    if w > 0. && h > 0. { w * h } else { 0. }
}

/// The kinds of the instances in `ranges` of `instances`, one bit each, and
/// [`HOLLOW`] when one is hollow with a large middle. A kind past 30 sets
/// every bit, so it gets the pipeline of every kind.
fn kinds_in(instances: &[Instance], ranges: &[Range<u32>]) -> u32 {
    let mut kinds = 0;
    for range in ranges {
        for instance in &instances[range.start as usize..range.end as usize] {
            kinds |= if instance.kind < 31 { 1 << instance.kind } else { u32::MAX };
            if hollow(instance) && middle_area(instance) >= LARGE_MIDDLE {
                kinds |= HOLLOW;
            }
        }
    }
    kinds
}

/// The depth of a pixel no hollow border has claimed. The shader gives a
/// hollow border a depth between 0 and 1, and every other instance 0.
const CLEAR_DEPTH: f64 = 1.;

/// The depth numbers a frame can give hollow borders: one for each instance
/// drawn, while a float holds the number exactly.
const DEPTH_NUMBERS: usize = 1 << 24;

/// A draw call of the plan, with all it needs, so that the depth pass and
/// the colour pass draw the same.
struct Draw {
    buffer: Retained<Buffer>,
    /// The byte offset of the call's first instance in `buffer`.
    offset: usize,
    len: usize,
    kinds: u32,
    scissor: MTLScissorRect,
    uniforms: Uniforms,
    image: Option<Retained<Texture>>,
}

pub type Device = ProtocolObject<dyn MTLDevice>;
type Buffer = ProtocolObject<dyn MTLBuffer>;
pub type Texture = ProtocolObject<dyn MTLTexture>;

/// One buffer of a layer's instances, and the frame that last drew from it.
struct GpuBuffer {
    buffer: Retained<Buffer>,
    capacity: usize,
    /// The layer version the instances in it have.
    version: u64,
    /// The kinds of the instances in it, or more: a change only adds kinds.
    kinds: u32,
    /// `None` before the first upload.
    last_frame: Option<usize>,
}

/// The buffers of one layer. A layer that does not change keeps one.
#[derive(Default)]
struct GpuLayer {
    buffers: Vec<GpuBuffer>,
}

/// Whether a frame in flight may still read a buffer last drawn in frame
/// `last`, while frame `frame` is encoded. The semaphore lets at most
/// `FRAMES_IN_FLIGHT` frames run at once, so an older frame has finished.
fn in_flight(last: Option<usize>, frame: usize) -> bool {
    last.is_some_and(|last| last + FRAMES_IN_FLIGHT > frame)
}

/// Whether a buffer drawn in frame `last` is still worth keeping as a spare
/// for a layer that changes often.
fn recent(last: Option<usize>, frame: usize) -> bool {
    last.is_some_and(|last| last + 2 * FRAMES_IN_FLIGHT > frame)
}

/// Copies the instances in `ranges` into `buffer` at their own indices. The
/// ranges lie inside `instances`.
fn write_ranges(buffer: &Buffer, instances: &[Instance], ranges: &[Range<u32>]) {
    let stride = std::mem::size_of::<Instance>();
    let base = buffer.contents().as_ptr().cast::<u8>();
    for range in ranges {
        let start = range.start as usize;
        // SAFETY: the buffer holds at least as many bytes as `instances`,
        // the range lies inside `instances`, and no frame in flight reads
        // the buffer: the semaphore was waited on for those frames.
        unsafe {
            std::ptr::copy_nonoverlapping(
                instances.as_ptr().add(start).cast::<u8>(),
                base.add(start * stride),
                range.len() * stride,
            );
        }
    }
}

/// Draws a [`Ui`] with Metal. One `Renderer` draws one `Ui` for its whole
/// life: it keeps the GPU buffers of that Ui's layers and its image textures.
pub struct Renderer {
    device: Retained<Device>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    /// One for each set of kinds in [`PIPELINE_KINDS`]: the first for a
    /// pass with no depth target, the second for one with.
    pipelines: [Vec<Retained<ProtocolObject<dyn MTLRenderPipelineState>>>; 2],
    /// The depth pass: it writes depth in the middle of hollow borders, and no colour.
    hole_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    /// Writes the depth pass's depth.
    depth_write: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    /// Lets a pixel through unless the depth there is its own.
    depth_test: Retained<ProtocolObject<dyn MTLDepthStencilState>>,
    /// The depth target, the size of the last target drawn. Only the GPU's
    /// tile memory holds it where the GPU can do that.
    depth: Option<Retained<Texture>>,
    /// Mask glyphs, icons: one byte a pixel.
    pub(crate) atlas: SharedAtlas,
    /// Emoji, drawn in their own colours. Made by the first emoji.
    pub(crate) colour: SharedAtlas,
    /// One texture per image in use. Images never change, so each is written once.
    images: FxHashMap<ImageId, Retained<Texture>>,
    layers: Vec<GpuLayer>,
    semaphore: dispatch2::DispatchRetained<DispatchSemaphore>,
    /// The number of frames encoded so far.
    frame: usize,
    clear: [f64; 4],
    /// Whether what the page does not cover stays clear, for the glass behind it.
    see_through: bool,
    /// The texture [`Renderer::draw_offscreen`] draws into, kept between frames.
    offscreen: Option<Retained<Texture>>,
    /// The bytes uploaded to instance buffers, for the tests.
    #[cfg(test)]
    written_bytes: usize,
    /// Whether a draw call runs the smallest pipeline for its kinds, and
    /// whether the depth pass runs. Off in the tests that check they change
    /// no pixel.
    #[cfg(test)]
    shortcuts: Shortcuts,
}

/// The shortcuts a test can turn off.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct Shortcuts {
    specialize: bool,
    holes: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Uniforms {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    cut: [f32; 4],
    turn: [f32; 4],
}

/// An error for a Metal call that failed, with the reason Metal gives.
fn metal_error(what: &str, error: &NSError) -> io::Error {
    io::Error::other(format!("{what}: {}", error.localizedDescription()))
}

impl Renderer {
    /// A renderer on the system's Metal device. An error when the Mac has no
    /// device, command queue, shader, pipeline or atlas texture.
    pub fn new() -> io::Result<Renderer> {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().ok_or_else(|| io::Error::other("no Metal device"))?;
        let queue = device.newCommandQueue().ok_or_else(|| io::Error::other("no Metal command queue"))?;
        let source = NSString::from_str(include_str!("shader.metal"));
        let library = device
            .newLibraryWithSource_options_error(&source, None)
            .map_err(|error| metal_error("the shader does not compile", &error))?;
        let vs = library
            .newFunctionWithName(&NSString::from_str("vs"))
            .ok_or_else(|| io::Error::other("no shader function vs"))?;
        let desc = MTLRenderPipelineDescriptor::new();
        desc.setVertexFunction(Some(&vs));
        let attachment = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        attachment.setBlendingEnabled(true);
        attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
        attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let mut pipelines = [Vec::new(), Vec::new()];
        for kinds in PIPELINE_KINDS {
            let constants = MTLFunctionConstantValues::new();
            unsafe { constants.setConstantValue_type_atIndex(NonNull::from(&kinds).cast(), MTLDataType::UInt, 0) };
            for (depth, set) in pipelines.iter_mut().enumerate() {
                let (name, format) = if depth == 1 {
                    ("fs_depth", MTLPixelFormat::Depth32Float)
                } else {
                    ("fs", MTLPixelFormat::Invalid)
                };
                let fs = library
                    .newFunctionWithName_constantValues_error(&NSString::from_str(name), &constants)
                    .map_err(|error| metal_error("no fragment shader", &error))?;
                desc.setFragmentFunction(Some(&fs));
                desc.setDepthAttachmentPixelFormat(format);
                let pipeline = device
                    .newRenderPipelineStateWithDescriptor_error(&desc)
                    .map_err(|error| metal_error("no render pipeline", &error))?;
                set.push(pipeline);
            }
        }
        let vs_hole = library
            .newFunctionWithName(&NSString::from_str("vs_hole"))
            .ok_or_else(|| io::Error::other("no shader function vs_hole"))?;
        desc.setVertexFunction(Some(&vs_hole));
        desc.setFragmentFunction(None);
        desc.setDepthAttachmentPixelFormat(MTLPixelFormat::Depth32Float);
        attachment.setBlendingEnabled(false);
        attachment.setWriteMask(MTLColorWriteMask::None);
        let hole_pipeline = device
            .newRenderPipelineStateWithDescriptor_error(&desc)
            .map_err(|error| metal_error("no depth pipeline", &error))?;
        let depth_state = |compare: MTLCompareFunction, write: bool| {
            let desc = MTLDepthStencilDescriptor::new();
            desc.setDepthCompareFunction(compare);
            desc.setDepthWriteEnabled(write);
            device.newDepthStencilStateWithDescriptor(&desc).ok_or_else(|| io::Error::other("no depth state"))
        };
        let depth_write = depth_state(MTLCompareFunction::Always, true)?;
        let depth_test = depth_state(MTLCompareFunction::NotEqual, false)?;
        let atlas = Atlas::shared(&device, Kind::Mask);
        if !atlas.borrow_mut().make() {
            return Err(io::Error::other("no mask atlas texture"));
        }
        let colour = Atlas::shared(&device, Kind::Colour);
        Ok(Renderer {
            device,
            queue,
            pipelines,
            hole_pipeline,
            depth_write,
            depth_test,
            depth: None,
            atlas,
            colour,
            images: FxHashMap::default(),
            layers: Vec::new(),
            semaphore: DispatchSemaphore::new(FRAMES_IN_FLIGHT as isize),
            frame: 0,
            clear: [1., 1., 1., 1.],
            see_through: false,
            offscreen: None,
            #[cfg(test)]
            written_bytes: 0,
            #[cfg(test)]
            shortcuts: Shortcuts { specialize: true, holes: true },
        })
    }

    /// Whether a draw call runs the smallest pipeline for its kinds: always,
    /// but a test can make every call run the pipeline of every kind.
    fn specialize(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.specialize;
        #[cfg(not(test))]
        true
    }

    /// Whether the depth pass runs: always, but a test can turn it off.
    fn holes(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.holes;
        #[cfg(not(test))]
        true
    }

    /// The depth target for a target of `width` by `height` pixels: the kept
    /// one, or a new one when the size changed. In tile memory only on a GPU
    /// that has it, as Apple's GPUs do.
    fn depth_target(&mut self, width: usize, height: usize) -> Option<Retained<Texture>> {
        if let Some(depth) = &self.depth
            && (depth.width(), depth.height()) == (width, height)
        {
            return Some(depth.clone());
        }
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::Depth32Float,
                width,
                height,
                false,
            )
        };
        desc.setUsage(MTLTextureUsage::RenderTarget);
        let tiled = self.device.supportsFamily(MTLGPUFamily::Apple1);
        desc.setStorageMode(if tiled { MTLStorageMode::Memoryless } else { MTLStorageMode::Private });
        self.depth = self.device.newTextureWithDescriptor(&desc);
        self.depth.clone()
    }

    /// Sets the colour that each frame is cleared to before it is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = [colour.r as f64, colour.g as f64, colour.b as f64, colour.a as f64];
    }

    /// Leaves the pixels that the page does not cover clear, so that what is
    /// behind the window's layer shows there.
    pub(crate) fn set_see_through(&mut self, see_through: bool) {
        self.see_through = see_through;
    }

    /// Gives GPU memory back that a window at rest does not need: the targets
    /// and the buffers of every layer, and for [`Trim::Hidden`] the images too.
    /// The screen keeps the last frame, and the next one copies the instances
    /// it draws from the `Ui` again. Call it with [`Ui::trim_memory`].
    /// A command buffer keeps what it reads, so
    /// frames in flight still finish.
    pub fn trim(&mut self, how: Trim) {
        self.offscreen = None;
        self.depth = None;
        self.layers = Vec::new();
        if how == Trim::Hidden {
            self.images = FxHashMap::default();
        }
    }

    /// The Metal device this renderer draws with, for a layer that the app makes itself.
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The buffer that holds `layer` as it is in `ui`, for frame `frame`. The
    /// instances are written only when their version is new, and then into a
    /// buffer that no frame in flight reads. The buffer gets only the ranges
    /// that changed since the version it holds; a new buffer gets all.
    fn upload(&mut self, ui: &Ui, layer: u32, frame: usize) -> Option<(Retained<Buffer>, u32)> {
        let (instances, version) = ui.layer_instances(layer);
        if self.layers.len() <= layer as usize {
            self.layers.resize_with(layer as usize + 1, Default::default);
        }
        let gpu = &mut self.layers[layer as usize];
        if let Some(entry) = gpu.buffers.iter_mut().find(|b| b.version == version) {
            entry.last_frame = Some(frame);
            return Some((entry.buffer.clone(), entry.kinds));
        }
        let bytes = std::mem::size_of_val(instances).max(64);
        // A buffer much bigger than the instances is not reused: a layer that became small gets a small one.
        let free = gpu
            .buffers
            .iter()
            .position(|b| !in_flight(b.last_frame, frame) && b.capacity >= bytes && b.capacity <= 4 * bytes);
        let index = match free {
            Some(index) => index,
            None => {
                let capacity = buffer_room(bytes);
                let buffer =
                    self.device.newBufferWithLength_options(capacity, MTLResourceOptions::StorageModeShared)?;
                gpu.buffers.push(GpuBuffer { buffer, capacity, version: 0, kinds: 0, last_frame: None });
                gpu.buffers.len() - 1
            }
        };
        let entry = &mut gpu.buffers[index];
        // A new buffer has version 0, which has no answer: every instance is copied.
        let changes = ui.layer_changes(layer, entry.version);
        if changes.is_none() {
            entry.kinds = 0;
        }
        let ranges = changes.unwrap_or_else(|| std::iter::once(0..instances.len() as u32).collect());
        write_ranges(&entry.buffer, instances, &ranges);
        entry.kinds |= kinds_in(instances, &ranges);
        #[cfg(test)]
        {
            self.written_bytes +=
                ranges.iter().map(|r| (r.end - r.start) as usize * std::mem::size_of::<Instance>()).sum::<usize>();
        }
        entry.version = version;
        entry.last_frame = Some(frame);
        Some((entry.buffer.clone(), entry.kinds))
    }

    /// Drops the buffers no frame in flight reads and that are not needed:
    /// all of a layer that was removed, and a layer's buffers other than its
    /// current one once they have been idle for a while.
    fn release(&mut self, ui: &Ui, frame: usize) {
        self.layers.resize_with(ui.layer_slots(), Default::default);
        for (slot, gpu) in self.layers.iter_mut().enumerate() {
            let live = ui.layer_live(slot as u32);
            let version = ui.layer_instances(slot as u32).1;
            gpu.buffers.retain(|b| {
                in_flight(b.last_frame, frame) || (live && (b.version == version || recent(b.last_frame, frame)))
            });
        }
    }

    /// The texture of an image, made and filled the first time it is drawn.
    fn image_texture(&mut self, ui: &Ui, id: ImageId) -> Option<Retained<Texture>> {
        if let Some(texture) = self.images.get(&id) {
            return Some(texture.clone());
        }
        let image = ui.image(id)?;
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 {
            return None;
        }
        let texture = atlas::texture(&self.device, MTLPixelFormat::RGBA8Unorm, width, height)?;
        atlas::write_region(&texture, 0, 0, width, height, &image.pixels);
        self.images.insert(id, texture.clone());
        Some(texture)
    }

    /// Draws the plan `ui.prepare()` returned into the layer's next drawable.
    pub fn draw(&mut self, ui: &Ui, layer: &CAMetalLayer) {
        self.semaphore.wait(dispatch2::DispatchTime::FOREVER);
        let Some(drawable) = layer.nextDrawable() else {
            self.semaphore.signal();
            return;
        };
        let Some(commands) = self.encode(ui, &drawable.texture()) else {
            self.semaphore.signal();
            return;
        };
        let semaphore = self.semaphore.clone();
        let done = block2::RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            semaphore.signal();
        });
        unsafe { commands.addCompletedHandler(block2::RcBlock::as_ptr(&done)) };
        let drawable: &ProtocolObject<dyn MTLDrawable> = ProtocolObject::from_ref(&*drawable);
        commands.presentDrawable(drawable);
        commands.commit();
    }

    /// Draws the plan into a new offscreen texture of `width` by `height`
    /// pixels and returns its bytes: BGRA, `width * 4` bytes per row.
    pub fn capture(&mut self, ui: &Ui, width: usize, height: usize) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        self.semaphore.wait(dispatch2::DispatchTime::FOREVER);
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width,
                height,
                false,
            )
        };
        desc.setUsage(MTLTextureUsage::RenderTarget);
        desc.setStorageMode(MTLStorageMode::Shared);
        let target = self.device.newTextureWithDescriptor(&desc).expect("capture texture");
        if let Some(commands) = self.encode(ui, &target) {
            commands.commit();
            commands.waitUntilCompleted();
        }
        self.semaphore.signal();

        atlas::read(&target, [0, 0, width, height], 4)
    }

    /// Draws the plan into a kept texture of `width` by `height` pixels, that
    /// only the GPU reads, waits until the GPU is done and returns the GPU's
    /// time for the frame in seconds, from its start to its end. A benchmark
    /// of the GPU's share of a frame reads this. `None` for a size with no
    /// pixels, and when Metal gives no texture, buffer or encoder.
    pub fn draw_offscreen(&mut self, ui: &Ui, width: usize, height: usize) -> Option<f64> {
        if width == 0 || height == 0 {
            return None;
        }
        if self.offscreen.as_ref().is_none_or(|t| (t.width(), t.height()) != (width, height)) {
            let desc = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::BGRA8Unorm,
                    width,
                    height,
                    false,
                )
            };
            desc.setUsage(MTLTextureUsage::RenderTarget);
            desc.setStorageMode(MTLStorageMode::Private);
            self.offscreen = Some(self.device.newTextureWithDescriptor(&desc)?);
        }
        let target = self.offscreen.clone()?;
        self.semaphore.wait(dispatch2::DispatchTime::FOREVER);
        let commands = self.encode(ui, &target);
        if let Some(commands) = &commands {
            commands.commit();
            commands.waitUntilCompleted();
        }
        self.semaphore.signal();
        commands.map(|c| c.GPUEndTime() - c.GPUStartTime())
    }

    /// Records the plan into a command buffer that draws into `target`, and
    /// returns it uncommitted. `None` when Metal gives no buffer, encoder or
    /// depth target.
    fn encode(&mut self, ui: &Ui, target: &Texture) -> Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        let frame = self.frame;
        self.frame += 1;
        self.release(ui, frame);
        let (tw, th) = (target.width(), target.height());
        // Textures of images that were removed are no longer drawn: drop them.
        self.images.retain(|id, _| ui.image(*id).is_some());
        // A page's background usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(tw, th);
        let draws = self.draws(ui, frame, (tw, th), backdrop.is_some());
        let holes = self.holes() && draws.iter().any(|d| d.kinds & HOLLOW != 0);
        let depth = if holes { Some(self.depth_target(tw, th)?) } else { None };

        let pass = MTLRenderPassDescriptor::new();
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(target));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setStoreAction(MTLStoreAction::Store);
        let [r, g, b, a] = match backdrop {
            Some(c) => {
                let channel = |shift: u32| f64::from((c >> shift) & 0xff) / 255.;
                [channel(0), channel(8), channel(16), 1.]
            }
            None if self.see_through => [0.; 4],
            None => self.clear,
        };
        color.setClearColor(MTLClearColor { red: r, green: g, blue: b, alpha: a });
        if let Some(depth) = &depth {
            let attachment = pass.depthAttachment();
            attachment.setTexture(Some(depth));
            attachment.setLoadAction(MTLLoadAction::Clear);
            attachment.setStoreAction(MTLStoreAction::DontCare);
            attachment.setClearDepth(CLEAR_DEPTH);
        }

        let commands = self.queue.commandBuffer()?;
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass)?;
        let mask = self.atlas.borrow().texture().cloned();
        if let Some(mask) = &mask {
            unsafe {
                encoder.setFragmentTexture_atIndex(Some(mask), 0);
                encoder.setFragmentTexture_atIndex(Some(mask), 1);
            }
        }
        if let Some(colour) = &self.colour.borrow().texture().cloned() {
            unsafe { encoder.setFragmentTexture_atIndex(Some(colour), 2) };
        }

        let set = |draw: &Draw| unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&draw.buffer), draw.offset, 0);
            let uniforms = NonNull::from(&draw.uniforms).cast();
            encoder.setVertexBytes_length_atIndex(uniforms, std::mem::size_of::<Uniforms>(), 1);
            encoder.setScissorRect(draw.scissor);
        };
        let strip = |draw: &Draw| unsafe {
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                draw.len,
            );
        };
        if holes {
            encoder.setRenderPipelineState(&self.hole_pipeline);
            encoder.setDepthStencilState(Some(&self.depth_write));
            for draw in draws.iter().filter(|d| d.kinds & HOLLOW != 0) {
                set(draw);
                strip(draw);
            }
            encoder.setDepthStencilState(Some(&self.depth_test));
        }
        let pipelines = &self.pipelines[usize::from(holes)];
        let mut pipeline = None;
        for draw in &draws {
            let wanted = if self.specialize() { pipeline_for(draw.kinds) } else { PIPELINE_KINDS.len() - 1 };
            if pipeline != Some(wanted) {
                encoder.setRenderPipelineState(&pipelines[wanted]);
                pipeline = Some(wanted);
            }
            if let Some(texture) = &draw.image {
                unsafe { encoder.setFragmentTexture_atIndex(Some(texture), 1) };
            }
            set(draw);
            unsafe {
                let uniforms = NonNull::from(&draw.uniforms).cast();
                encoder.setFragmentBytes_length_atIndex(uniforms, std::mem::size_of::<Uniforms>(), 1);
            }
            strip(draw);
        }
        encoder.endEncoding();
        Some(commands)
    }

    /// The draw calls of the plan for a target of `size` pixels: their
    /// layers uploaded, their images made, and those that draw nothing left
    /// out. With `backdrop` the first call skips its first instance, which
    /// the clear draws.
    fn draws(&mut self, ui: &Ui, frame: usize, (tw, th): (usize, usize), backdrop: bool) -> Vec<Draw> {
        let scale = ui.scale();
        let (mask_size, colour_size) = (self.atlas.borrow().size() as f32, self.colour.borrow().size() as f32);
        let stride = std::mem::size_of::<Instance>();
        let mut draws = Vec::with_capacity(ui.plan().len());
        let mut bound: Option<(u32, Retained<Buffer>, u32)> = None;
        // The instances drawn before the call: hollow borders number theirs from it.
        let mut drawn = 0;
        for (index, item) in ui.plan().iter().enumerate() {
            let x0 = (item.clip.x * scale).floor().max(0.) as usize;
            let y0 = (item.clip.y * scale).floor().max(0.) as usize;
            let x1 = ((item.clip.x + item.clip.w) * scale).ceil().max(0.) as usize;
            let y1 = ((item.clip.y + item.clip.h) * scale).ceil().max(0.) as usize;
            let (x0, y0, x1, y1) = (x0.min(tw), y0.min(th), x1.min(tw), y1.min(th));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (buffer, kinds) = match &bound {
                Some((l, buf, kinds)) if *l == item.layer => (buf.clone(), *kinds),
                _ => {
                    let Some((buf, kinds)) = self.upload(ui, item.layer, frame) else { continue };
                    bound = Some((item.layer, buf.clone(), kinds));
                    (buf, kinds)
                }
            };
            let count = ui.layer_instances(item.layer).0.len() as u32;
            let Some((mut start, mut len)) = clamp_range(item.start, item.len, count) else { continue };
            if index == 0 && backdrop {
                start += 1;
                len -= 1;
                if len == 0 {
                    continue;
                }
            }
            let image = match item.image {
                Some(id) => match self.image_texture(ui, id) {
                    Some(texture) => Some(texture),
                    None => continue,
                },
                None => None,
            };
            let len = len as usize;
            // Past the numbers a float holds, borders get no depth and are drawn whole.
            let numbered = if drawn + len < DEPTH_NUMBERS { drawn as f32 } else { -1. };
            drawn += len;
            draws.push(Draw {
                buffer,
                offset: start as usize * stride,
                len,
                kinds,
                scissor: MTLScissorRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 },
                uniforms: Uniforms {
                    a: [tw as f32, th as f32, item.offset.x, item.offset.y],
                    b: [scale, mask_size, mask_size, item.zoom],
                    c: [colour_size, colour_size, item.opacity, numbered],
                    cut: item.cut.map_or(organza::scene::NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]),
                    turn: [item.turn[0], item.turn[1], f32::from(u8::from(item.is_turned())), 0.],
                },
                image,
            });
        }
        draws
    }
}

/// A draw call's range of instances, cut to the `count` the layer holds.
/// `None` when no instance is left to draw.
fn clamp_range(start: u32, len: u32, count: u32) -> Option<(u32, u32)> {
    let len = len.min(count.saturating_sub(start));
    (len > 0).then_some((start, len))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// FFI-07: for any `start`, `len` and `count`, a range `clamp_range` returns is non-empty and
    /// inside `count`, starts where it was asked to, and is the largest such: no instance that
    /// the draw call asked for and the layer holds is cut off. `None` only when nothing is left.
    #[kani::proof]
    fn clamp_range_stays_inside_the_layer() {
        let (start, len, count): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
        match clamp_range(start, len, count) {
            Some((s, n)) => {
                assert!(s == start && n > 0 && n <= len);
                assert!(u64::from(s) + u64::from(n) <= u64::from(count));
                assert!(n == len || u64::from(s) + u64::from(n) == u64::from(count));
            }
            None => assert!(len == 0 || start >= count),
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::scene::{KIND_IMAGE, KIND_SHADOW};
    use organza::text::FakeText;
    use organza::{El, Shadow, Slot, Ui, canvas, div, img, point, rgb, size, text};

    use super::*;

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

    /// The layer the quads are in: the first live layer that is not the root.
    fn cached_layer(ui: &Ui) -> usize {
        (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).expect("a cached layer") as usize
    }

    /// Prepares and draws `frames` frames, each one after the last.
    fn run(renderer: &mut Renderer, ui: &mut Ui, frames: usize) {
        for _ in 0..frames {
            ui.prepare();
            renderer.capture(ui, 100, 100);
        }
    }

    #[test]
    fn a_frame_in_flight_is_the_only_reader_a_buffer_has_to_wait_for() {
        assert!(!in_flight(None, 5));
        assert!(in_flight(Some(4), 5));
        assert!(in_flight(Some(3), 5));
        assert!(!in_flight(Some(2), 5), "three frames back is done");
    }

    #[test]
    fn a_layer_that_does_not_change_holds_one_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 8);
        let layer = cached_layer(&ui);
        assert_eq!(renderer.layers[layer].buffers.len(), 1);
    }

    #[test]
    fn a_layer_that_changes_every_frame_holds_no_more_than_the_frames_in_flight() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(3);
        for step in 0..12u32 {
            ui.set_bg(quads[0].get().unwrap(), rgb(step * 0x0a0a0a));
            run(&mut renderer, &mut ui, 1);
        }
        let layer = cached_layer(&ui);
        assert!(
            renderer.layers[layer].buffers.len() <= FRAMES_IN_FLIGHT,
            "{} buffers",
            renderer.layers[layer].buffers.len()
        );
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
        let after = renderer.capture(&ui, 100, 100);
        let new = Renderer::new().unwrap().capture(&ui, 100, 100);
        assert!(after == new, "a change after the rest is drawn");
    }

    #[test]
    fn a_removed_layer_releases_its_buffers() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, layer_slot) = layered(3);
        run(&mut renderer, &mut ui, 2);
        let layer = cached_layer(&ui);
        assert!(!renderer.layers[layer].buffers.is_empty());
        ui.remove(layer_slot.get().unwrap());
        run(&mut renderer, &mut ui, FRAMES_IN_FLIGHT + 1);
        assert!(!ui.layer_live(layer as u32));
        assert!(renderer.layers[layer].buffers.is_empty());
    }

    #[test]
    fn a_layer_that_became_much_smaller_gets_a_smaller_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(40);
        run(&mut renderer, &mut ui, 2);
        for slot in &quads[1..] {
            ui.remove(slot.get().unwrap());
        }
        run(&mut renderer, &mut ui, 2 * FRAMES_IN_FLIGHT);
        let layer = cached_layer(&ui);
        let bytes = std::mem::size_of_val(ui.layer_instances(layer as u32).0);
        let buffers = &renderer.layers[layer].buffers;
        assert_eq!(buffers.len(), 1, "the big buffer is released");
        assert_eq!(buffers[0].capacity, bytes.max(64).next_power_of_two());
    }

    #[test]
    fn capture_of_an_empty_size_is_empty() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        ui.prepare();
        assert!(renderer.capture(&ui, 0, 10).is_empty());
        assert!(renderer.capture(&ui, 10, 0).is_empty());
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
    fn a_new_buffer_gets_every_instance() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, 3 * std::mem::size_of::<Instance>());
    }

    #[test]
    fn a_patch_writes_only_the_bytes_of_its_instance_into_an_older_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4000);
        let quad = quads[1].get().unwrap();
        for step in 0..=FRAMES_IN_FLIGHT as u32 {
            ui.set_bg(quad, rgb(0x0a0a0a * step));
            run(&mut renderer, &mut ui, 1);
        }
        renderer.written_bytes = 0;
        ui.set_bg(quad, rgb(0x00ff00));
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, std::mem::size_of::<Instance>());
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
            let partial = renderer.capture(&ui, 100, 100);
            let whole = Renderer::new().unwrap().capture(&ui, 100, 100);
            assert!(partial == whole, "step {step}");
        }
    }

    /// A page with every kind of instance, in layers that hold different sets
    /// of kinds, so that draw calls run each pipeline: boxes and text; boxes
    /// and shadows; inset shadows; lines, polygons and arcs; gradients, an image and emoji.
    /// Borders with no fill have small and large middles, thin and thick
    /// borders, small and large corners, at whole and fractional places, cut
    /// by a clip, faded, scaled and moved by a fraction, over filled boxes and
    /// under a fill drawn after them.
    fn every_kind_page(image: ImageId, backdrop: u32) -> El {
        let card = |w: f32, h: f32, r: f32, b: f32| {
            div().absolute().w(w).h(h).rounded(r).border(b).border_color(rgb(0x3060c0).opacity(0.8))
        };
        let mut boxes = div().absolute().size_full().layer().child(card(170., 160., 8., 1.).left(30.5).top(40.25));
        for (n, (x, y)) in [(4., 4.), (60.5, 7.25), (10.3, 70.6), (90., 90.), (3.7, 120.1)].into_iter().enumerate() {
            let n = n as f32;
            boxes = boxes
                .child(div().absolute().left(x + 6.).top(y + 4.).w(20.).h(8.).bg(rgb(0xe02020)))
                .child(card(40. + n * 7.5, 30.5 + n, 2. + n * 4., 1. + n * 0.75).left(x).top(y))
                .child(div().absolute().left(x + 2.).top(y + 20.).w(12.).h(4.).bg(rgb(0x20a020)))
                .child(text("Ag 12").absolute().left(x + 3.).top(y + 8.).text_color(rgb(0x202020)));
        }
        let boxes = boxes
            .child(card(5., 5., 1., 2.).left(140.).top(4.))
            .child(card(30., 12., 20., 1.).left(130.).top(130.))
            .child(card(20., 30., 2., 6.).left(150.).top(100.))
            .child(
                div()
                    .absolute()
                    .left(120.)
                    .top(10.)
                    .w(30.)
                    .h(50.)
                    .overflow_hidden()
                    .child(card(60., 70., 6., 2.).left(-10.).top(-5.)),
            )
            .child(div().absolute().left(100.).top(60.).w(50.).h(30.).opacity(0.5).child(card(48., 28., 5., 1.5)))
            .child(div().absolute().left(20.).top(140.).w(60.).h(30.).scale(1.37).child(card(56., 26., 7., 1.)))
            .child(
                div()
                    .absolute()
                    .left(100.)
                    .top(150.)
                    .w(60.)
                    .h(30.)
                    .translate(0.3, 0.6)
                    .child(card(50.5, 20.25, 4., 1.25)),
            );
        let shadows = div()
            .absolute()
            .size_full()
            .layer()
            .child(div().absolute().left(150.5).top(170.).w(40.).h(25.).rounded(6.).bg(rgb(0xffffff)).shadow(
                rgb(0x000000).opacity(0.3),
                point(0., 2.),
                8.,
                0.,
            ))
            .child(card(30., 20., 4., 1.).left(160.).top(172.));
        let insets = div().absolute().size_full().layer().child(
            card(40., 24., 7., 1.5).left(105.).top(172.).bg(rgb(0xe0e0e0)).shadows([
                Shadow::new(rgb(0xffffff), point(0., 1.), 0., 0.).inset(),
                Shadow::new(rgb(0x000000).opacity(0.4), point(1., 2.), 6., 1.).inset(),
                Shadow::new(rgb(0x000000).opacity(0.3), point(0., 1.), 3., 0.),
            ]),
        );
        let shapes = div().absolute().left(5.).top(170.).w(60.).h(40.).layer().child(
            canvas(|c| {
                c.line(point(0., 0.), point(60., 30.), 2.5, rgb(0x8020a0));
                c.triangle(point(5., 35.), point(25., 10.), point(40., 38.), rgb(0x20a080).opacity(0.7));
                c.arc(point(45., 15.), 10., 0.5, 4., 3., rgb(0xc06000));
            })
            .size_full(),
        );
        let pictures = div()
            .absolute()
            .left(70.)
            .top(195.)
            .w(140.)
            .h(24.)
            .layer()
            .child(div().absolute().left(0.).top(0.).w(50.).h(20.).rounded(5.).bg_gradient(
                30.,
                rgb(0xff0000),
                rgb(0x0000ff),
            ))
            .child(img(image).absolute().left(55.5).top(1.).w(30.).h(20.).rounded(4.))
            .child(text("\u{1F600}\u{1F680}").absolute().left(90.).top(0.));
        div().size_full().bg(rgb(backdrop)).child(boxes).child(shadows).child(insets).child(shapes).child(pictures)
    }

    #[test]
    fn an_inset_line_is_sharp_and_a_blurred_one_fades_inwards() {
        for scale in [0.64f32, 0.875, 1., 1.25, 1.5, 2.] {
            let side = (100. * scale).round() as usize;
            // The red of the column through the middle of a box from 20 to 60.
            let column = |shadow: Shadow| -> Vec<u8> {
                let card = div().absolute().left(20.).top(20.).w(60.).h(40.).bg(rgb(0x404040)).shadows(shadow);
                let page = div().size_full().bg(rgb(0x202020)).child(card);
                let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), scale, page);
                ui.prepare();
                let pixels = Renderer::new().unwrap().capture(&ui, side, side);
                let x = (50. * scale).round() as usize;
                (0..side).map(|y| pixels[(y * side + x) * 4 + 2]).collect()
            };
            let (top, bottom) = ((20. * scale).round() as usize, (60. * scale).round() as usize);
            let line = column(Shadow::new(rgb(0xffffff), point(0., 1.), 0., 0.).inset());
            let thick = (scale.floor() as usize).max(1);
            for (y, &red) in line.iter().enumerate() {
                let expect = match y {
                    _ if y < top || y >= bottom => 0x20,
                    _ if y < top + thick => 0xff,
                    _ => 0x40,
                };
                assert_eq!(red, expect, "scale {scale}, row {y} of a box from {top} to {bottom}");
            }
            let soft = column(Shadow::new(rgb(0x000000), point(0., 0.), 12., 0.).inset());
            let half = &soft[top..(top + bottom) / 2];
            assert!(half.windows(2).all(|w| w[0] <= w[1]), "scale {scale}: it fades inwards: {half:?}");
            assert!(half[0] < 0x28 && half[half.len() - 1] >= 0x3e, "scale {scale}: from dark to the fill: {half:?}");
        }
    }

    #[test]
    fn the_smaller_pipelines_and_the_depth_pass_change_no_pixel() {
        let pixels: Vec<u8> = (0..16 * 16).flat_map(|i: u32| [(i * 16) as u8, (255 - i) as u8, 90, 255]).collect();
        for backdrop in [0xfafafa, 0x101418] {
            for scale in [1., 1.5, 2., 3.] {
                let (w, h) = (220., 225.);
                let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
                let draw = |shortcuts: Shortcuts| {
                    let mut renderer = Renderer::new().unwrap();
                    renderer.shortcuts = shortcuts;
                    let text = crate::CoreText::new(&renderer);
                    let mut ui = Ui::new(Box::new(text), size(w, h), scale, div().size_full());
                    let image = ui.add_image(organza::Image::new(16, 16, pixels.clone()).unwrap());
                    let root = ui.root();
                    ui.append(root, every_kind_page(image, backdrop));
                    ui.prepare();
                    let bytes = renderer.capture(&ui, pw, ph);
                    (bytes, renderer)
                };
                let (without, _) = draw(Shortcuts { specialize: false, holes: false });
                assert_eq!(without.len(), pw * ph * 4);
                for shortcuts in [
                    Shortcuts { specialize: true, holes: false },
                    Shortcuts { specialize: false, holes: true },
                    Shortcuts { specialize: true, holes: true },
                ] {
                    let (with, renderer) = draw(shortcuts);
                    let kinds: Vec<u32> = renderer.layers.iter().flat_map(|l| &l.buffers).map(|b| b.kinds).collect();
                    for pipeline in 0..PIPELINE_KINDS.len() {
                        assert!(kinds.iter().any(|&k| pipeline_for(k) == pipeline), "no call runs pipeline {pipeline}");
                    }
                    assert!(kinds.iter().any(|&k| k & HOLLOW != 0), "no layer has a large middle");
                    let differ: Vec<_> = with
                        .chunks(4)
                        .zip(without.chunks(4))
                        .enumerate()
                        .filter(|(_, (a, b))| a != b)
                        .map(|(at, (a, b))| (at % pw, at / pw, a.to_vec(), b.to_vec()))
                        .collect();
                    assert!(
                        differ.is_empty(),
                        "{shortcuts:?}, backdrop {backdrop:06x} scale {scale}: {} pixels differ, the first (x, y, \
                         with, without): {:?}",
                        differ.len(),
                        &differ[..differ.len().min(8)]
                    );
                }
            }
        }
    }

    #[test]
    fn a_call_runs_the_first_pipeline_that_holds_its_kinds() {
        assert_eq!(pipeline_for(bit(KIND_QUAD)), 0);
        assert_eq!(pipeline_for(bit(KIND_GLYPH) | HOLLOW), 0);
        assert_eq!(pipeline_for(bit(KIND_QUAD) | bit(KIND_SHADOW)), 1);
        assert_eq!(pipeline_for(bit(KIND_ARC)), 2);
        assert_eq!(pipeline_for(bit(KIND_SHADOW) | bit(KIND_ARC)), 3);
        assert_eq!(pipeline_for(bit(KIND_IMAGE)), 3);
        assert_eq!(pipeline_for(0), 0);
    }

    #[test]
    fn only_a_border_with_no_fill_and_a_large_middle_marks_its_layer_hollow() {
        let quad = |w: f32, h: f32, color: u32, border: f32, r: f32| Instance {
            rect: [0., 0., w, h],
            data: [r; 4],
            clip: organza::scene::NO_CLIP,
            color,
            border_color: 0xff00_0000,
            border,
            kind: KIND_QUAD,
        };
        let kinds = |i: Instance| kinds_in(&[i], &[Range { start: 0, end: 1 }]);
        assert_eq!(kinds(quad(200., 200., 0, 1., 4.)), bit(KIND_QUAD) | HOLLOW);
        assert_eq!(kinds(quad(200., 200., 0xff00_0000, 1., 4.)), bit(KIND_QUAD), "a fill");
        assert_eq!(kinds(quad(200., 200., 0, 0., 4.)), bit(KIND_QUAD), "no border");
        assert_eq!(kinds(quad(200., 60., 0, 1., 4.)), bit(KIND_QUAD), "a small middle");
        assert_eq!(kinds(quad(200., 200., 0, 1., 40.)), bit(KIND_QUAD), "a large corner makes the middle small");
        assert_eq!(kinds(Instance { kind: 40, ..quad(1., 1., 0, 0., 0.) }), u32::MAX, "a kind past the bits");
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
