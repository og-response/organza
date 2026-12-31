//! Metal. Its objects follow protocols, so a type here stands for any object of
//! the protocol, whatever class the GPU's driver gives it.

use std::ffi::c_void;
use std::ptr::null;

use super::block::Block;
use super::foundation::{NSError, NSObject, NSString};
use super::geometry::{MTLClearColor, MTLOrigin, MTLRegion, MTLScissorRect, MTLSize, bits, constants};
use super::message::Argument;
use super::messages;
use super::rc::Retained;
use super::runtime::{Object, object_types};

#[link(name = "Metal", kind = "framework")]
unsafe extern "C-unwind" {
    fn MTLCreateSystemDefaultDevice() -> *const MTLDevice;
}

constants! {
    /// The numbers of Metal's headers.
    const METAL_CONSTANTS;

    /// How a pixel is stored.
    MTLPixelFormat(usize = "Q") "MTLPixelFormat" {
        Invalid = 0, R8Unorm = 10, RGBA8Unorm = 70, BGRA8Unorm = 80, Depth16Unorm = 250,
    }
    /// Where a resource lives and how the processor caches it.
    MTLResourceOptions(usize = "Q") "MTLResource" { StorageModeShared = 0 }
    /// Which side may touch a texture.
    MTLStorageMode(usize = "Q") "MTLStorageMode" { Shared = 0, Private = 2, Memoryless = 3 }
    /// What a texture is used for, as a set of bits.
    MTLTextureUsage(usize = "Q") "MTLTextureUsage" { ShaderRead = 1, RenderTarget = 4 }
    /// What a colour is multiplied with before it is added.
    MTLBlendFactor(usize = "Q") "MTLBlendFactor" { One = 1, OneMinusSourceAlpha = 5 }
    /// The type of a constant in a shader.
    MTLDataType(usize = "Q") "MTLDataType" { UInt = 33 }
    /// When a depth passes the test.
    MTLCompareFunction(usize = "Q") "MTLCompareFunction" { Greater = 4 }
    /// What a target holds when a pass begins.
    MTLLoadAction(usize = "Q") "MTLLoadAction" { DontCare = 0, Load = 1, Clear = 2 }
    /// Whether a target is kept when a pass ends.
    MTLStoreAction(usize = "Q") "MTLStoreAction" { DontCare = 0, Store = 1 }
    /// The shape that the vertices of a draw call make.
    MTLPrimitiveType(usize = "Q") "MTLPrimitiveType" { TriangleStrip = 4 }
    /// A set of features that a device has or lacks.
    MTLGPUFamily(isize = "q") "MTLGPUFamily" { Apple1 = 1001 }
}

bits!(MTLTextureUsage);

object_types! {
    /// A GPU: any object that follows Metal's protocol.
    ///
    /// Its pointer goes to other code through [`Retained::as_ptr`], or as a
    /// reference cast to a pointer, and comes in through [`Retained::from_borrowed`].
    protocol MTLDevice: Object;
    /// The line in which command buffers wait for the GPU.
    protocol MTLCommandQueue: Object;
    /// Work for the GPU, done as a whole.
    protocol MTLCommandBuffer: Object;
    /// Records one pass of draw calls.
    protocol MTLRenderCommandEncoder: Object;
    /// Records copies from one resource to another.
    protocol MTLBlitCommandEncoder: Object;
    /// Compiled shaders.
    protocol MTLLibrary: Object;
    /// One shader function.
    protocol MTLFunction: Object;
    /// A pair of shaders and all that is set for them.
    protocol MTLRenderPipelineState: Object;
    /// A depth test.
    protocol MTLDepthStencilState: Object;
    /// Bytes that the GPU reads.
    protocol MTLBuffer: Object;
    /// Pixels that the GPU reads or draws.
    protocol MTLTexture: Object;
    /// Something that can be shown.
    protocol MTLDrawable: Object;
}

object_types! {
    /// The settings of a [`MTLLibrary`]'s compilation.
    class MTLCompileOptions: NSObject = "OBJC_CLASS_$_MTLCompileOptions";
    /// The values of the constants that a shader is specialized with.
    class MTLFunctionConstantValues: NSObject = "OBJC_CLASS_$_MTLFunctionConstantValues";
    /// What a [`MTLRenderPipelineState`] is made from.
    class MTLRenderPipelineDescriptor: NSObject = "OBJC_CLASS_$_MTLRenderPipelineDescriptor";
    /// The colour targets of a pipeline.
    class MTLRenderPipelineColorAttachmentDescriptorArray: NSObject
        = "OBJC_CLASS_$_MTLRenderPipelineColorAttachmentDescriptorArray";
    /// One colour target of a pipeline.
    class MTLRenderPipelineColorAttachmentDescriptor: NSObject
        = "OBJC_CLASS_$_MTLRenderPipelineColorAttachmentDescriptor";
    /// What a [`MTLDepthStencilState`] is made from.
    class MTLDepthStencilDescriptor: NSObject = "OBJC_CLASS_$_MTLDepthStencilDescriptor";
    /// What a [`MTLTexture`] is made from.
    class MTLTextureDescriptor: NSObject = "OBJC_CLASS_$_MTLTextureDescriptor";
    /// The targets of a pass.
    class MTLRenderPassDescriptor: NSObject = "OBJC_CLASS_$_MTLRenderPassDescriptor";
    /// The colour targets of a pass.
    class MTLRenderPassColorAttachmentDescriptorArray: NSObject
        = "OBJC_CLASS_$_MTLRenderPassColorAttachmentDescriptorArray";
    /// What all targets of a pass have.
    class MTLRenderPassAttachmentDescriptor: NSObject = "OBJC_CLASS_$_MTLRenderPassAttachmentDescriptor";
    /// One colour target of a pass.
    class MTLRenderPassColorAttachmentDescriptor: MTLRenderPassAttachmentDescriptor
        = "OBJC_CLASS_$_MTLRenderPassColorAttachmentDescriptor";
    /// The depth target of a pass.
    class MTLRenderPassDepthAttachmentDescriptor: MTLRenderPassAttachmentDescriptor
        = "OBJC_CLASS_$_MTLRenderPassDepthAttachmentDescriptor";
}

/// Where a method writes why it failed: nil until it does, and then an error
/// that the method does not give away.
pub struct ErrorSlot(*const Object);

// SAFETY: the slot is one pointer to an object, and lives for the call.
unsafe impl Argument for &mut ErrorSlot {
    type Raw = *const *const Object;
    fn raw(self) -> *const *const Object {
        &raw mut self.0
    }
}

/// Runs a method that answers nil when it fails and then says why in the slot.
fn or_error<T>(send: impl FnOnce(&mut ErrorSlot) -> Option<T>) -> Result<T, Retained<NSError>> {
    let mut slot = ErrorSlot(null());
    send(&mut slot).ok_or_else(|| {
        // SAFETY: the slot holds nil or an error, which is live until the pool is drained.
        let error = unsafe { Retained::from_borrowed(slot.0.cast::<NSError>()) };
        error.expect("a method that fails says why")
    })
}

messages! {
    const METAL;

    impl MTLDevice {
        /// A queue for this device.
        call new_command_queue() -> Option<Retained<MTLCommandQueue>> = "newCommandQueue";
        /// `None` when the source does not compile. See [`MTLDevice::compile`].
        call new_library(source: &NSString, options: Option<&MTLCompileOptions>, error: &mut ErrorSlot)
            -> Option<Retained<MTLLibrary>> = "newLibraryWithSource:options:error:";
        /// `None` when the device cannot run it. See [`MTLDevice::pipeline`].
        call new_pipeline(descriptor: &MTLRenderPipelineDescriptor, error: &mut ErrorSlot)
            -> Option<Retained<MTLRenderPipelineState>> = "newRenderPipelineStateWithDescriptor:error:";
        /// A depth test.
        call new_depth_state(descriptor: &MTLDepthStencilDescriptor) -> Option<Retained<MTLDepthStencilState>>
            = "newDepthStencilStateWithDescriptor:";
        /// A buffer of `length` bytes, set to 0.
        call new_buffer(length: usize, options: MTLResourceOptions) -> Option<Retained<MTLBuffer>>
            = "newBufferWithLength:options:";
        /// A texture.
        call new_texture(descriptor: &MTLTextureDescriptor) -> Option<Retained<MTLTexture>>
            = "newTextureWithDescriptor:";
        /// Whether the device has every feature of `family`.
        call supports_family(family: MTLGPUFamily) -> bool = "supportsFamily:";
    }

    impl MTLLibrary {
        /// The function `name`.
        call function(name: &NSString) -> Option<Retained<MTLFunction>> = "newFunctionWithName:";
        /// `None` when there is no such function. See [`MTLLibrary::specialized`].
        call new_specialized(name: &NSString, values: &MTLFunctionConstantValues, error: &mut ErrorSlot)
            -> Option<Retained<MTLFunction>> = "newFunctionWithName:constantValues:error:";
    }

    impl MTLFunctionConstantValues {
        /// No values yet.
        init new() -> Retained<MTLFunctionConstantValues> = "init";
        /// The value of the constant `index`.
        ///
        /// # Safety
        ///
        /// `value` points to a value of type `kind`.
        unsafe_call set_value(value: *const c_void, kind: MTLDataType, index: usize) = "setConstantValue:type:atIndex:";
    }

    impl MTLRenderPipelineDescriptor {
        /// A descriptor with nothing set.
        init new() -> Retained<MTLRenderPipelineDescriptor> = "init";
        call set_vertex_function(function: Option<&MTLFunction>) = "setVertexFunction:";
        call set_fragment_function(function: Option<&MTLFunction>) = "setFragmentFunction:";
        call set_depth_format(format: MTLPixelFormat) = "setDepthAttachmentPixelFormat:";
        call color_attachments() -> Retained<MTLRenderPipelineColorAttachmentDescriptorArray> = "colorAttachments";
    }

    impl MTLRenderPipelineColorAttachmentDescriptorArray {
        /// The target `index`. An index past the last is an exception.
        call at(index: usize) -> Retained<MTLRenderPipelineColorAttachmentDescriptor> = "objectAtIndexedSubscript:";
    }

    impl MTLRenderPipelineColorAttachmentDescriptor {
        call set_pixel_format(format: MTLPixelFormat) = "setPixelFormat:";
        call set_blending(on: bool) = "setBlendingEnabled:";
        call set_source_rgb_factor(factor: MTLBlendFactor) = "setSourceRGBBlendFactor:";
        call set_source_alpha_factor(factor: MTLBlendFactor) = "setSourceAlphaBlendFactor:";
        call set_destination_rgb_factor(factor: MTLBlendFactor) = "setDestinationRGBBlendFactor:";
        call set_destination_alpha_factor(factor: MTLBlendFactor) = "setDestinationAlphaBlendFactor:";
    }

    impl MTLDepthStencilDescriptor {
        /// A test that lets everything through and writes nothing.
        init new() -> Retained<MTLDepthStencilDescriptor> = "init";
        call set_compare(function: MTLCompareFunction) = "setDepthCompareFunction:";
        call set_write(on: bool) = "setDepthWriteEnabled:";
    }

    impl MTLTextureDescriptor {
        /// A flat texture of `width` by `height` pixels.
        class_call flat(format: MTLPixelFormat, width: usize, height: usize, mipmapped: bool)
            -> Retained<MTLTextureDescriptor> = "texture2DDescriptorWithPixelFormat:width:height:mipmapped:";
        call set_usage(usage: MTLTextureUsage) = "setUsage:";
        call set_storage_mode(mode: MTLStorageMode) = "setStorageMode:";
    }

    impl MTLRenderPassDescriptor {
        /// A pass with no targets.
        init new() -> Retained<MTLRenderPassDescriptor> = "init";
        call color_attachments() -> Retained<MTLRenderPassColorAttachmentDescriptorArray> = "colorAttachments";
        call depth_attachment() -> Retained<MTLRenderPassDepthAttachmentDescriptor> = "depthAttachment";
    }

    impl MTLRenderPassColorAttachmentDescriptorArray {
        /// The target `index`. An index past the last is an exception.
        call at(index: usize) -> Retained<MTLRenderPassColorAttachmentDescriptor> = "objectAtIndexedSubscript:";
    }

    impl MTLRenderPassAttachmentDescriptor {
        call set_texture(texture: Option<&MTLTexture>) = "setTexture:";
        call set_load_action(action: MTLLoadAction) = "setLoadAction:";
        call set_store_action(action: MTLStoreAction) = "setStoreAction:";
    }

    impl MTLRenderPassColorAttachmentDescriptor {
        call set_clear_color(color: MTLClearColor) = "setClearColor:";
    }

    impl MTLRenderPassDepthAttachmentDescriptor {
        call set_clear_depth(depth: f64) = "setClearDepth:";
    }

    impl MTLCommandQueue {
        /// A new command buffer. This waits while too many are in use.
        call command_buffer() -> Option<Retained<MTLCommandBuffer>> = "commandBuffer";
    }

    impl MTLCommandBuffer {
        /// Starts a pass that draws into the targets of `pass`.
        call render_encoder(pass: &MTLRenderPassDescriptor) -> Option<Retained<MTLRenderCommandEncoder>>
            = "renderCommandEncoderWithDescriptor:";
        /// Starts copies between textures.
        call blit_encoder() -> Option<Retained<MTLBlitCommandEncoder>> = "blitCommandEncoder";
        /// Runs `handler` with this buffer once the GPU is done with it, on a
        /// thread of Metal's.
        call on_completed(handler: &Block<*const Object>) = "addCompletedHandler:";
        /// Shows `drawable` once the GPU has drawn it.
        call present(drawable: &MTLDrawable) = "presentDrawable:";
        /// Sends the buffer to the GPU. Nothing is recorded after.
        call commit() = "commit";
        /// Waits until the GPU is done with the buffer.
        call wait_until_completed() = "waitUntilCompleted";
        /// When the GPU began, in seconds.
        call gpu_start() -> f64 = "GPUStartTime";
        /// When the GPU was done, in seconds.
        call gpu_end() -> f64 = "GPUEndTime";
    }

    impl MTLRenderCommandEncoder {
        call set_pipeline(pipeline: &MTLRenderPipelineState) = "setRenderPipelineState:";
        call set_depth_state(state: Option<&MTLDepthStencilState>) = "setDepthStencilState:";
        /// The pixels that may be drawn.
        ///
        /// # Safety
        ///
        /// The rectangle is inside the targets.
        unsafe_call set_scissor(rect: MTLScissorRect) = "setScissorRect:";
        /// The buffer that the vertex shader finds at `index`, from the byte `offset` on.
        ///
        /// # Safety
        ///
        /// The shader reads only what is inside the buffer, and nothing writes there
        /// until the GPU is done.
        unsafe_call set_vertex_buffer(buffer: Option<&MTLBuffer>, offset: usize, index: usize)
            = "setVertexBuffer:offset:atIndex:";
        /// Copies `length` bytes for the vertex shader to find at `index`.
        ///
        /// # Safety
        ///
        /// `bytes` points to `length` bytes, which are what the shader reads there.
        unsafe_call set_vertex_bytes(bytes: *const c_void, length: usize, index: usize)
            = "setVertexBytes:length:atIndex:";
        /// Copies `length` bytes for the fragment shader to find at `index`.
        ///
        /// # Safety
        ///
        /// As for [`MTLRenderCommandEncoder::set_vertex_bytes`].
        unsafe_call set_fragment_bytes(bytes: *const c_void, length: usize, index: usize)
            = "setFragmentBytes:length:atIndex:";
        /// The texture that the fragment shader finds at `index`.
        ///
        /// # Safety
        ///
        /// The shader reads a texture of this kind there.
        unsafe_call set_fragment_texture(texture: Option<&MTLTexture>, index: usize) = "setFragmentTexture:atIndex:";
        /// Draws `instances` copies of `count` vertices.
        ///
        /// # Safety
        ///
        /// The shaders find all that they read, for each vertex and each instance.
        unsafe_call draw(shape: MTLPrimitiveType, start: usize, count: usize, instances: usize)
            = "drawPrimitives:vertexStart:vertexCount:instanceCount:";
        /// Ends the pass.
        call end() = "endEncoding";
    }

    impl MTLBlitCommandEncoder {
        /// Copies `size` pixels at `from_place` of a layer and a level of `from` to `to_place` in those of `to`.
        ///
        /// # Safety
        ///
        /// Both textures have the layers, the levels and the pixels, and one format.
        #[allow(clippy::too_many_arguments, reason = "as many as the system's own")]
        unsafe_call copy(from: &MTLTexture, from_layer: usize, from_level: usize, from_place: MTLOrigin, size: MTLSize,
            to: &MTLTexture, to_layer: usize, to_level: usize, to_place: MTLOrigin)
            = "copyFromTexture:sourceSlice:sourceLevel:sourceOrigin:sourceSize:toTexture:destinationSlice:destinationLevel:destinationOrigin:";
        /// Ends the copies.
        call end() = "endEncoding";
    }

    impl MTLBuffer {
        /// The bytes of the buffer, for the processor. They live as long as the buffer.
        call contents() -> *mut c_void = "contents";
    }

    impl MTLTexture {
        call width() -> usize = "width";
        call height() -> usize = "height";
        /// Copies a region out, rows `bytes_per_row` bytes apart.
        ///
        /// # Safety
        ///
        /// `bytes` has room for every row, and the region is inside the texture,
        /// which the processor can read.
        unsafe_call read(bytes: *mut c_void, bytes_per_row: usize, region: MTLRegion, level: usize)
            = "getBytes:bytesPerRow:fromRegion:mipmapLevel:";
        /// Copies a region in, rows `bytes_per_row` bytes apart.
        ///
        /// # Safety
        ///
        /// `bytes` holds every row, the region is inside the texture, which the
        /// processor can write, and no work of the GPU reads it now.
        unsafe_call write(region: MTLRegion, level: usize, bytes: *const c_void, bytes_per_row: usize)
            = "replaceRegion:mipmapLevel:withBytes:bytesPerRow:";
    }
}

impl MTLDevice {
    /// The Mac's GPU, if Metal can use it.
    pub fn system_default() -> Option<Retained<MTLDevice>> {
        // SAFETY: the function takes nothing, and gives its answer to the caller, as its name says.
        unsafe { Retained::from_owned(MTLCreateSystemDefaultDevice()) }
    }

    /// The shaders of `source`, or why it does not compile.
    pub fn compile(&self, source: &NSString) -> Result<Retained<MTLLibrary>, Retained<NSError>> {
        or_error(|error| self.new_library(source, None, error))
    }

    /// A pipeline, or why the device cannot run it.
    pub fn pipeline(
        &self,
        descriptor: &MTLRenderPipelineDescriptor,
    ) -> Result<Retained<MTLRenderPipelineState>, Retained<NSError>> {
        or_error(|error| self.new_pipeline(descriptor, error))
    }
}

impl MTLLibrary {
    /// The function `name` with its constants set to `values`, or why there is none.
    pub fn specialized(
        &self,
        name: &NSString,
        values: &MTLFunctionConstantValues,
    ) -> Result<Retained<MTLFunction>, Retained<NSError>> {
        or_error(|error| self.new_specialized(name, values, error))
    }
}
