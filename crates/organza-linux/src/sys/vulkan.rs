//! The part of Vulkan 1.0 that the renderer uses, as the headers of Vulkan
//! declare it, with the surfaces of windows and the swap chains of `VK_KHR_swapchain`.
//!
//! The library is loaded when the first renderer is made. It gives one function,
//! which finds all others: those of an instance and, without a way through the
//! loader, those of a device.

use std::ffi::{CStr, c_char, c_void};
use std::fmt;

use super::library::{Library, table};

/// What a call answers. Below zero it is an error.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer(pub i32);

impl Answer {
    pub const SUCCESS: Answer = Answer(0);
    /// Nothing is there yet, or not before the time was over.
    pub const NOT_READY: Answer = Answer(1);
    pub const TIMEOUT: Answer = Answer(2);
    pub const DEVICE_LOST: Answer = Answer(-4);
    /// The pictures of a window still fit it, but others would fit better.
    pub const SUBOPTIMAL: Answer = Answer(1_000_001_003);
    /// They do not fit it any more.
    pub const OUT_OF_DATE: Answer = Answer(-1_000_001_004);
    pub const SURFACE_LOST: Answer = Answer(-1_000_000_000);

    /// The answer as a result that names the function which gave it.
    pub fn ok(self, function: &'static str) -> Result<Answer, Failed> {
        if self.0 < 0 { Err(Failed { function, answer: self }) } else { Ok(self) }
    }
}

/// A call that failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Failed {
    pub function: &'static str,
    pub answer: Answer,
}

impl Failed {
    /// Whether the GPU or its memory is the reason, and not what it was given.
    pub fn is_of_the_gpu(&self) -> bool {
        matches!(self.answer.0, -4..=-1)
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known = match self.answer.0 {
            -1 => "no memory is left",
            -2 => "the GPU has no memory left",
            -3 => "the driver could not start",
            -4 => "the GPU was lost",
            -7 => "an extension is missing",
            -9 => "the driver is too old",
            _ => "it failed",
        };
        write!(f, "{}: {known} ({})", self.function, self.answer.0)
    }
}

impl From<Failed> for std::io::Error {
    fn from(failed: Failed) -> std::io::Error {
        std::io::Error::other(failed.to_string())
    }
}

/// Objects that Vulkan names by a pointer or a number. Zero is none.
macro_rules! handles {
    ($($name:ident: $raw:ty),* $(,)?) => {
        $(#[repr(transparent)]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name(pub $raw);)*
    };
}

handles! {
    Instance: usize, PhysicalDevice: usize, Device: usize, Queue: usize, CommandBuffer: usize,
    DeviceMemory: u64, Buffer: u64, Image: u64, ImageView: u64, Sampler: u64, Fence: u64, Semaphore: u64,
    ShaderModule: u64, Pipeline: u64, PipelineCache: u64, PipelineLayout: u64, RenderPass: u64, Framebuffer: u64,
    DescriptorSetLayout: u64, DescriptorPool: u64, DescriptorSet: u64, CommandPool: u64, BufferView: u64,
    Surface: u64, Swapchain: u64,
}

/// Structs of the headers. A field without a value here is zero, which Vulkan reads as none.
macro_rules! structs {
    ($($(#[$about:meta])* $name:ident { $($field:ident: $type:ty),* $(,)? })*) => {
        $($(#[$about])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug)]
        pub struct $name { $(pub $field: $type),* }

        impl Default for $name {
            fn default() -> $name {
                // SAFETY: the fields are numbers, pointers and arrays of them, for all of which zero is a value.
                unsafe { std::mem::zeroed() }
            }
        })*
    };
}

/// What most structs start with: which struct it is, and another one that adds to it.
pub type Next = *const c_void;

structs! {
    ApplicationInfo { kind: u32, next: Next, name: *const c_char, version: u32, engine: *const c_char, engine_version: u32, api: u32 }
    InstanceInfo {
        kind: u32, next: Next, flags: u32, app: *const ApplicationInfo, layer_count: u32, layers: *const *const c_char,
        extension_count: u32, extensions: *const *const c_char,
    }
    QueueInfo { kind: u32, next: Next, flags: u32, family: u32, count: u32, priorities: *const f32 }
    DeviceInfo {
        kind: u32, next: Next, flags: u32, queue_count: u32, queues: *const QueueInfo, layer_count: u32,
        layers: *const *const c_char, extension_count: u32, extensions: *const *const c_char, features: *const c_void,
    }
    QueueFamily { flags: u32, count: u32, timestamp_bits: u32, granularity: Extent3 }
    MemoryType { flags: u32, heap: u32 }
    MemoryHeap { size: u64, flags: u32 }
    MemoryProperties { type_count: u32, types: [MemoryType; 32], heap_count: u32, heaps: [MemoryHeap; 16] }
    MemoryRequirements { size: u64, alignment: u64, types: u32 }
    MemoryInfo { kind: u32, next: Next, size: u64, type_index: u32 }
    BufferInfo {
        kind: u32, next: Next, flags: u32, size: u64, usage: u32, sharing: u32, family_count: u32, families: *const u32,
    }
    ImageInfo {
        kind: u32, next: Next, flags: u32, dimensions: u32, format: u32, extent: Extent3, mips: u32, layers: u32,
        samples: u32, tiling: u32, usage: u32, sharing: u32, family_count: u32, families: *const u32, layout: u32,
    }
    /// The colours, mips and layers of an image that a call is about.
    SubresourceRange { aspect: u32, mip: u32, mips: u32, layer: u32, layers: u32 }
    SubresourceLayers { aspect: u32, mip: u32, layer: u32, layers: u32 }
    ImageViewInfo {
        kind: u32, next: Next, flags: u32, image: Image, dimensions: u32, format: u32, swizzle: [u32; 4],
        range: SubresourceRange,
    }
    SamplerInfo {
        kind: u32, next: Next, flags: u32, mag: u32, min: u32, mip: u32, address: [u32; 3], lod_bias: f32,
        anisotropy: u32, max_anisotropy: f32, compare: u32, compare_op: u32, min_lod: f32, max_lod: f32,
        border: u32, unnormalized: u32,
    }
    FenceInfo { kind: u32, next: Next, flags: u32 }
    ShaderInfo { kind: u32, next: Next, flags: u32, bytes: usize, code: *const u32 }
    StageInfo {
        kind: u32, next: Next, flags: u32, stage: u32, module: ShaderModule, entry: *const c_char, constants: *const c_void,
    }
    VertexBinding { binding: u32, stride: u32, rate: u32 }
    VertexAttribute { location: u32, binding: u32, format: u32, offset: u32 }
    VertexInputInfo {
        kind: u32, next: Next, flags: u32, binding_count: u32, bindings: *const VertexBinding, attribute_count: u32,
        attributes: *const VertexAttribute,
    }
    AssemblyInfo { kind: u32, next: Next, flags: u32, topology: u32, restart: u32 }
    ViewportInfo {
        kind: u32, next: Next, flags: u32, viewport_count: u32, viewports: *const Viewport, scissor_count: u32,
        scissors: *const Rect,
    }
    RasterInfo {
        kind: u32, next: Next, flags: u32, depth_clamp: u32, discard: u32, polygon: u32, cull: u32, front: u32,
        depth_bias: u32, bias: [f32; 3], line_width: f32,
    }
    SamplesInfo {
        kind: u32, next: Next, flags: u32, samples: u32, shading: u32, least: f32, mask: *const u32,
        alpha_to_coverage: u32, alpha_to_one: u32,
    }
    BlendTarget {
        enable: u32, source: u32, target: u32, op: u32, source_alpha: u32, target_alpha: u32, op_alpha: u32, write: u32,
    }
    BlendInfo {
        kind: u32, next: Next, flags: u32, logic: u32, logic_op: u32, count: u32, targets: *const BlendTarget,
        constants: [f32; 4],
    }
    DynamicInfo { kind: u32, next: Next, flags: u32, count: u32, states: *const u32 }
    PipelineInfo {
        kind: u32, next: Next, flags: u32, stage_count: u32, stages: *const StageInfo, input: *const VertexInputInfo,
        assembly: *const AssemblyInfo, tessellation: *const c_void, viewport: *const ViewportInfo,
        raster: *const RasterInfo, samples: *const SamplesInfo, depth: *const c_void, blend: *const BlendInfo,
        dynamic: *const DynamicInfo, layout: PipelineLayout, pass: RenderPass, subpass: u32, base: Pipeline,
        base_index: i32,
    }
    PushRange { stages: u32, offset: u32, size: u32 }
    PipelineLayoutInfo {
        kind: u32, next: Next, flags: u32, set_count: u32, sets: *const DescriptorSetLayout, push_count: u32,
        push: *const PushRange,
    }
    LayoutBinding { binding: u32, holds: u32, count: u32, stages: u32, samplers: *const Sampler }
    SetLayoutInfo { kind: u32, next: Next, flags: u32, count: u32, bindings: *const LayoutBinding }
    PoolSize { holds: u32, count: u32 }
    DescriptorPoolInfo { kind: u32, next: Next, flags: u32, sets: u32, size_count: u32, sizes: *const PoolSize }
    SetInfo { kind: u32, next: Next, pool: DescriptorPool, count: u32, layouts: *const DescriptorSetLayout }
    ImageDescriptor { sampler: Sampler, view: ImageView, layout: u32 }
    WriteSet {
        kind: u32, next: Next, set: DescriptorSet, binding: u32, element: u32, count: u32, holds: u32,
        images: *const ImageDescriptor, buffers: *const c_void, texel_views: *const BufferView,
    }
    Attachment {
        flags: u32, format: u32, samples: u32, load: u32, store: u32, stencil_load: u32, stencil_store: u32,
        before: u32, after: u32,
    }
    AttachmentReference { index: u32, layout: u32 }
    Subpass {
        flags: u32, bind_point: u32, input_count: u32, inputs: *const AttachmentReference, colour_count: u32,
        colours: *const AttachmentReference, resolves: *const AttachmentReference, depth: *const AttachmentReference,
        kept_count: u32, kept: *const u32,
    }
    Dependency {
        from: u32, to: u32, from_stages: u32, to_stages: u32, from_access: u32, to_access: u32, flags: u32,
    }
    RenderPassInfo {
        kind: u32, next: Next, flags: u32, attachment_count: u32, attachments: *const Attachment, subpass_count: u32,
        subpasses: *const Subpass, dependency_count: u32, dependencies: *const Dependency,
    }
    FramebufferInfo {
        kind: u32, next: Next, flags: u32, pass: RenderPass, count: u32, views: *const ImageView, width: u32,
        height: u32, layers: u32,
    }
    CommandPoolInfo { kind: u32, next: Next, flags: u32, family: u32 }
    CommandBufferInfo { kind: u32, next: Next, pool: CommandPool, level: u32, count: u32 }
    BeginInfo { kind: u32, next: Next, flags: u32, inherits: *const c_void }
    SubmitInfo {
        kind: u32, next: Next, wait_count: u32, waits: *const Semaphore, wait_stages: *const u32, buffer_count: u32,
        buffers: *const CommandBuffer, signal_count: u32, signals: *const Semaphore,
    }
    PassBegin {
        kind: u32, next: Next, pass: RenderPass, framebuffer: Framebuffer, area: Rect, clear_count: u32,
        clears: *const [f32; 4],
    }
    MemoryBarrier { kind: u32, next: Next, from_access: u32, to_access: u32 }
    ImageBarrier {
        kind: u32, next: Next, from_access: u32, to_access: u32, before: u32, after: u32, from_family: u32,
        to_family: u32, image: Image, range: SubresourceRange,
    }
    BufferImageCopy {
        buffer_offset: u64, row_length: u32, image_height: u32, layers: SubresourceLayers, offset: [i32; 3],
        extent: Extent3,
    }
    ImageCopy {
        from: SubresourceLayers, from_offset: [i32; 3], to: SubresourceLayers, to_offset: [i32; 3], extent: Extent3,
    }
    ClearAttachment { aspect: u32, index: u32, colour: [f32; 4] }
    ClearRect { rect: Rect, layer: u32, layers: u32 }
    SemaphoreInfo { kind: u32, next: Next, flags: u32 }
    WaylandSurfaceInfo { kind: u32, next: Next, flags: u32, display: *mut c_void, surface: *mut c_void }
    X11SurfaceInfo { kind: u32, next: Next, flags: u32, connection: *mut c_void, window: u32 }
    SurfaceCapabilities {
        least_images: u32, most_images: u32, extent: Extent2, least_extent: Extent2, most_extent: Extent2,
        most_layers: u32, transforms: u32, transform: u32, alphas: u32, usage: u32,
    }
    SurfaceFormat { format: u32, space: u32 }
    SwapchainInfo {
        kind: u32, next: Next, flags: u32, surface: Surface, images: u32, format: u32, space: u32, extent: Extent2,
        layers: u32, usage: u32, sharing: u32, family_count: u32, families: *const u32, transform: u32, alpha: u32,
        mode: u32, clipped: u32, old: Swapchain,
    }
    PresentInfo {
        kind: u32, next: Next, wait_count: u32, waits: *const Semaphore, count: u32, swapchains: *const Swapchain,
        images: *const u32, answers: *mut Answer,
    }
    Extent2 { width: u32, height: u32 }
    Extent3 { width: u32, height: u32, depth: u32 }
    Rect { x: i32, y: i32, width: u32, height: u32 }
    Viewport { x: f32, y: f32, width: f32, height: f32, near: f32, far: f32 }
}

#[cfg(target_os = "android")]
structs! {
    AndroidSurfaceInfo { kind: u32, next: Next, flags: u32, window: *mut c_void }
}

#[cfg(windows)]
structs! {
    WindowsSurfaceInfo { kind: u32, next: Next, flags: u32, module: *mut c_void, window: *mut c_void }
}

/// What a GPU says of itself. Only the start of its limits is read: the rest is kept as room.
#[repr(C)]
pub struct PhysicalDeviceProperties {
    pub api: u32,
    pub driver: u32,
    pub vendor: u32,
    pub device: u32,
    /// One of the `DEVICE_*` constants.
    pub kind: u32,
    pub name: [c_char; 256],
    pub cache_id: [u8; 16],
    /// `VkPhysicalDeviceLimits`, 504 bytes, of which the first number is the largest side of a line of texels
    /// and the second the largest side of a flat image. Its numbers of 8 bytes ask for this alignment.
    pub limits: [u64; 63],
    pub sparse: [u32; 5],
}

impl PhysicalDeviceProperties {
    /// The largest side of a flat image.
    pub fn largest_image(&self) -> u32 {
        let bytes = self.limits[0].to_ne_bytes();
        u32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
    }
}

/// The kinds of the structs that start with one.
pub mod kind {
    pub const APPLICATION: u32 = 0;
    pub const INSTANCE: u32 = 1;
    pub const QUEUE: u32 = 2;
    pub const DEVICE: u32 = 3;
    pub const SUBMIT: u32 = 4;
    pub const MEMORY: u32 = 5;
    pub const FENCE: u32 = 8;
    pub const SEMAPHORE: u32 = 9;
    pub const BUFFER: u32 = 12;
    pub const IMAGE: u32 = 14;
    pub const IMAGE_VIEW: u32 = 15;
    pub const SHADER: u32 = 16;
    pub const STAGE: u32 = 18;
    pub const VERTEX_INPUT: u32 = 19;
    pub const ASSEMBLY: u32 = 20;
    pub const VIEWPORT: u32 = 22;
    pub const RASTER: u32 = 23;
    pub const SAMPLES: u32 = 24;
    pub const BLEND: u32 = 26;
    pub const DYNAMIC: u32 = 27;
    pub const PIPELINE: u32 = 28;
    pub const PIPELINE_LAYOUT: u32 = 30;
    pub const SAMPLER: u32 = 31;
    pub const SET_LAYOUT: u32 = 32;
    pub const DESCRIPTOR_POOL: u32 = 33;
    pub const SET: u32 = 34;
    pub const WRITE_SET: u32 = 35;
    pub const FRAMEBUFFER: u32 = 37;
    pub const RENDER_PASS: u32 = 38;
    pub const COMMAND_POOL: u32 = 39;
    pub const COMMAND_BUFFER: u32 = 40;
    pub const BEGIN: u32 = 42;
    pub const PASS_BEGIN: u32 = 43;
    pub const IMAGE_BARRIER: u32 = 45;
    pub const MEMORY_BARRIER: u32 = 46;
    pub const SWAPCHAIN: u32 = 1_000_001_000;
    pub const PRESENT: u32 = 1_000_001_001;
    pub const X11_SURFACE: u32 = 1_000_005_000;
    pub const WAYLAND_SURFACE: u32 = 1_000_006_000;
    #[cfg(target_os = "android")]
    pub const ANDROID_SURFACE: u32 = 1_000_008_000;
    #[cfg(windows)]
    pub const WINDOWS_SURFACE: u32 = 1_000_009_000;
}

pub const API_1_0: u32 = 1 << 22;

/// A device whose pixels the CPU shades.
pub const DEVICE_CPU: u32 = 4;
pub const QUEUE_GRAPHICS: u32 = 1;

pub const MEMORY_DEVICE_LOCAL: u32 = 1;
pub const MEMORY_HOST_VISIBLE: u32 = 2;
pub const MEMORY_HOST_COHERENT: u32 = 4;
pub const MEMORY_HOST_CACHED: u32 = 8;
pub const WHOLE_SIZE: u64 = u64::MAX;

pub const BUFFER_TRANSFER_SRC: u32 = 1;
pub const BUFFER_TRANSFER_DST: u32 = 2;
pub const BUFFER_VERTEX: u32 = 0x80;

pub const IMAGE_TRANSFER_SRC: u32 = 1;
pub const IMAGE_TRANSFER_DST: u32 = 2;
pub const IMAGE_SAMPLED: u32 = 4;
pub const IMAGE_COLOUR_TARGET: u32 = 0x10;
pub const FLAT: u32 = 1;
pub const ONE_SAMPLE: u32 = 1;
pub const ASPECT_COLOUR: u32 = 1;

pub const FORMAT_R8_UNORM: u32 = 9;
pub const FORMAT_R8G8B8A8_UNORM: u32 = 37;
pub const FORMAT_B8G8R8A8_UNORM: u32 = 44;
pub const FORMAT_R32_UINT: u32 = 98;
pub const FORMAT_R32_SFLOAT: u32 = 100;
pub const FORMAT_R32G32B32A32_SFLOAT: u32 = 109;

pub const LAYOUT_UNDEFINED: u32 = 0;
pub const LAYOUT_COLOUR_TARGET: u32 = 2;
pub const LAYOUT_SHADER_READ: u32 = 5;
pub const LAYOUT_TRANSFER_SRC: u32 = 6;
pub const LAYOUT_TRANSFER_DST: u32 = 7;
/// What a window shows a picture in.
pub const LAYOUT_PRESENT: u32 = 1_000_001_002;

pub const ACCESS_SHADER_READ: u32 = 0x20;
pub const ACCESS_COLOUR_READ: u32 = 0x80;
pub const ACCESS_COLOUR_WRITE: u32 = 0x100;
pub const ACCESS_TRANSFER_READ: u32 = 0x800;
pub const ACCESS_TRANSFER_WRITE: u32 = 0x1000;
pub const ACCESS_HOST_READ: u32 = 0x2000;

pub const STAGE_TOP: u32 = 1;
pub const STAGE_FRAGMENT: u32 = 0x80;
pub const STAGE_COLOUR_OUTPUT: u32 = 0x400;
pub const STAGE_TRANSFER: u32 = 0x1000;
pub const STAGE_HOST: u32 = 0x4000;

pub const FILTER_LINEAR: u32 = 1;
pub const ADDRESS_CLAMP_TO_EDGE: u32 = 2;

pub const SHADER_VERTEX: u32 = 1;
pub const SHADER_FRAGMENT: u32 = 0x10;
pub const PER_INSTANCE: u32 = 1;
pub const TRIANGLE_STRIP: u32 = 4;
pub const BLEND_ONE: u32 = 1;
pub const BLEND_ONE_MINUS_SRC_ALPHA: u32 = 7;
pub const DYNAMIC_VIEWPORT: u32 = 0;
pub const DYNAMIC_SCISSOR: u32 = 1;
pub const GRAPHICS: u32 = 0;

pub const HOLDS_SAMPLER: u32 = 0;
pub const HOLDS_SAMPLED_IMAGE: u32 = 2;

pub const LOAD_KEEP: u32 = 0;
pub const LOAD_CLEAR: u32 = 1;
pub const LOAD_ANY: u32 = 2;
pub const STORE_KEEP: u32 = 0;
pub const STORE_ANY: u32 = 1;
/// The subpass that stands for what is outside of a render pass.
pub const EXTERNAL: u32 = u32::MAX;
/// The queue family that says a barrier gives nothing to another one.
pub const SAME_FAMILY: u32 = u32::MAX;

pub const COMMANDS_TRANSIENT: u32 = 1;
pub const COMMANDS_RESET: u32 = 2;
pub const ONE_TIME: u32 = 1;

/// The colours of a window: those of sRGB, as the page has them.
pub const SPACE_SRGB: u32 = 0;
pub const TRANSFORM_NONE: u32 = 1;
/// How a window mixes with what is below it: not at all.
pub const ALPHA_OPAQUE: u32 = 1;
pub const ALPHA_INHERIT: u32 = 8;
/// Every picture is shown, one at each refresh of the display.
pub const PRESENT_IN_TURN: u32 = 2;
/// The size of a surface that has the one of its pictures.
pub const ANY_EXTENT: u32 = u32::MAX;

pub const SURFACE_EXTENSION: &CStr = c"VK_KHR_surface";
pub const WAYLAND_EXTENSION: &CStr = c"VK_KHR_wayland_surface";
pub const X11_EXTENSION: &CStr = c"VK_KHR_xcb_surface";
#[cfg(target_os = "android")]
pub const ANDROID_EXTENSION: &CStr = c"VK_KHR_android_surface";
#[cfg(windows)]
pub const WINDOWS_EXTENSION: &CStr = c"VK_KHR_win32_surface";
pub const SWAPCHAIN_EXTENSION: &CStr = c"VK_KHR_swapchain";

/// Memory of the caller for an object, of which none is ever given.
type Allocator = *const c_void;
type FindFunction = unsafe extern "system" fn(Instance, *const c_char) -> *const c_void;
type FindDeviceFunction = unsafe extern "system" fn(Device, *const c_char) -> *const c_void;

table! {
    /// What is there before an instance.
    pub Global {
        create_instance = c"vkCreateInstance": fn(*const InstanceInfo, Allocator, *mut Instance) -> Answer;
    }
}

table! {
    /// The functions of an instance.
    pub InstanceTable {
        destroy_instance = c"vkDestroyInstance": fn(Instance, Allocator);
        enumerate_physical_devices = c"vkEnumeratePhysicalDevices": fn(Instance, *mut u32, *mut PhysicalDevice) -> Answer;
        properties = c"vkGetPhysicalDeviceProperties": fn(PhysicalDevice, *mut PhysicalDeviceProperties);
        queue_families = c"vkGetPhysicalDeviceQueueFamilyProperties": fn(PhysicalDevice, *mut u32, *mut QueueFamily);
        memory_properties = c"vkGetPhysicalDeviceMemoryProperties": fn(PhysicalDevice, *mut MemoryProperties);
        create_device = c"vkCreateDevice": fn(PhysicalDevice, *const DeviceInfo, Allocator, *mut Device) -> Answer;
        find_device_function = c"vkGetDeviceProcAddr": fn(Device, *const c_char) -> *const c_void;
    }
}

table! {
    /// The functions of the surface of a window.
    pub SurfaceTable {
        destroy = c"vkDestroySurfaceKHR": fn(Instance, Surface, Allocator);
        takes = c"vkGetPhysicalDeviceSurfaceSupportKHR": fn(PhysicalDevice, u32, Surface, *mut u32) -> Answer;
        capabilities = c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR": fn(PhysicalDevice, Surface, *mut SurfaceCapabilities) -> Answer;
        formats = c"vkGetPhysicalDeviceSurfaceFormatsKHR": fn(PhysicalDevice, Surface, *mut u32, *mut SurfaceFormat) -> Answer;
    }
}

table! {
    /// What makes a surface of a window of Wayland.
    pub WaylandTable {
        create = c"vkCreateWaylandSurfaceKHR": fn(Instance, *const WaylandSurfaceInfo, Allocator, *mut Surface) -> Answer;
    }
}

table! {
    /// What makes a surface of a window of X11.
    pub X11Table {
        create = c"vkCreateXcbSurfaceKHR": fn(Instance, *const X11SurfaceInfo, Allocator, *mut Surface) -> Answer;
    }
}

#[cfg(target_os = "android")]
table! {
    /// What makes a surface of a window of Android.
    pub AndroidTable {
        create = c"vkCreateAndroidSurfaceKHR": fn(Instance, *const AndroidSurfaceInfo, Allocator, *mut Surface) -> Answer;
    }
}

#[cfg(windows)]
table! {
    /// What makes a surface of a window of Windows, which the tests have.
    pub WindowsTable {
        create = c"vkCreateWin32SurfaceKHR": fn(Instance, *const WindowsSurfaceInfo, Allocator, *mut Surface) -> Answer;
    }
}

table! {
    /// The functions of the pictures that a window shows in turn.
    pub ScreenTable {
        create = c"vkCreateSwapchainKHR": fn(Device, *const SwapchainInfo, Allocator, *mut Swapchain) -> Answer;
        destroy = c"vkDestroySwapchainKHR": fn(Device, Swapchain, Allocator);
        images = c"vkGetSwapchainImagesKHR": fn(Device, Swapchain, *mut u32, *mut Image) -> Answer;
        acquire = c"vkAcquireNextImageKHR": fn(Device, Swapchain, u64, Semaphore, Fence, *mut u32) -> Answer;
        present = c"vkQueuePresentKHR": fn(Queue, *const PresentInfo) -> Answer;
    }
}

table! {
    /// The functions of a device.
    pub DeviceTable {
        destroy_device = c"vkDestroyDevice": fn(Device, Allocator);
        get_queue = c"vkGetDeviceQueue": fn(Device, u32, u32, *mut Queue);
        queue_submit = c"vkQueueSubmit": fn(Queue, u32, *const SubmitInfo, Fence) -> Answer;
        device_wait_idle = c"vkDeviceWaitIdle": fn(Device) -> Answer;
        allocate_memory = c"vkAllocateMemory": fn(Device, *const MemoryInfo, Allocator, *mut DeviceMemory) -> Answer;
        free_memory = c"vkFreeMemory": fn(Device, DeviceMemory, Allocator);
        map_memory = c"vkMapMemory": fn(Device, DeviceMemory, u64, u64, u32, *mut *mut c_void) -> Answer;
        create_buffer = c"vkCreateBuffer": fn(Device, *const BufferInfo, Allocator, *mut Buffer) -> Answer;
        destroy_buffer = c"vkDestroyBuffer": fn(Device, Buffer, Allocator);
        buffer_requirements = c"vkGetBufferMemoryRequirements": fn(Device, Buffer, *mut MemoryRequirements);
        bind_buffer = c"vkBindBufferMemory": fn(Device, Buffer, DeviceMemory, u64) -> Answer;
        create_image = c"vkCreateImage": fn(Device, *const ImageInfo, Allocator, *mut Image) -> Answer;
        destroy_image = c"vkDestroyImage": fn(Device, Image, Allocator);
        image_requirements = c"vkGetImageMemoryRequirements": fn(Device, Image, *mut MemoryRequirements);
        bind_image = c"vkBindImageMemory": fn(Device, Image, DeviceMemory, u64) -> Answer;
        create_image_view = c"vkCreateImageView": fn(Device, *const ImageViewInfo, Allocator, *mut ImageView) -> Answer;
        destroy_image_view = c"vkDestroyImageView": fn(Device, ImageView, Allocator);
        create_sampler = c"vkCreateSampler": fn(Device, *const SamplerInfo, Allocator, *mut Sampler) -> Answer;
        destroy_sampler = c"vkDestroySampler": fn(Device, Sampler, Allocator);
        create_fence = c"vkCreateFence": fn(Device, *const FenceInfo, Allocator, *mut Fence) -> Answer;
        destroy_fence = c"vkDestroyFence": fn(Device, Fence, Allocator);
        reset_fences = c"vkResetFences": fn(Device, u32, *const Fence) -> Answer;
        create_semaphore = c"vkCreateSemaphore": fn(Device, *const SemaphoreInfo, Allocator, *mut Semaphore) -> Answer;
        destroy_semaphore = c"vkDestroySemaphore": fn(Device, Semaphore, Allocator);
        wait_for_fences = c"vkWaitForFences": fn(Device, u32, *const Fence, u32, u64) -> Answer;
        create_shader = c"vkCreateShaderModule": fn(Device, *const ShaderInfo, Allocator, *mut ShaderModule) -> Answer;
        destroy_shader = c"vkDestroyShaderModule": fn(Device, ShaderModule, Allocator);
        create_pipelines = c"vkCreateGraphicsPipelines": fn(Device, PipelineCache, u32, *const PipelineInfo, Allocator, *mut Pipeline) -> Answer;
        destroy_pipeline = c"vkDestroyPipeline": fn(Device, Pipeline, Allocator);
        create_pipeline_layout = c"vkCreatePipelineLayout": fn(Device, *const PipelineLayoutInfo, Allocator, *mut PipelineLayout) -> Answer;
        destroy_pipeline_layout = c"vkDestroyPipelineLayout": fn(Device, PipelineLayout, Allocator);
        create_set_layout = c"vkCreateDescriptorSetLayout": fn(Device, *const SetLayoutInfo, Allocator, *mut DescriptorSetLayout) -> Answer;
        destroy_set_layout = c"vkDestroyDescriptorSetLayout": fn(Device, DescriptorSetLayout, Allocator);
        create_descriptor_pool = c"vkCreateDescriptorPool": fn(Device, *const DescriptorPoolInfo, Allocator, *mut DescriptorPool) -> Answer;
        destroy_descriptor_pool = c"vkDestroyDescriptorPool": fn(Device, DescriptorPool, Allocator);
        allocate_sets = c"vkAllocateDescriptorSets": fn(Device, *const SetInfo, *mut DescriptorSet) -> Answer;
        update_sets = c"vkUpdateDescriptorSets": fn(Device, u32, *const WriteSet, u32, *const c_void);
        create_render_pass = c"vkCreateRenderPass": fn(Device, *const RenderPassInfo, Allocator, *mut RenderPass) -> Answer;
        destroy_render_pass = c"vkDestroyRenderPass": fn(Device, RenderPass, Allocator);
        create_framebuffer = c"vkCreateFramebuffer": fn(Device, *const FramebufferInfo, Allocator, *mut Framebuffer) -> Answer;
        destroy_framebuffer = c"vkDestroyFramebuffer": fn(Device, Framebuffer, Allocator);
        create_command_pool = c"vkCreateCommandPool": fn(Device, *const CommandPoolInfo, Allocator, *mut CommandPool) -> Answer;
        destroy_command_pool = c"vkDestroyCommandPool": fn(Device, CommandPool, Allocator);
        allocate_command_buffers = c"vkAllocateCommandBuffers": fn(Device, *const CommandBufferInfo, *mut CommandBuffer) -> Answer;
        begin = c"vkBeginCommandBuffer": fn(CommandBuffer, *const BeginInfo) -> Answer;
        end = c"vkEndCommandBuffer": fn(CommandBuffer) -> Answer;
        bind_pipeline = c"vkCmdBindPipeline": fn(CommandBuffer, u32, Pipeline);
        set_viewport = c"vkCmdSetViewport": fn(CommandBuffer, u32, u32, *const Viewport);
        set_scissor = c"vkCmdSetScissor": fn(CommandBuffer, u32, u32, *const Rect);
        bind_sets = c"vkCmdBindDescriptorSets": fn(CommandBuffer, u32, PipelineLayout, u32, u32, *const DescriptorSet, u32, *const u32);
        bind_vertex_buffers = c"vkCmdBindVertexBuffers": fn(CommandBuffer, u32, u32, *const Buffer, *const u64);
        push_constants = c"vkCmdPushConstants": fn(CommandBuffer, PipelineLayout, u32, u32, u32, *const c_void);
        draw = c"vkCmdDraw": fn(CommandBuffer, u32, u32, u32, u32);
        begin_pass = c"vkCmdBeginRenderPass": fn(CommandBuffer, *const PassBegin, u32);
        end_pass = c"vkCmdEndRenderPass": fn(CommandBuffer);
        clear_attachments = c"vkCmdClearAttachments": fn(CommandBuffer, u32, *const ClearAttachment, u32, *const ClearRect);
        clear_image = c"vkCmdClearColorImage": fn(CommandBuffer, Image, u32, *const [f32; 4], u32, *const SubresourceRange);
        copy_buffer_to_image = c"vkCmdCopyBufferToImage": fn(CommandBuffer, Buffer, Image, u32, u32, *const BufferImageCopy);
        copy_image_to_buffer = c"vkCmdCopyImageToBuffer": fn(CommandBuffer, Image, u32, Buffer, u32, *const BufferImageCopy);
        copy_image = c"vkCmdCopyImage": fn(CommandBuffer, Image, u32, Image, u32, u32, *const ImageCopy);
        barrier = c"vkCmdPipelineBarrier": fn(CommandBuffer, u32, u32, u32, u32, *const MemoryBarrier, u32, *const c_void, u32, *const ImageBarrier);
    }
}

/// The library as the system names it.
const LIBRARY: &CStr = if cfg!(windows) {
    c"vulkan-1.dll"
} else if cfg!(target_os = "android") {
    c"libvulkan.so"
} else {
    c"libvulkan.so.1"
};

fn missing(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, format!("Vulkan cannot be used: {what}"))
}

/// The function of the library that finds the others.
fn finder() -> std::io::Result<FindFunction> {
    let find = Library::open(LIBRARY)
        .map(|library| library.find(c"vkGetInstanceProcAddr"))
        .filter(|find| !find.is_null())
        .ok_or_else(|| missing(&format!("this system has no {}", LIBRARY.to_string_lossy())))?;
    // SAFETY: the declaration has the function's own signature.
    Ok(unsafe { std::mem::transmute::<*const c_void, FindFunction>(find) })
}

fn whole<T>(table: Result<T, &'static CStr>) -> std::io::Result<T> {
    table.map_err(|name| missing(&format!("it has no {}", name.to_string_lossy())))
}

/// The functions that make an instance.
pub fn global() -> std::io::Result<Global> {
    let find = finder()?;
    // SAFETY: the name ends with a zero, and no instance is needed for these.
    whole(Global::load(|name| unsafe { find(Instance::default(), name.as_ptr()) }))
}

/// The functions of `instance`, which is alive.
pub fn of_instance(instance: Instance) -> std::io::Result<InstanceTable> {
    whole(InstanceTable::load(finder_of(instance)?))
}

/// What finds the functions of `instance`, which is alive.
fn finder_of(instance: Instance) -> std::io::Result<impl Fn(&CStr) -> *const c_void> {
    let find = finder()?;
    // SAFETY: the name ends with a zero, and the instance is alive.
    Ok(move |name: &CStr| unsafe { find(instance, name.as_ptr()) })
}

/// The functions of `device`, which is alive and was made by the instance of `table`.
pub fn of_device(table: &InstanceTable, device: Device) -> std::io::Result<DeviceTable> {
    whole(DeviceTable::load(finder_on(table, device)))
}

/// What finds the functions of `device`, which is alive.
fn finder_on(table: &InstanceTable, device: Device) -> impl Fn(&CStr) -> *const c_void {
    let find: FindDeviceFunction = table.find_device_function;
    // SAFETY: the name ends with a zero, and the device is alive.
    move |name: &CStr| unsafe { find(device, name.as_ptr()) }
}

/// The functions for the pictures of a window, on a `device` as for [`of_device`] that has them.
pub fn of_screen(table: &InstanceTable, device: Device) -> std::io::Result<ScreenTable> {
    whole(ScreenTable::load(finder_on(table, device)))
}

/// A window, as the library of its system has it.
#[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "not all of the windows are of this system"))]
#[derive(Clone, Copy, Debug)]
pub enum Window {
    /// The `wl_display` and the `wl_surface` of `libwayland-client`.
    Wayland { display: *mut c_void, surface: *mut c_void },
    /// The `xcb_connection_t` of `libxcb` and the number of the window.
    X11 { connection: *mut c_void, window: u32 },
    /// The `ANativeWindow` of `libandroid`.
    #[cfg(target_os = "android")]
    Android { window: *mut c_void },
    /// The module and the window of Windows, for the tests.
    #[cfg(windows)]
    Windows { module: *mut c_void, window: *mut c_void },
}

impl Window {
    /// The extension of an instance that makes surfaces of such windows.
    pub fn extension(&self) -> &'static CStr {
        match self {
            Window::Wayland { .. } => WAYLAND_EXTENSION,
            Window::X11 { .. } => X11_EXTENSION,
            #[cfg(target_os = "android")]
            Window::Android { .. } => ANDROID_EXTENSION,
            #[cfg(windows)]
            Window::Windows { .. } => WINDOWS_EXTENSION,
        }
    }

    /// The surface of the window, and the functions of surfaces.
    ///
    /// # Safety
    ///
    /// The window and the instance are alive and outlive the surface. The instance has the [`Window::extension`].
    pub unsafe fn surface(&self, instance: Instance) -> std::io::Result<(Surface, SurfaceTable)> {
        let find = finder_of(instance)?;
        let table = whole(SurfaceTable::load(&find))?;
        let mut out = Surface::default();
        // SAFETY: the descriptions are whole, and the caller vouches for the window.
        let answer = unsafe {
            match *self {
                Window::Wayland { display, surface } => {
                    let kind = kind::WAYLAND_SURFACE;
                    let info = WaylandSurfaceInfo { kind, display, surface, ..Default::default() };
                    (whole(WaylandTable::load(&find))?.create)(instance, &info, std::ptr::null(), &mut out)
                }
                Window::X11 { connection, window } => {
                    let info = X11SurfaceInfo { kind: kind::X11_SURFACE, connection, window, ..Default::default() };
                    (whole(X11Table::load(&find))?.create)(instance, &info, std::ptr::null(), &mut out)
                }
                #[cfg(target_os = "android")]
                Window::Android { window } => {
                    let info = AndroidSurfaceInfo { kind: kind::ANDROID_SURFACE, window, ..Default::default() };
                    (whole(AndroidTable::load(&find))?.create)(instance, &info, std::ptr::null(), &mut out)
                }
                #[cfg(windows)]
                Window::Windows { module, window } => {
                    let info = WindowsSurfaceInfo { kind: kind::WINDOWS_SURFACE, module, window, ..Default::default() };
                    (whole(WindowsTable::load(&find))?.create)(instance, &info, std::ptr::null(), &mut out)
                }
            }
        };
        answer.ok("vkCreateSurfaceKHR")?;
        Ok((out, table))
    }
}
