//! Metal: one pipeline, per-layer instance buffers that are uploaded only
//! when a layer's version changes, one instanced draw per plan item.

use std::ptr::NonNull;

use dispatch2::DispatchSemaphore;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice,
    MTLDrawable, MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions,
    MTLScissorRect, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use rustc_hash::FxHashMap;
use weft::{ImageId, Instance, Ui};

use crate::atlas::{self, ColorAtlas};

pub const FRAMES_IN_FLIGHT: usize = 3;
pub const ATLAS_SIZE: usize = 2048;

pub type Device = ProtocolObject<dyn MTLDevice>;
type Buffer = ProtocolObject<dyn MTLBuffer>;
pub type Texture = ProtocolObject<dyn MTLTexture>;

struct GpuLayer {
    buffer: Retained<Buffer>,
    capacity: usize,
    version: u64,
}

pub struct Renderer {
    device: Retained<Device>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    /// Mask glyphs, icons: one byte a pixel.
    pub atlas: Retained<Texture>,
    /// Emoji, drawn in their own colours. Made by the first emoji.
    pub colour: ColorAtlas,
    /// One texture per image in use. Images never change, so each is written once.
    images: FxHashMap<ImageId, Retained<Texture>>,
    layers: Vec<[Option<GpuLayer>; FRAMES_IN_FLIGHT]>,
    semaphore: dispatch2::DispatchRetained<DispatchSemaphore>,
    frame: usize,
    pub clear: [f64; 4],
    pub uploaded_bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Uniforms {
    a: [f32; 4],
    b: [f32; 4],
}

impl Renderer {
    pub fn new() -> Renderer {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().expect("no Metal device");
        let queue = device.newCommandQueue().expect("command queue");
        let source = NSString::from_str(include_str!("shader.metal"));
        let library = device.newLibraryWithSource_options_error(&source, None).expect("shader compiles");
        let vs = library.newFunctionWithName(&NSString::from_str("vs")).expect("vs");
        let fs = library.newFunctionWithName(&NSString::from_str("fs")).expect("fs");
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
        let pipeline = device.newRenderPipelineStateWithDescriptor_error(&desc).expect("pipeline");
        let atlas = atlas::texture(&device, MTLPixelFormat::R8Unorm, ATLAS_SIZE).expect("atlas texture");
        let colour = ColorAtlas::new(device.clone());
        Renderer {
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
            uploaded_bytes: 0,
        }
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    fn upload(&mut self, ui: &Ui, layer: u32, slot: usize) -> Option<Retained<Buffer>> {
        let (instances, version) = ui.layer_instances(layer);
        if self.layers.len() <= layer as usize {
            self.layers.resize_with(layer as usize + 1, Default::default);
        }
        let entry = &mut self.layers[layer as usize][slot];
        if let Some(gpu) = entry
            && gpu.version == version {
                return Some(gpu.buffer.clone());
            }
        let bytes = std::mem::size_of_val(instances).max(64);
        if entry.as_ref().is_none_or(|g| g.capacity < bytes) {
            let capacity = bytes.next_power_of_two();
            let buffer = self
                .device
                .newBufferWithLength_options(capacity, MTLResourceOptions::StorageModeShared)?;
            *entry = Some(GpuLayer { buffer, capacity, version: 0 });
        }
        let gpu = entry.as_mut().unwrap();
        let len = std::mem::size_of_val(instances);
        if len > 0 {
            // SAFETY: the buffer holds at least `len` bytes, and the frame that
            // last read this slot finished: the semaphore was waited on.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    instances.as_ptr().cast::<u8>(),
                    gpu.buffer.contents().as_ptr().cast::<u8>(),
                    len,
                );
            }
        }
        self.uploaded_bytes += len;
        gpu.version = version;
        Some(gpu.buffer.clone())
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
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::RGBA8Unorm, width, height, false)
        };
        desc.setUsage(MTLTextureUsage::ShaderRead);
        let texture = self.device.newTextureWithDescriptor(&desc)?;
        let region = objc2_metal::MTLRegion {
            origin: objc2_metal::MTLOrigin { x: 0, y: 0, z: 0 },
            size: objc2_metal::MTLSize { width, height, depth: 1 },
        };
        unsafe {
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region,
                0,
                NonNull::new(image.pixels.as_ptr() as *mut _).unwrap(),
                width * 4,
            );
        }
        self.images.insert(id, texture.clone());
        Some(texture)
    }

    fn next_slot(&mut self) -> usize {
        let slot = self.frame % FRAMES_IN_FLIGHT;
        self.frame += 1;
        slot
    }

    /// Draws the plan `ui.prepare()` returned into the layer's next drawable.
    pub fn draw(&mut self, ui: &Ui, layer: &CAMetalLayer) {
        self.semaphore.wait(dispatch2::DispatchTime::FOREVER);
        let Some(drawable) = layer.nextDrawable() else {
            self.semaphore.signal();
            return;
        };
        let slot = self.next_slot();
        let Some(commands) = self.encode(ui, &drawable.texture(), slot) else {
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
        let slot = self.next_slot();
        if let Some(commands) = self.encode(ui, &target, slot) {
            commands.commit();
            commands.waitUntilCompleted();
        }
        self.semaphore.signal();

        let mut bytes = vec![0u8; width * height * 4];
        let region = objc2_metal::MTLRegion {
            origin: objc2_metal::MTLOrigin { x: 0, y: 0, z: 0 },
            size: objc2_metal::MTLSize { width, height, depth: 1 },
        };
        if let Some(pointer) = NonNull::new(bytes.as_mut_ptr().cast()) {
            unsafe { target.getBytes_bytesPerRow_fromRegion_mipmapLevel(pointer, width * 4, region, 0) };
        }
        bytes
    }

    /// Records the plan into a command buffer that draws into `target`, and
    /// returns it uncommitted. `None` when Metal gives no buffer or encoder.
    fn encode(&mut self, ui: &Ui, target: &Texture, slot: usize) -> Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        let scale = ui.scale();
        let (tw, th) = (target.width(), target.height());

        let pass = MTLRenderPassDescriptor::new();
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(target));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setStoreAction(MTLStoreAction::Store);
        let [r, g, b, a] = self.clear;
        color.setClearColor(MTLClearColor { red: r, green: g, blue: b, alpha: a });

        // Textures of images that were removed are no longer drawn: drop them.
        self.images.retain(|id, _| ui.image(*id).is_some());
        let commands = self.queue.commandBuffer()?;
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass)?;
        encoder.setRenderPipelineState(&self.pipeline);
        unsafe {
            encoder.setFragmentTexture_atIndex(Some(&self.atlas), 0);
            encoder.setFragmentTexture_atIndex(Some(&self.atlas), 1);
        }
        if let Some(colour) = self.colour.get() {
            unsafe { encoder.setFragmentTexture_atIndex(Some(colour), 2) };
        }

        let mut bound: Option<(u32, Retained<Buffer>)> = None;
        let stride = std::mem::size_of::<Instance>();
        for item in ui.plan() {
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
                    let Some(buf) = self.upload(ui, item.layer, slot) else { continue };
                    bound = Some((item.layer, buf.clone()));
                    buf
                }
            };
            let count = ui.layer_instances(item.layer).0.len() as u32;
            let Some((start, len)) = clamp_range(item.start, item.len, count) else { continue };
            if let Some(id) = item.image {
                let Some(texture) = self.image_texture(ui, id) else { continue };
                unsafe { encoder.setFragmentTexture_atIndex(Some(&texture), 1) };
            }
            let uniforms = Uniforms {
                a: [tw as f32, th as f32, item.offset.x, item.offset.y],
                b: [scale, ATLAS_SIZE as f32, ATLAS_SIZE as f32, item.zoom],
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

    /// Writes `bytes`, `h` rows packed tightly, into the atlas region at
    /// (x, y) that is `w` pixels wide. The region is new, so no frame in
    /// flight reads it.
    pub fn write_atlas(atlas: &Texture, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        let region = objc2_metal::MTLRegion {
            origin: objc2_metal::MTLOrigin { x, y, z: 0 },
            size: objc2_metal::MTLSize { width: w, height: h, depth: 1 },
        };
        unsafe {
            atlas.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region,
                0,
                NonNull::new(bytes.as_ptr() as *mut _).unwrap(),
                bytes.len() / h,
            );
        }
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

/// A draw call's range of instances, cut to the `count` the layer holds.
/// `None` when no instance is left to draw.
fn clamp_range(start: u32, len: u32, count: u32) -> Option<(u32, u32)> {
    let len = len.min(count.saturating_sub(start));
    (len > 0).then_some((start, len))
}

#[cfg(test)]
mod tests {
    use weft::{Size, Ui, div};

    use super::{Renderer, clamp_range};
    use crate::coretext::CoreText;

    #[test]
    fn capture_of_an_empty_size_is_empty() {
        let mut renderer = Renderer::new();
        let mut ui = Ui::new(Box::new(CoreText::new(&renderer)), Size { w: 10., h: 10. }, 1., div());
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
}
