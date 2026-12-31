//! Direct3D 11 and DXGI: the device, its resources, and the swap chain of a window.
//!
//! The constants have the names of the system's headers, less their prefix.

use std::ffi::c_void;

use super::com::{Guid, HResult, IUnknown, interface};
use super::{Handle, Hwnd};

#[link(name = "d3d11")]
unsafe extern "system" {
    /// Makes a device and the context that gives it its work. A null `adapter`
    /// stands for the first one of the kind `driver`.
    pub fn D3D11CreateDevice(
        adapter: *const IDXGIAdapter,
        driver: u32,
        software: Handle,
        flags: u32,
        levels: *const u32,
        level_count: u32,
        sdk: u32,
        device: *mut *mut ID3D11Device,
        level: *mut u32,
        context: *mut *mut ID3D11DeviceContext,
    ) -> HResult;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    /// Makes an event, which is given back with [`CloseHandle`]. The strings may be null.
    pub fn CreateEventW(security: *const c_void, stays: i32, signalled: i32, name: *const u16) -> Handle;
    /// Gives an object of the kernel back.
    pub fn CloseHandle(object: Handle) -> i32;
}

/// The version of the interfaces below.
pub const SDK_VERSION: u32 = 7;
/// The GPU that the system picks for the app.
pub const DRIVER_HARDWARE: u32 = 1;
/// Microsoft's software rasterizer.
pub const DRIVER_WARP: u32 = 5;
/// Only one thread at a time calls the device.
pub const CREATE_DEVICE_SINGLETHREADED: u32 = 1;
/// The driver starts no threads of its own.
pub const CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS: u32 = 8;
/// What GPUs from 2009 on can do.
pub const FEATURE_LEVEL_11_0: u32 = 0xb000;
/// The same with what Windows 8 added.
pub const FEATURE_LEVEL_11_1: u32 = 0xb100;
/// What GPUs from 2006 on can do.
pub const FEATURE_LEVEL_10_0: u32 = 0xa000;

/// The frame was not shown, as nothing of the window is seen.
pub const STATUS_OCCLUDED: HResult = HResult(0x087a_0001);

/// Four bytes a pixel, blue first, each from 0 to 1.
pub const FORMAT_B8G8R8A8_UNORM: u32 = 87;
/// Four bytes a pixel, red first, each from 0 to 1.
pub const FORMAT_R8G8B8A8_UNORM: u32 = 28;
/// One byte a pixel, from 0 to 1.
pub const FORMAT_R8_UNORM: u32 = 61;
/// Four floats.
pub const FORMAT_R32G32B32A32_FLOAT: u32 = 2;
/// One float.
pub const FORMAT_R32_FLOAT: u32 = 41;
/// One whole number.
pub const FORMAT_R32_UINT: u32 = 42;

/// Memory that the GPU reads and writes.
pub const USAGE_DEFAULT: u32 = 0;
/// Memory that is written once, when it is made.
pub const USAGE_IMMUTABLE: u32 = 1;
/// Memory that the CPU writes and the GPU reads.
pub const USAGE_DYNAMIC: u32 = 2;
/// Memory that the GPU copies to and the CPU reads.
pub const USAGE_STAGING: u32 = 3;
/// The buffer holds instances.
pub const BIND_VERTEX_BUFFER: u32 = 1;
/// The buffer holds the constants of a shader.
pub const BIND_CONSTANT_BUFFER: u32 = 4;
/// A shader reads the resource.
pub const BIND_SHADER_RESOURCE: u32 = 8;
/// The texture is drawn into.
pub const BIND_RENDER_TARGET: u32 = 0x20;
/// The CPU writes the resource.
pub const CPU_ACCESS_WRITE: u32 = 0x1_0000;
/// The CPU reads the resource.
pub const CPU_ACCESS_READ: u32 = 0x2_0000;
/// Maps memory to read it.
pub const MAP_READ: u32 = 1;
/// Maps new memory in place of what the GPU may still read.
pub const MAP_WRITE_DISCARD: u32 = 4;
/// The view is of a buffer.
pub const DIMENSION_BUFFER: u32 = 1;
/// The field moves on with every vertex.
pub const PER_VERTEX: u32 = 0;
/// The field moves on with every instance.
pub const PER_INSTANCE: u32 = 1;
/// Each two vertices and the next make a triangle.
pub const TRIANGLE_STRIP: u32 = 5;
/// Times 1.
pub const BLEND_ONE: u32 = 2;
/// Times one less the alpha that is drawn.
pub const BLEND_INV_SRC_ALPHA: u32 = 6;
/// The sum of the two.
pub const BLEND_OP_ADD: u32 = 1;
/// Triangles are filled.
pub const FILL_SOLID: u32 = 3;
/// Triangles are drawn whichever way they face.
pub const CULL_NONE: u32 = 1;
/// A texture is read between its texels.
pub const FILTER_LINEAR: u32 = 0x15;
/// Outside of a texture its edge goes on.
pub const ADDRESS_CLAMP: u32 = 3;
/// Never compares.
pub const COMPARISON_NEVER: u32 = 1;
/// Answers when the GPU has done all that was asked before.
pub const QUERY_EVENT: u32 = 0;

/// The buffers of the swap chain are drawn into.
pub const USAGE_RENDER_TARGET_OUTPUT: u32 = 0x20;
/// The picture grows with what shows it.
pub const SCALING_STRETCH: u32 = 0;
/// The picture keeps its size when the window has another.
pub const SCALING_NONE: u32 = 1;
/// The buffers are shown as they are, and a shown one keeps its pixels.
pub const SWAP_EFFECT_FLIP_SEQUENTIAL: u32 = 3;
/// The buffers are shown as they are, and a shown one loses its pixels.
pub const SWAP_EFFECT_FLIP_DISCARD: u32 = 4;
/// What is behind the window shows through, and the colours are multiplied by their alpha.
pub const ALPHA_MODE_PREMULTIPLIED: u32 = 1;
/// The window has no transparency.
pub const ALPHA_MODE_IGNORE: u32 = 3;
/// The swap chain signals when it takes another frame.
pub const SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT: u32 = 64;
/// Shows nothing, and answers whether a frame would be shown.
pub const PRESENT_TEST: u32 = 1;
/// DXGI leaves Alt and Enter to the app, and does not watch the messages of the window.
pub const MWA_NO_WINDOW_CHANGES: u32 = 1;
/// The adapter is software.
pub const ADAPTER_FLAG_SOFTWARE: u32 = 2;

/// What a buffer is made as.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_BUFFER_DESC")]
pub struct BufferDesc {
    pub size: u32,
    pub usage: u32,
    pub bind: u32,
    pub cpu_access: u32,
    pub misc: u32,
    pub stride: u32,
}

/// How many samples a pixel has.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the fields of DXGI_SAMPLE_DESC")]
pub struct Samples {
    pub count: u32,
    pub quality: u32,
}

/// One sample a pixel.
pub const ONE_SAMPLE: Samples = Samples { count: 1, quality: 0 };

/// What a texture is made as.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of D3D11_TEXTURE2D_DESC")]
pub struct TextureDesc {
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub layers: u32,
    pub format: u32,
    pub samples: Samples,
    pub usage: u32,
    pub bind: u32,
    pub cpu_access: u32,
    pub misc: u32,
}

/// What a resource holds from the start.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of D3D11_SUBRESOURCE_DATA")]
pub struct Initial {
    pub bytes: *const c_void,
    pub row: u32,
    pub slice: u32,
}

/// How a shader reads a resource: the fields of a buffer, and room for those of any other kind.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_SHADER_RESOURCE_VIEW_DESC")]
pub struct ReadViewDesc {
    pub format: u32,
    pub dimension: u32,
    pub first: u32,
    pub count: u32,
    pub rest: [u32; 2],
}

/// A field of the vertex shader's input.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of D3D11_INPUT_ELEMENT_DESC")]
pub struct FieldDesc {
    pub name: *const std::ffi::c_char,
    pub index: u32,
    pub format: u32,
    pub slot: u32,
    pub offset: u32,
    pub step: u32,
    pub rate: u32,
}

/// How the pixels of one target are laid over those before.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_RENDER_TARGET_BLEND_DESC")]
pub struct TargetBlend {
    pub enable: i32,
    pub source: u32,
    pub target: u32,
    pub op: u32,
    pub source_alpha: u32,
    pub target_alpha: u32,
    pub op_alpha: u32,
    pub write: u8,
}

/// How pixels are laid over those before.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_BLEND_DESC")]
pub struct BlendDesc {
    pub alpha_to_coverage: i32,
    pub independent: i32,
    pub targets: [TargetBlend; 8],
}

/// How triangles become pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_RASTERIZER_DESC")]
pub struct RasterizerDesc {
    pub fill: u32,
    pub cull: u32,
    pub front_counter_clockwise: i32,
    pub depth_bias: i32,
    pub depth_bias_clamp: f32,
    pub slope_scaled_depth_bias: f32,
    pub depth_clip: i32,
    pub scissor: i32,
    pub multisample: i32,
    pub antialiased_line: i32,
}

/// How a texture is read between its texels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_SAMPLER_DESC")]
pub struct SamplerDesc {
    pub filter: u32,
    pub address: [u32; 3],
    pub mip_bias: f32,
    pub max_anisotropy: u32,
    pub comparison: u32,
    pub border: [f32; 4],
    pub min_lod: f32,
    pub max_lod: f32,
}

/// A question to the GPU.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_QUERY_DESC")]
pub struct QueryDesc {
    pub query: u32,
    pub misc: u32,
}

/// Memory of a resource that the CPU reads or writes until it is unmapped.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of D3D11_MAPPED_SUBRESOURCE")]
pub struct Mapped {
    pub bytes: *mut c_void,
    pub row: u32,
    pub slice: u32,
}

/// The part of a target that the shaders' coordinates span.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(missing_docs, reason = "the fields of D3D11_VIEWPORT")]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

/// Whole pixels, the right and the bottom one left out.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(missing_docs, reason = "the fields of RECT")]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// A part of a resource: of a buffer its bytes, from `left` to `right`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of D3D11_BOX")]
pub struct Part {
    pub left: u32,
    pub top: u32,
    pub front: u32,
    pub right: u32,
    pub bottom: u32,
    pub back: u32,
}

impl Part {
    /// The `w` by `h` pixels at (x, y) of a flat texture, or with `h` 1 the `w` bytes at `x` of a buffer.
    pub fn flat(x: u32, y: u32, w: u32, h: u32) -> Part {
        Part { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 }
    }
}

/// What a swap chain is made as.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of DXGI_SWAP_CHAIN_DESC1")]
pub struct SwapChainDesc {
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub stereo: i32,
    pub samples: Samples,
    pub usage: u32,
    pub buffers: u32,
    pub scaling: u32,
    pub effect: u32,
    pub alpha: u32,
    pub flags: u32,
}

/// What of a frame changed since the last.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of DXGI_PRESENT_PARAMETERS")]
pub struct PresentParameters {
    pub dirty_count: u32,
    pub dirty: *const Rect,
    pub scrolled: *const Rect,
    pub scrolled_by: *const [i32; 2],
}

/// What an adapter is.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(missing_docs, reason = "the fields of DXGI_ADAPTER_DESC1")]
pub struct AdapterDesc {
    pub description: [u16; 128],
    pub vendor: u32,
    pub device: u32,
    pub subsystem: u32,
    pub revision: u32,
    pub video_memory: usize,
    pub system_memory: usize,
    pub shared_memory: usize,
    pub luid: [u32; 2],
    pub flags: u32,
}

impl Default for AdapterDesc {
    fn default() -> AdapterDesc {
        AdapterDesc {
            description: [0; 128],
            vendor: 0,
            device: 0,
            subsystem: 0,
            revision: 0,
            video_memory: 0,
            system_memory: 0,
            shared_memory: 0,
            luid: [0; 2],
            flags: 0,
        }
    }
}

interface! {
    /// What every object of DXGI is.
    IDXGIObject, IDXGIObjectVtable: IUnknown, 0xaec22fb8_76f3_4639_9be0_28eb43a67a2e {
        fn SetPrivateData(name: *const Guid, data_size: u32, data: *const c_void) -> HResult;
        fn SetPrivateDataInterface(name: *const Guid, unknown: *const IUnknown) -> HResult;
        fn GetPrivateData(name: *const Guid, data_size: *mut u32, data: *mut c_void) -> HResult;
        fn GetParent(id: *const Guid, parent: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// An object of DXGI that a device made.
    IDXGIDeviceSubObject, IDXGIDeviceSubObjectVtable: IDXGIObject, 0x3d3e0379_f9de_4d58_bb6c_18d62992f1a6 {
        fn GetDevice(id: *const Guid, device: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// A GPU, or what draws in place of one.
    IDXGIAdapter, IDXGIAdapterVtable: IDXGIObject, 0x2411e7e1_12ac_4ccf_bd14_9798e8534dc0 {
        fn EnumOutputs(index: u32, output: *mut *mut c_void) -> HResult;
        fn GetDesc(desc: *mut c_void) -> HResult;
        fn CheckInterfaceSupport(interface_name: *const Guid, umd_version: *mut c_void) -> HResult;
    }
}

interface! {
    /// An adapter that says whether it is software.
    IDXGIAdapter1, IDXGIAdapter1Vtable: IDXGIAdapter, 0x29038f61_3839_4626_91fd_086879011a05 {
        fn GetDesc1(desc: *mut AdapterDesc) -> HResult;
    }
}

interface! {
    /// A Direct3D device, as DXGI sees it.
    IDXGIDevice, IDXGIDeviceVtable: IDXGIObject, 0x54ec77fa_1377_44e6_8c32_88fd5f44c84c {
        fn GetAdapter(adapter: *mut *mut IDXGIAdapter) -> HResult;
        fn CreateSurface(
            desc: *const c_void,
            num_surfaces: u32,
            usage: u32,
            shared_resource: *const c_void,
            surface: *mut *mut c_void,
        ) -> HResult;
        fn QueryResourceResidency(
            resources: *const *const IUnknown,
            residency_status: *mut u32,
            num_resources: u32,
        ) -> HResult;
        fn SetGPUThreadPriority(priority: i32) -> HResult;
        fn GetGPUThreadPriority(priority: *mut i32) -> HResult;
    }
}

interface! {
    /// A device with a limit of frames in flight.
    IDXGIDevice1, IDXGIDevice1Vtable: IDXGIDevice, 0x77db970f_6276_48ba_ba28_070143b4392c {
        fn SetMaximumFrameLatency(max_latency: u32) -> HResult;
        fn GetMaximumFrameLatency(max_latency: *mut u32) -> HResult;
    }
}

interface! {
    /// A device whose resources can be offered to the system.
    IDXGIDevice2, IDXGIDevice2Vtable: IDXGIDevice1, 0x05008617_fbfd_4051_a790_144884b4f6a9 {
        fn OfferResources(num_resources: u32, resources: *const *const c_void, priority: u32) -> HResult;
        fn ReclaimResources(num_resources: u32, resources: *const *const c_void, discarded: *mut i32) -> HResult;
        fn EnqueueSetEvent(event: Handle) -> HResult;
    }
}

interface! {
    /// A device that gives memory back.
    IDXGIDevice3, IDXGIDevice3Vtable: IDXGIDevice2, 0x6007896c_3244_4afd_bf18_a6d3beda5023 {
        fn Trim();
    }
}

interface! {
    /// Makes adapters and swap chains.
    IDXGIFactory, IDXGIFactoryVtable: IDXGIObject, 0x7b7166ec_21c7_44ae_b21a_c9ae321ae369 {
        fn EnumAdapters(index: u32, adapter: *mut *mut IDXGIAdapter) -> HResult;
        fn MakeWindowAssociation(window_handle: Hwnd, flags: u32) -> HResult;
        fn GetWindowAssociation(window_handle: *mut Hwnd) -> HResult;
        fn CreateSwapChain(device: *const IUnknown, desc: *mut c_void, swap_chain: *mut *mut IDXGISwapChain) -> HResult;
        fn CreateSoftwareAdapter(module: Handle, adapter: *mut *mut IDXGIAdapter) -> HResult;
    }
}

interface! {
    /// A factory that knows when the adapters changed.
    IDXGIFactory1, IDXGIFactory1Vtable: IDXGIFactory, 0x770aae78_f26f_4dba_a829_253c83d1b387 {
        fn EnumAdapters1(index: u32, adapter: *mut *mut IDXGIAdapter1) -> HResult;
        fn IsCurrent() -> i32;
    }
}

interface! {
    /// A factory of swap chains of the flip model.
    IDXGIFactory2, IDXGIFactory2Vtable: IDXGIFactory1, 0x50c83a1c_e072_4c48_87b0_3630fa36a6d0 {
        fn IsWindowedStereoEnabled() -> i32;
        fn CreateSwapChainForHwnd(
            device: *const IUnknown,
            wnd: Hwnd,
            desc: *const SwapChainDesc,
            fullscreen_desc: *const c_void,
            restrict_to_output: *mut c_void,
            swap_chain: *mut *mut IDXGISwapChain1,
        ) -> HResult;
        fn CreateSwapChainForCoreWindow(
            device: *const IUnknown,
            window: *const IUnknown,
            desc: *const SwapChainDesc,
            restrict_to_output: *mut c_void,
            swap_chain: *mut *mut IDXGISwapChain1,
        ) -> HResult;
        fn GetSharedResourceAdapterLuid(resource: Handle, luid: *mut c_void) -> HResult;
        fn RegisterStereoStatusWindow(window_handle: Hwnd, msg: u32, cookie: *mut u32) -> HResult;
        fn RegisterStereoStatusEvent(event: Handle, cookie: *mut u32) -> HResult;
        fn UnregisterStereoStatus(cookie: u32);
        fn RegisterOcclusionStatusWindow(window_handle: Hwnd, msg: u32, cookie: *mut u32) -> HResult;
        fn RegisterOcclusionStatusEvent(event: Handle, cookie: *mut u32) -> HResult;
        fn UnregisterOcclusionStatus(cookie: u32);
        fn CreateSwapChainForComposition(
            device: *const IUnknown,
            desc: *const SwapChainDesc,
            restrict_to_output: *mut c_void,
            swap_chain: *mut *mut IDXGISwapChain1,
        ) -> HResult;
    }
}

interface! {
    /// The buffers a window shows in turn.
    IDXGISwapChain, IDXGISwapChainVtable: IDXGIDeviceSubObject, 0x310d36a0_d2e7_4c0a_aa04_6a9d23b8886a {
        fn Present(sync_interval: u32, flags: u32) -> HResult;
        fn GetBuffer(buffer: u32, id: *const Guid, surface: *mut *mut c_void) -> HResult;
        fn SetFullscreenState(fullscreen: i32, target: *mut c_void) -> HResult;
        fn GetFullscreenState(fullscreen: *mut i32, target: *mut *mut c_void) -> HResult;
        fn GetDesc(desc: *mut c_void) -> HResult;
        fn ResizeBuffers(buffer_count: u32, width: u32, height: u32, new_format: u32, swap_chain_flags: u32) -> HResult;
        fn ResizeTarget(new_target_parameters: *const c_void) -> HResult;
        fn GetContainingOutput(output: *mut *mut c_void) -> HResult;
        fn GetFrameStatistics(stats: *mut c_void) -> HResult;
        fn GetLastPresentCount(last_present_count: *mut u32) -> HResult;
    }
}

interface! {
    /// A swap chain that is told what changed.
    IDXGISwapChain1, IDXGISwapChain1Vtable: IDXGISwapChain, 0x790a45f7_0d42_4876_983a_0a55cfe6f4aa {
        fn GetDesc1(desc: *mut SwapChainDesc) -> HResult;
        fn GetFullscreenDesc(desc: *mut c_void) -> HResult;
        fn GetHwnd(hwnd: *mut Hwnd) -> HResult;
        fn GetCoreWindow(id: *const Guid, unk: *mut *mut c_void) -> HResult;
        fn Present1(sync_interval: u32, present_flags: u32, present_parameters: *const PresentParameters) -> HResult;
        fn IsTemporaryMonoSupported() -> i32;
        fn GetRestrictToOutput(restrict_to_output: *mut *mut c_void) -> HResult;
        fn SetBackgroundColor(color: *const [f32; 4]) -> HResult;
        fn GetBackgroundColor(color: *mut [f32; 4]) -> HResult;
        fn SetRotation(rotation: u32) -> HResult;
        fn GetRotation(rotation: *mut c_void) -> HResult;
    }
}

interface! {
    /// A swap chain that says when it takes another frame.
    IDXGISwapChain2, IDXGISwapChain2Vtable: IDXGISwapChain1, 0xa8be2ac4_199f_4946_b331_79599fb98de7 {
        fn SetSourceSize(width: u32, height: u32) -> HResult;
        fn GetSourceSize(width: *mut u32, height: *mut u32) -> HResult;
        fn SetMaximumFrameLatency(max_latency: u32) -> HResult;
        fn GetMaximumFrameLatency(max_latency: *mut u32) -> HResult;
        fn GetFrameLatencyWaitableObject() -> Handle;
        fn SetMatrixTransform(matrix: *const c_void) -> HResult;
        fn GetMatrixTransform(matrix: *mut c_void) -> HResult;
    }
}

interface! {
    /// What every object of a device is.
    ID3D11DeviceChild, ID3D11DeviceChildVtable: IUnknown, 0x1841e5c8_16b0_489b_bcc8_44cfb0d5deae {
        fn GetDevice(device: *mut *mut ID3D11Device);
        fn GetPrivateData(id: *const Guid, data_size: *mut u32, data: *mut c_void) -> HResult;
        fn SetPrivateData(id: *const Guid, data_size: u32, data: *const c_void) -> HResult;
        fn SetPrivateDataInterface(id: *const Guid, data: *const IUnknown) -> HResult;
    }
}

interface! {
    /// Memory of the GPU.
    ID3D11Resource, ID3D11ResourceVtable: ID3D11DeviceChild, 0xdc8e63f3_d12b_4952_b47b_5e45026a862d {
        fn GetType(resource_dimension: *mut u32);
        fn SetEvictionPriority(eviction_priority: u32);
        fn GetEvictionPriority() -> u32;
    }
}

interface! {
    /// A buffer.
    ID3D11Buffer, ID3D11BufferVtable: ID3D11Resource, 0x48570b85_d1ee_4fcd_a250_eb350722b037 {
        fn GetDesc(desc: *mut BufferDesc);
    }
}

interface! {
    /// A flat texture.
    ID3D11Texture2D, ID3D11Texture2DVtable: ID3D11Resource, 0x6f15aaf2_d208_4e89_9ab4_489535d34f9c {
        fn GetDesc(desc: *mut TextureDesc);
    }
}

interface! {
    /// How a resource is used.
    ID3D11View, ID3D11ViewVtable: ID3D11DeviceChild, 0x839d1216_bb2e_412b_b7f4_a9dbebe08ed1 {
        fn GetResource(resource: *mut *mut ID3D11Resource);
    }
}

interface! {
    /// A resource that a shader reads.
    ID3D11ShaderResourceView, ID3D11ShaderResourceViewVtable: ID3D11View, 0xb0e06fe0_8192_4e1a_b1ca_36d7414710b2 {
        fn GetDesc(desc: *mut ReadViewDesc);
    }
}

interface! {
    /// A texture that is drawn into.
    ID3D11RenderTargetView, ID3D11RenderTargetViewVtable: ID3D11View, 0xdfdba067_0b8d_4865_875b_d7b4516cc164 {
        fn GetDesc(desc: *mut c_void);
    }
}

interface! {
    /// A vertex shader.
    ID3D11VertexShader, ID3D11VertexShaderVtable: ID3D11DeviceChild, 0x3b301d64_d678_4289_8897_22f8928b72f3 {}
}

interface! {
    /// A pixel shader.
    ID3D11PixelShader, ID3D11PixelShaderVtable: ID3D11DeviceChild, 0xea82e40d_51dc_4f33_93d4_db7c9125ae8c {}
}

interface! {
    /// What the fields of an instance are.
    ID3D11InputLayout, ID3D11InputLayoutVtable: ID3D11DeviceChild, 0xe4819ddc_4cf0_4025_bd26_5de82a3e07b7 {}
}

interface! {
    /// How a pixel is laid over the one before.
    ID3D11BlendState, ID3D11BlendStateVtable: ID3D11DeviceChild, 0x75b68faa_347d_4159_8f45_a0640f01cd9a {
        fn GetDesc(desc: *mut BlendDesc);
    }
}

interface! {
    /// How triangles become pixels.
    ID3D11RasterizerState, ID3D11RasterizerStateVtable: ID3D11DeviceChild, 0x9bb4ab81_ab1a_4d8f_b506_fc04200b6ee7 {
        fn GetDesc(desc: *mut RasterizerDesc);
    }
}

interface! {
    /// How a texture is read between its texels.
    ID3D11SamplerState, ID3D11SamplerStateVtable: ID3D11DeviceChild, 0xda6fea51_564c_4487_9810_f0d0f9b4e3a5 {
        fn GetDesc(desc: *mut SamplerDesc);
    }
}

interface! {
    /// What the GPU answers later.
    ID3D11Asynchronous, ID3D11AsynchronousVtable: ID3D11DeviceChild, 0x4b35d0cd_1e15_4258_9c98_1b1333f6dd3b {
        fn GetDataSize() -> u32;
    }
}

interface! {
    /// A question to the GPU.
    ID3D11Query, ID3D11QueryVtable: ID3D11Asynchronous, 0xd6c00747_87b7_425e_b84d_44d108560afd {
        fn GetDesc(desc: *mut QueryDesc);
    }
}

interface! {
    /// Makes everything the GPU uses.
    ID3D11Device, ID3D11DeviceVtable: IUnknown, 0xdb6f6ddb_ac77_4e88_8253_819df9bbf140 {
        fn CreateBuffer(
            desc: *const BufferDesc,
            initial_data: *const Initial,
            buffer: *mut *mut ID3D11Buffer,
        ) -> HResult;
        fn CreateTexture1D(desc: *const c_void, initial_data: *const Initial, texture: *mut *mut c_void) -> HResult;
        fn CreateTexture2D(
            desc: *const TextureDesc,
            initial_data: *const Initial,
            texture: *mut *mut ID3D11Texture2D,
        ) -> HResult;
        fn CreateTexture3D(desc: *const c_void, initial_data: *const Initial, texture: *mut *mut c_void) -> HResult;
        fn CreateShaderResourceView(
            resource: *const ID3D11Resource,
            desc: *const ReadViewDesc,
            view: *mut *mut ID3D11ShaderResourceView,
        ) -> HResult;
        fn CreateUnorderedAccessView(
            resource: *const ID3D11Resource,
            desc: *const c_void,
            view: *mut *mut c_void,
        ) -> HResult;
        fn CreateRenderTargetView(
            resource: *const ID3D11Resource,
            desc: *const c_void,
            view: *mut *mut ID3D11RenderTargetView,
        ) -> HResult;
        fn CreateDepthStencilView(
            resource: *const ID3D11Resource,
            desc: *const c_void,
            depth_stencil_view: *mut *mut c_void,
        ) -> HResult;
        fn CreateInputLayout(
            input_element_descs: *const FieldDesc,
            num_elements: u32,
            shader_bytecode_with_input_signature: *const c_void,
            bytecode_length: usize,
            input_layout: *mut *mut ID3D11InputLayout,
        ) -> HResult;
        fn CreateVertexShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            vertex_shader: *mut *mut ID3D11VertexShader,
        ) -> HResult;
        fn CreateGeometryShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            geometry_shader: *mut *mut c_void,
        ) -> HResult;
        fn CreateGeometryShaderWithStreamOutput(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            so_declaration: *const c_void,
            num_entries: u32,
            buffer_strides: *const u32,
            num_strides: u32,
            rasterized_stream: u32,
            class_linkage: *mut c_void,
            geometry_shader: *mut *mut c_void,
        ) -> HResult;
        fn CreatePixelShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            pixel_shader: *mut *mut ID3D11PixelShader,
        ) -> HResult;
        fn CreateHullShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            hull_shader: *mut *mut c_void,
        ) -> HResult;
        fn CreateDomainShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            domain_shader: *mut *mut c_void,
        ) -> HResult;
        fn CreateComputeShader(
            shader_bytecode: *const c_void,
            bytecode_length: usize,
            class_linkage: *mut c_void,
            compute_shader: *mut *mut c_void,
        ) -> HResult;
        fn CreateClassLinkage(linkage: *mut *mut c_void) -> HResult;
        fn CreateBlendState(blend_state_desc: *const BlendDesc, blend_state: *mut *mut ID3D11BlendState) -> HResult;
        fn CreateDepthStencilState(
            depth_stencil_desc: *const c_void,
            depth_stencil_state: *mut *mut c_void,
        ) -> HResult;
        fn CreateRasterizerState(
            rasterizer_desc: *const RasterizerDesc,
            rasterizer_state: *mut *mut ID3D11RasterizerState,
        ) -> HResult;
        fn CreateSamplerState(sampler_desc: *const SamplerDesc, sampler_state: *mut *mut ID3D11SamplerState) -> HResult;
        fn CreateQuery(query_desc: *const QueryDesc, query: *mut *mut ID3D11Query) -> HResult;
        fn CreatePredicate(predicate_desc: *const QueryDesc, predicate: *mut *mut c_void) -> HResult;
        fn CreateCounter(counter_desc: *const c_void, counter: *mut *mut c_void) -> HResult;
        fn CreateDeferredContext(context_flags: u32, deferred_context: *mut *mut ID3D11DeviceContext) -> HResult;
        fn OpenSharedResource(index: Handle, returned_interface: *const Guid, resource: *mut *mut c_void) -> HResult;
        fn CheckFormatSupport(format: u32, format_support: *mut u32) -> HResult;
        fn CheckMultisampleQualityLevels(format: u32, sample_count: u32, num_quality_levels: *mut u32) -> HResult;
        fn CheckCounterInfo(counter_info: *mut c_void);
        fn CheckCounter(
            desc: *const c_void,
            kind: *mut u32,
            active_counters: *mut u32,
            name: *mut u8,
            name_length: *mut u32,
            units: *mut u8,
            units_length: *mut u32,
            description: *mut u8,
            description_length: *mut u32,
        ) -> HResult;
        fn CheckFeatureSupport(
            feature: u32,
            feature_support_data: *mut c_void,
            feature_support_data_size: u32,
        ) -> HResult;
        fn GetPrivateData(id: *const Guid, data_size: *mut u32, data: *mut c_void) -> HResult;
        fn SetPrivateData(id: *const Guid, data_size: u32, data: *const c_void) -> HResult;
        fn SetPrivateDataInterface(id: *const Guid, data: *const IUnknown) -> HResult;
        fn GetFeatureLevel() -> u32;
        fn GetCreationFlags() -> u32;
        fn GetDeviceRemovedReason() -> HResult;
        fn GetImmediateContext(immediate_context: *mut *mut ID3D11DeviceContext);
        fn SetExceptionMode(raise_flags: u32) -> HResult;
        fn GetExceptionMode() -> u32;
    }
}

interface! {
    /// The device of Windows 8, of which nothing is called.
    ID3D11Device1, ID3D11Device1Vtable: ID3D11Device, 0xa04bfb29_08ef_43d6_a49c_a9bdbdcbe686 {
        fn GetImmediateContext1(context: *mut *mut c_void);
        fn CreateDeferredContext1(flags: u32, context: *mut *mut c_void) -> HResult;
        fn CreateBlendState1(desc: *const c_void, state: *mut *mut c_void) -> HResult;
        fn CreateRasterizerState1(desc: *const c_void, state: *mut *mut c_void) -> HResult;
        fn CreateDeviceContextState(
            flags: u32,
            levels: *const u32,
            level_count: u32,
            sdk_version: u32,
            id: *const Guid,
            level: *mut u32,
            state: *mut *mut c_void,
        ) -> HResult;
        fn OpenSharedResource1(shared: Handle, id: *const Guid, resource: *mut *mut c_void) -> HResult;
        fn OpenSharedResourceByName(
            name: *const u16,
            access: u32,
            id: *const Guid,
            resource: *mut *mut c_void,
        ) -> HResult;
    }
}

interface! {
    /// The device of Windows 8.1, of which nothing is called.
    ID3D11Device2, ID3D11Device2Vtable: ID3D11Device1, 0x9d06dffa_d1e5_4d07_83a8_1bb123f2f841 {
        fn GetImmediateContext2(context: *mut *mut c_void);
        fn CreateDeferredContext2(flags: u32, context: *mut *mut c_void) -> HResult;
        fn GetResourceTiling(
            resource: *const c_void,
            tiles: *mut u32,
            packed: *mut c_void,
            shape: *mut c_void,
            tiling_count: *mut u32,
            first: u32,
            tilings: *mut c_void,
        );
        fn CheckMultisampleQualityLevels1(format: u32, samples: u32, flags: u32, levels: *mut u32) -> HResult;
    }
}

interface! {
    /// The device of Windows 10, of which nothing is called.
    ID3D11Device3, ID3D11Device3Vtable: ID3D11Device2, 0xa05c8c37_d2c6_4732_b3a0_9ce0b0dc9ae6 {
        fn CreateTexture2D1(desc: *const c_void, initial: *const Initial, texture: *mut *mut c_void) -> HResult;
        fn CreateTexture3D1(desc: *const c_void, initial: *const Initial, texture: *mut *mut c_void) -> HResult;
        fn CreateRasterizerState2(desc: *const c_void, state: *mut *mut c_void) -> HResult;
        fn CreateShaderResourceView1(resource: *const c_void, desc: *const c_void, view: *mut *mut c_void) -> HResult;
        fn CreateUnorderedAccessView1(resource: *const c_void, desc: *const c_void, view: *mut *mut c_void) -> HResult;
        fn CreateRenderTargetView1(resource: *const c_void, desc: *const c_void, view: *mut *mut c_void) -> HResult;
        fn CreateQuery1(desc: *const c_void, query: *mut *mut c_void) -> HResult;
        fn GetImmediateContext3(context: *mut *mut c_void);
        fn CreateDeferredContext3(flags: u32, context: *mut *mut c_void) -> HResult;
        fn WriteToSubresource(
            resource: *const c_void,
            index: u32,
            to: *const c_void,
            data: *const c_void,
            row: u32,
            layer: u32,
        );
        fn ReadFromSubresource(
            data: *mut c_void,
            row: u32,
            layer: u32,
            resource: *const c_void,
            index: u32,
            from: *const c_void,
        );
    }
}

interface! {
    /// A device that says when it is lost. Windows has it since 10 1703.
    ID3D11Device4, ID3D11Device4Vtable: ID3D11Device3, 0x8992ab71_02e6_4b8d_ba48_b056dcda42c4 {
        fn RegisterDeviceRemovedEvent(event: Handle, cookie: *mut u32) -> HResult;
        fn UnregisterDeviceRemoved(cookie: u32);
    }
}

interface! {
    /// Gives the GPU its work.
    ID3D11DeviceContext, ID3D11DeviceContextVtable: ID3D11DeviceChild, 0xc0bfa96c_e089_44fb_8eaf_26f8796190da {
        fn VSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn PSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn PSSetShader(
            pixel_shader: *const ID3D11PixelShader,
            class_instances: *const *const c_void,
            num_class_instances: u32,
        );
        fn PSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn VSSetShader(
            vertex_shader: *const ID3D11VertexShader,
            class_instances: *const *const c_void,
            num_class_instances: u32,
        );
        fn DrawIndexed(index_count: u32, start_index_location: u32, base_vertex_location: i32);
        fn Draw(vertex_count: u32, start_vertex_location: u32);
        fn Map(
            resource: *const ID3D11Resource,
            subresource: u32,
            map_type: u32,
            map_flags: u32,
            mapped_resource: *mut Mapped,
        ) -> HResult;
        fn Unmap(resource: *const ID3D11Resource, subresource: u32);
        fn PSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn IASetInputLayout(input_layout: *const ID3D11InputLayout);
        fn IASetVertexBuffers(
            start_slot: u32,
            num_buffers: u32,
            vertex_buffers: *const *const ID3D11Buffer,
            strides: *const u32,
            offsets: *const u32,
        );
        fn IASetIndexBuffer(index_buffer: *const ID3D11Buffer, format: u32, offset: u32);
        fn DrawIndexedInstanced(
            index_count_per_instance: u32,
            instance_count: u32,
            start_index_location: u32,
            base_vertex_location: i32,
            start_instance_location: u32,
        );
        fn DrawInstanced(
            vertex_count_per_instance: u32,
            instance_count: u32,
            start_vertex_location: u32,
            start_instance_location: u32,
        );
        fn GSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn GSSetShader(shader: *mut c_void, class_instances: *const *const c_void, num_class_instances: u32);
        fn IASetPrimitiveTopology(topology: u32);
        fn VSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn VSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn Begin(query: *const ID3D11Asynchronous);
        fn End(query: *const ID3D11Asynchronous);
        fn GetData(query: *const ID3D11Asynchronous, data: *mut c_void, data_size: u32, get_data_flags: u32) -> HResult;
        fn SetPredication(predicate: *mut c_void, predicate_value: i32);
        fn GSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn GSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn OMSetRenderTargets(
            num_views: u32,
            render_target_views: *const *const ID3D11RenderTargetView,
            depth_stencil_view: *const c_void,
        );
        fn OMSetRenderTargetsAndUnorderedAccessViews(
            num_views: u32,
            render_target_views: *const *const ID3D11RenderTargetView,
            depth_stencil_view: *const c_void,
            uav_start_slot: u32,
            num_uavs: u32,
            unordered_access_views: *const *const c_void,
            uav_initial_counts: *const u32,
        );
        fn OMSetBlendState(blend_state: *const ID3D11BlendState, blend_factor: *const [f32; 4], sample_mask: u32);
        fn OMSetDepthStencilState(depth_stencil_state: *const c_void, stencil_ref: u32);
        fn SOSetTargets(num_buffers: u32, so_targets: *const *const ID3D11Buffer, offsets: *const u32);
        fn DrawAuto();
        fn DrawIndexedInstancedIndirect(buffer_for_args: *const ID3D11Buffer, aligned_byte_offset_for_args: u32);
        fn DrawInstancedIndirect(buffer_for_args: *const ID3D11Buffer, aligned_byte_offset_for_args: u32);
        fn Dispatch(thread_group_count_x: u32, thread_group_count_y: u32, thread_group_count_z: u32);
        fn DispatchIndirect(buffer_for_args: *const ID3D11Buffer, aligned_byte_offset_for_args: u32);
        fn RSSetState(rasterizer_state: *const ID3D11RasterizerState);
        fn RSSetViewports(num_viewports: u32, viewports: *const Viewport);
        fn RSSetScissorRects(num_rects: u32, rects: *const Rect);
        fn CopySubresourceRegion(
            dst_resource: *const ID3D11Resource,
            dst_subresource: u32,
            dst_x: u32,
            dst_y: u32,
            dst_z: u32,
            src_resource: *const ID3D11Resource,
            src_subresource: u32,
            src_box: *const Part,
        );
        fn CopyResource(dst_resource: *const ID3D11Resource, src_resource: *const ID3D11Resource);
        fn UpdateSubresource(
            dst_resource: *const ID3D11Resource,
            dst_subresource: u32,
            dst_box: *const Part,
            src_data: *const c_void,
            src_row_pitch: u32,
            src_depth_pitch: u32,
        );
        fn CopyStructureCount(dst_buffer: *const ID3D11Buffer, dst_aligned_byte_offset: u32, src_view: *mut c_void);
        fn ClearRenderTargetView(render_target_view: *const ID3D11RenderTargetView, color_rgba: *const [f32; 4]);
        fn ClearUnorderedAccessViewUint(unordered_access_view: *mut c_void, values: *const [u32; 4]);
        fn ClearUnorderedAccessViewFloat(unordered_access_view: *mut c_void, values: *const [f32; 4]);
        fn ClearDepthStencilView(
            depth_stencil_view: *const c_void,
            clear_flags: u32,
            depth: f32,
            stencil: u8,
        );
        fn GenerateMips(shader_resource_view: *const ID3D11ShaderResourceView);
        fn SetResourceMinLOD(resource: *const ID3D11Resource, min_lod: f32);
        fn GetResourceMinLOD(resource: *const ID3D11Resource) -> f32;
        fn ResolveSubresource(
            dst_resource: *const ID3D11Resource,
            dst_subresource: u32,
            src_resource: *const ID3D11Resource,
            src_subresource: u32,
            format: u32,
        );
        fn ExecuteCommandList(command_list: *mut c_void, restore_context_state: i32);
        fn HSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn HSSetShader(hull_shader: *mut c_void, class_instances: *const *const c_void, num_class_instances: u32);
        fn HSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn HSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn DSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn DSSetShader(domain_shader: *mut c_void, class_instances: *const *const c_void, num_class_instances: u32);
        fn DSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn DSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn CSSetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *const *const ID3D11ShaderResourceView,
        );
        fn CSSetUnorderedAccessViews(
            start_slot: u32,
            num_uavs: u32,
            unordered_access_views: *const *const c_void,
            uav_initial_counts: *const u32,
        );
        fn CSSetShader(compute_shader: *mut c_void, class_instances: *const *const c_void, num_class_instances: u32);
        fn CSSetSamplers(start_slot: u32, num_samplers: u32, samplers: *const *const ID3D11SamplerState);
        fn CSSetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *const *const ID3D11Buffer);
        fn VSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn PSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn PSGetShader(
            pixel_shader: *mut *mut ID3D11PixelShader,
            class_instances: *mut *mut c_void,
            num_class_instances: *mut u32,
        );
        fn PSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn VSGetShader(
            vertex_shader: *mut *mut ID3D11VertexShader,
            class_instances: *mut *mut c_void,
            num_class_instances: *mut u32,
        );
        fn PSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn IAGetInputLayout(input_layout: *mut *mut ID3D11InputLayout);
        fn IAGetVertexBuffers(
            start_slot: u32,
            num_buffers: u32,
            vertex_buffers: *mut *mut ID3D11Buffer,
            strides: *mut u32,
            offsets: *mut u32,
        );
        fn IAGetIndexBuffer(index_buffer: *mut *mut ID3D11Buffer, format: *mut c_void, offset: *mut u32);
        fn GSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn GSGetShader(
            geometry_shader: *mut *mut c_void,
            class_instances: *mut *mut c_void,
            num_class_instances: *mut u32,
        );
        fn IAGetPrimitiveTopology(topology: *mut u32);
        fn VSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn VSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn GetPredication(predicate: *mut *mut c_void, predicate_value: *mut i32);
        fn GSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn GSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn OMGetRenderTargets(
            num_views: u32,
            render_target_views: *mut *mut ID3D11RenderTargetView,
            depth_stencil_view: *mut *mut c_void,
        );
        fn OMGetRenderTargetsAndUnorderedAccessViews(
            num_views: u32,
            render_target_views: *mut *mut ID3D11RenderTargetView,
            depth_stencil_view: *mut *mut c_void,
            uav_start_slot: u32,
            num_uavs: u32,
            unordered_access_views: *mut *mut c_void,
        );
        fn OMGetBlendState(blend_state: *mut *mut ID3D11BlendState, blend_factor: *mut [f32; 4], sample_mask: *mut u32);
        fn OMGetDepthStencilState(depth_stencil_state: *mut *mut c_void, stencil_ref: *mut u32);
        fn SOGetTargets(num_buffers: u32, so_targets: *mut *mut ID3D11Buffer);
        fn RSGetState(rasterizer_state: *mut *mut ID3D11RasterizerState);
        fn RSGetViewports(num_viewports: *mut u32, viewports: *mut Viewport);
        fn RSGetScissorRects(num_rects: *mut u32, rects: *mut Rect);
        fn HSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn HSGetShader(hull_shader: *mut *mut c_void, class_instances: *mut *mut c_void, num_class_instances: *mut u32);
        fn HSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn HSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn DSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn DSGetShader(
            domain_shader: *mut *mut c_void,
            class_instances: *mut *mut c_void,
            num_class_instances: *mut u32,
        );
        fn DSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn DSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn CSGetShaderResources(
            start_slot: u32,
            num_views: u32,
            shader_resource_views: *mut *mut ID3D11ShaderResourceView,
        );
        fn CSGetUnorderedAccessViews(start_slot: u32, num_uavs: u32, unordered_access_views: *mut *mut c_void);
        fn CSGetShader(
            compute_shader: *mut *mut c_void,
            class_instances: *mut *mut c_void,
            num_class_instances: *mut u32,
        );
        fn CSGetSamplers(start_slot: u32, num_samplers: u32, samplers: *mut *mut ID3D11SamplerState);
        fn CSGetConstantBuffers(start_slot: u32, num_buffers: u32, constant_buffers: *mut *mut ID3D11Buffer);
        fn ClearState();
        fn Flush();
        fn GetType() -> u32;
        fn GetContextFlags() -> u32;
        fn FinishCommandList(restore_deferred_context_state: i32, command_list: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// A context that takes a part of a buffer of constants.
    ID3D11DeviceContext1, ID3D11DeviceContext1Vtable: ID3D11DeviceContext, 0xbb2c6faa_b5fb_4082_8e6b_388b8cfa90e1 {
        fn CopySubresourceRegion1(
            dst_resource: *const ID3D11Resource,
            dst_subresource: u32,
            dst_x: u32,
            dst_y: u32,
            dst_z: u32,
            src_resource: *const ID3D11Resource,
            src_subresource: u32,
            src_box: *const Part,
            copy_flags: u32,
        );
        fn UpdateSubresource1(
            dst_resource: *const ID3D11Resource,
            dst_subresource: u32,
            dst_box: *const Part,
            src_data: *const c_void,
            src_row_pitch: u32,
            src_depth_pitch: u32,
            copy_flags: u32,
        );
        fn DiscardResource(resource: *const ID3D11Resource);
        fn DiscardView(resource_view: *const ID3D11View);
        fn VSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn HSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn DSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn GSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn PSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn CSSetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *const *const ID3D11Buffer,
            first_constant: *const u32,
            num_constants: *const u32,
        );
        fn VSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn HSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn DSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn GSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn PSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn CSGetConstantBuffers1(
            start_slot: u32,
            num_buffers: u32,
            constant_buffers: *mut *mut ID3D11Buffer,
            first_constant: *mut u32,
            num_constants: *mut u32,
        );
        fn SwapDeviceContextState(state: *mut c_void, previous_state: *mut *mut c_void);
        fn ClearView(view: *const ID3D11View, color: *const [f32; 4], rect: *const Rect, num_rects: u32);
        fn DiscardView1(resource_view: *const ID3D11View, rects: *const Rect, num_rects: u32);
    }
}

#[cfg(test)]
mod tests;
