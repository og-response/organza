//! Metal: one pipeline, per-layer instance buffers that are uploaded only
//! when a layer's version changes, one instanced draw per plan item.

use std::io;
use std::ops::Range;
use std::ptr::NonNull;

use dispatch2::DispatchSemaphore;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSError, NSString};
use objc2_metal::{
    MTLBlendFactor, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice,
    MTLDrawable, MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions, MTLScissorRect,
    MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use organza::scene::Instance;
use organza::{Color, ImageId, Ui};
use rustc_hash::FxHashMap;

use crate::atlas::{self, Atlas, Kind, SharedAtlas};

pub const FRAMES_IN_FLIGHT: usize = 3;

pub type Device = ProtocolObject<dyn MTLDevice>;
type Buffer = ProtocolObject<dyn MTLBuffer>;
pub type Texture = ProtocolObject<dyn MTLTexture>;

/// One buffer of a layer's instances, and the frame that last drew from it.
struct GpuBuffer {
    buffer: Retained<Buffer>,
    capacity: usize,
    /// The layer version the instances in it have.
    version: u64,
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
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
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
    /// The texture [`Renderer::draw_offscreen`] draws into, kept between frames.
    offscreen: Option<Retained<Texture>>,
    /// The bytes uploaded to instance buffers, for the tests.
    #[cfg(test)]
    written_bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Uniforms {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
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
        let fs = library
            .newFunctionWithName(&NSString::from_str("fs"))
            .ok_or_else(|| io::Error::other("no shader function fs"))?;
        let desc = MTLRenderPipelineDescriptor::new();
        desc.setVertexFunction(Some(&vs));
        desc.setFragmentFunction(Some(&fs));
        let attachment = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        attachment.setBlendingEnabled(true);
        attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
        attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let pipeline = device
            .newRenderPipelineStateWithDescriptor_error(&desc)
            .map_err(|error| metal_error("no render pipeline", &error))?;
        let atlas = Atlas::shared(&device, Kind::Mask);
        if !atlas.borrow_mut().make() {
            return Err(io::Error::other("no mask atlas texture"));
        }
        let colour = Atlas::shared(&device, Kind::Colour);
        Ok(Renderer {
            device,
            queue,
            pipeline,
            atlas,
            colour,
            images: FxHashMap::default(),
            layers: Vec::new(),
            semaphore: DispatchSemaphore::new(FRAMES_IN_FLIGHT as isize),
            frame: 0,
            clear: [1., 1., 1., 1.],
            offscreen: None,
            #[cfg(test)]
            written_bytes: 0,
        })
    }

    /// Sets the colour that each frame is cleared to before it is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = [colour.r as f64, colour.g as f64, colour.b as f64, colour.a as f64];
    }

    /// The Metal device this renderer draws with, for a layer that the app makes itself.
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The buffer that holds `layer` as it is in `ui`, for frame `frame`. The
    /// instances are written only when their version is new, and then into a
    /// buffer that no frame in flight reads. The buffer gets only the ranges
    /// that changed since the version it holds; a new buffer gets all.
    fn upload(&mut self, ui: &Ui, layer: u32, frame: usize) -> Option<Retained<Buffer>> {
        let (instances, version) = ui.layer_instances(layer);
        if self.layers.len() <= layer as usize {
            self.layers.resize_with(layer as usize + 1, Default::default);
        }
        let gpu = &mut self.layers[layer as usize];
        if let Some(entry) = gpu.buffers.iter_mut().find(|b| b.version == version) {
            entry.last_frame = Some(frame);
            return Some(entry.buffer.clone());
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
                let capacity = bytes.next_power_of_two();
                let buffer =
                    self.device.newBufferWithLength_options(capacity, MTLResourceOptions::StorageModeShared)?;
                gpu.buffers.push(GpuBuffer { buffer, capacity, version: 0, last_frame: None });
                gpu.buffers.len() - 1
            }
        };
        let entry = &mut gpu.buffers[index];
        // A new buffer has version 0, which has no answer: every instance is copied.
        let ranges = ui
            .layer_changes(layer, entry.version)
            .unwrap_or_else(|| std::iter::once(0..instances.len() as u32).collect());
        write_ranges(&entry.buffer, instances, &ranges);
        #[cfg(test)]
        {
            self.written_bytes +=
                ranges.iter().map(|r| (r.end - r.start) as usize * std::mem::size_of::<Instance>()).sum::<usize>();
        }
        entry.version = version;
        entry.last_frame = Some(frame);
        Some(entry.buffer.clone())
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
    /// returns it uncommitted. `None` when Metal gives no buffer or encoder.
    fn encode(&mut self, ui: &Ui, target: &Texture) -> Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        let frame = self.frame;
        self.frame += 1;
        self.release(ui, frame);
        let scale = ui.scale();
        let (tw, th) = (target.width(), target.height());
        let mask = self.atlas.borrow().texture().cloned();
        let (mask_size, colour_size) = (self.atlas.borrow().size() as f32, self.colour.borrow().size() as f32);
        let colour = self.colour.borrow().texture().cloned();

        let pass = MTLRenderPassDescriptor::new();
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(target));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setStoreAction(MTLStoreAction::Store);
        // A page's background usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(tw, th);
        let [r, g, b, a] = match backdrop {
            Some(c) => {
                let channel = |shift: u32| f64::from((c >> shift) & 0xff) / 255.;
                [channel(0), channel(8), channel(16), 1.]
            }
            None => self.clear,
        };
        color.setClearColor(MTLClearColor { red: r, green: g, blue: b, alpha: a });

        // Textures of images that were removed are no longer drawn: drop them.
        self.images.retain(|id, _| ui.image(*id).is_some());
        let commands = self.queue.commandBuffer()?;
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass)?;
        encoder.setRenderPipelineState(&self.pipeline);
        if let Some(mask) = &mask {
            unsafe {
                encoder.setFragmentTexture_atIndex(Some(mask), 0);
                encoder.setFragmentTexture_atIndex(Some(mask), 1);
            }
        }
        if let Some(colour) = &colour {
            unsafe { encoder.setFragmentTexture_atIndex(Some(colour), 2) };
        }

        let mut bound: Option<(u32, Retained<Buffer>)> = None;
        let stride = std::mem::size_of::<Instance>();
        for (index, item) in ui.plan().iter().enumerate() {
            let x0 = (item.clip.x * scale).floor().max(0.) as usize;
            let y0 = (item.clip.y * scale).floor().max(0.) as usize;
            let x1 = ((item.clip.x + item.clip.w) * scale).ceil().max(0.) as usize;
            let y1 = ((item.clip.y + item.clip.h) * scale).ceil().max(0.) as usize;
            let (x0, y0, x1, y1) = (x0.min(tw), y0.min(th), x1.min(tw), y1.min(th));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let buffer = match &bound {
                Some((l, buf)) if *l == item.layer => buf.clone(),
                _ => {
                    let Some(buf) = self.upload(ui, item.layer, frame) else { continue };
                    bound = Some((item.layer, buf.clone()));
                    buf
                }
            };
            let count = ui.layer_instances(item.layer).0.len() as u32;
            let Some((mut start, mut len)) = clamp_range(item.start, item.len, count) else { continue };
            if index == 0 && backdrop.is_some() {
                start += 1;
                len -= 1;
                if len == 0 {
                    continue;
                }
            }
            if let Some(id) = item.image {
                let Some(texture) = self.image_texture(ui, id) else { continue };
                unsafe { encoder.setFragmentTexture_atIndex(Some(&texture), 1) };
            }
            let uniforms = Uniforms {
                a: [tw as f32, th as f32, item.offset.x, item.offset.y],
                b: [scale, mask_size, mask_size, item.zoom],
                c: [colour_size, colour_size, item.opacity, 0.],
            };
            unsafe {
                encoder.setVertexBuffer_offset_atIndex(Some(&buffer), start as usize * stride, 0);
                encoder.setVertexBytes_length_atIndex(
                    NonNull::from(&uniforms).cast(),
                    std::mem::size_of::<Uniforms>(),
                    1,
                );
                encoder.setScissorRect(MTLScissorRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 });
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                    len as usize,
                );
            }
        }
        encoder.endEncoding();
        Some(commands)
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
    use organza::text::FakeText;
    use organza::{Slot, Ui, div, rgb, size};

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
