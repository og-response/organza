//! Calls into the system through every interface that is declared, by a method as near to the
//! end of its table as there is one that can be asked, and sizes of what it reads.

use std::mem::{offset_of, size_of};
use std::ptr;

use super::*;
use crate::sys::com::{Com, Failed, Interface};

type Answer<T = ()> = Result<T, Failed>;

/// A software device, which is alike on every machine, and its context.
fn device() -> Answer<(Com<ID3D11Device>, Com<ID3D11DeviceContext>)> {
    let mut context = ptr::null_mut();
    let level = FEATURE_LEVEL_11_0;
    // SAFETY: one level is given, and a call that succeeds writes both interfaces.
    unsafe {
        let device = Com::made("D3D11CreateDevice", |device| {
            let (none, flags) = (ptr::null_mut(), CREATE_DEVICE_SINGLETHREADED);
            let (adapter, got) = (ptr::null(), ptr::null_mut());
            D3D11CreateDevice(adapter, DRIVER_WARP, none, flags, &level, 1, SDK_VERSION, device, got, &mut context)
        })?;
        Ok((device, Com::from_raw(context).expect("a context")))
    }
}

/// A texture of 4 by 2 pixels that is drawn into and read by shaders.
fn texture(device: &ID3D11Device) -> Answer<Com<ID3D11Texture2D>> {
    let desc = TextureDesc {
        width: 4,
        height: 2,
        mips: 1,
        layers: 1,
        format: FORMAT_B8G8R8A8_UNORM,
        samples: ONE_SAMPLE,
        usage: USAGE_DEFAULT,
        bind: BIND_RENDER_TARGET | BIND_SHADER_RESOURCE,
        cpu_access: 0,
        misc: 0,
    };
    // SAFETY: the description is whole.
    unsafe { Com::made("CreateTexture2D", |out| device.CreateTexture2D(&desc, ptr::null(), out)) }
}

#[test]
fn a_tree_of_the_compositor_takes_pictures() -> Answer {
    use crate::sys::dcomp::*;
    let dxgi = device()?.0.cast::<IDXGIDevice>()?;
    // SAFETY: each call writes the interface that is asked for, and the visuals live until the end.
    unsafe {
        let device = Com::<IDCompositionDevice>::made("DCompositionCreateDevice", |out| {
            DCompositionCreateDevice(&raw const *dxgi, &IDCompositionDevice::IID, out.cast())
        })?;
        let visual = || Com::<IDCompositionVisual>::made("CreateVisual", |out| device.CreateVisual(out));
        let (above, below) = (visual()?, visual()?);
        below.AddVisual(&raw const *above, 1, ptr::null()).ok("AddVisual")?;
        below.SetOffsetX(2.).ok("SetOffsetX")?;
        below.SetCompositeMode(0).ok("SetCompositeMode")?;
        below.RemoveAllVisuals().ok("RemoveAllVisuals")?;
        device.Commit().ok("Commit")
    }
}

#[test]
fn the_structs_are_as_large_as_the_systems_compiler_makes_them() {
    let sizes = [
        size_of::<BufferDesc>(),
        size_of::<TextureDesc>(),
        size_of::<Initial>(),
        size_of::<ReadViewDesc>(),
        size_of::<FieldDesc>(),
        size_of::<TargetBlend>(),
        size_of::<BlendDesc>(),
        size_of::<RasterizerDesc>(),
        size_of::<SamplerDesc>(),
        size_of::<QueryDesc>(),
        size_of::<Mapped>(),
        size_of::<Viewport>(),
        size_of::<Rect>(),
        size_of::<Part>(),
        size_of::<SwapChainDesc>(),
        size_of::<PresentParameters>(),
        size_of::<AdapterDesc>(),
    ];
    assert_eq!(sizes, [24, 44, 16, 24, 32, 32, 264, 40, 52, 8, 16, 24, 16, 24, 48, 32, 312]);
    assert_eq!((offset_of!(ReadViewDesc, first), offset_of!(FieldDesc, rate)), (8, 28));
    assert_eq!((offset_of!(SamplerDesc, border), offset_of!(SwapChainDesc, usage)), (28, 24));
    assert_eq!(offset_of!(AdapterDesc, flags), 304);
}

#[test]
fn a_device_and_its_adapter_answer_through_every_interface() -> Answer {
    let (device, context) = device()?;
    // SAFETY: every pointer given is to a local of the type asked for, or null where nothing is wanted.
    unsafe {
        assert_eq!((device.GetCreationFlags(), device.GetExceptionMode()), (CREATE_DEVICE_SINGLETHREADED, 0));
        assert_eq!((device.GetFeatureLevel(), device.GetDeviceRemovedReason()), (FEATURE_LEVEL_11_0, HResult::OK));
        let mut same = ptr::null_mut();
        device.GetImmediateContext(&mut same);
        assert_eq!(Com::from_raw(same).expect("a context").as_ptr(), context.as_ptr());

        let newest = device.cast::<ID3D11Device4>()?;
        let mut levels = 0;
        newest.CheckMultisampleQualityLevels1(FORMAT_B8G8R8A8_UNORM, 1, 0, &mut levels).ok("levels")?;
        assert_eq!(levels, 1, "one sample is always there");
        let mut cookie = 0;
        assert!(newest.RegisterDeviceRemovedEvent(ptr::null_mut(), &mut cookie).0 < 0, "no event was given");

        let dxgi = device.cast::<IDXGIDevice3>()?;
        dxgi.Trim();
        let second: &IDXGIDevice2 = &dxgi;
        assert!(second.EnqueueSetEvent(ptr::null_mut()).0 < 0, "no event was given");
        let first: &IDXGIDevice1 = second;
        let mut latency = 0;
        first.GetMaximumFrameLatency(&mut latency).ok("GetMaximumFrameLatency")?;
        assert_eq!(latency, 3, "what the system starts with");
        let plain: &IDXGIDevice = first;
        let mut priority = 1;
        plain.GetGPUThreadPriority(&mut priority).ok("GetGPUThreadPriority")?;
        assert_eq!(priority, 0);

        let adapter = Com::made("GetAdapter", |out| plain.GetAdapter(out))?;
        let mut version = 0_i64;
        let asked = adapter.CheckInterfaceSupport(&IDXGIDevice::IID, (&raw mut version).cast());
        asked.ok("CheckInterfaceSupport")?;
        let mut desc = AdapterDesc::default();
        adapter.cast::<IDXGIAdapter1>()?.GetDesc1(&mut desc).ok("GetDesc1")?;
        assert_eq!((desc.vendor, desc.device), (0x1414, 0x8c), "Microsoft's rasterizer");

        let object: &IDXGIObject = &adapter;
        let factory = Com::<IDXGIFactory2>::made("GetParent", |out| object.GetParent(&IDXGIFactory2::IID, out.cast()))?;
        assert_eq!(factory.IsCurrent(), 1);
        let mut window = ptr::null_mut();
        factory.GetWindowAssociation(&mut window).ok("GetWindowAssociation")?;
        assert!(window.is_null());
    }
    Ok(())
}

#[test]
fn a_swap_chain_answers_through_every_interface() -> Answer {
    let (device, _context) = device()?;
    let desc = SwapChainDesc {
        width: 64,
        height: 32,
        format: FORMAT_B8G8R8A8_UNORM,
        stereo: 0,
        samples: ONE_SAMPLE,
        usage: USAGE_RENDER_TARGET_OUTPUT,
        buffers: 2,
        // A swap chain with no window can only stretch.
        scaling: 0,
        effect: SWAP_EFFECT_FLIP_SEQUENTIAL,
        alpha: ALPHA_MODE_IGNORE,
        flags: 0,
    };
    // SAFETY: the description is whole, and every pointer is to a local of the type asked for.
    unsafe {
        let dxgi = device.cast::<IDXGIDevice>()?;
        let adapter = Com::made("GetAdapter", |out| dxgi.GetAdapter(out))?;
        let factory =
            Com::<IDXGIFactory2>::made("GetParent", |out| adapter.GetParent(&IDXGIFactory2::IID, out.cast()))?;
        // The last method of the factory.
        let chain = Com::made("CreateSwapChainForComposition", |out| {
            factory.CreateSwapChainForComposition(&raw const **device, &desc, ptr::null_mut(), out)
        })?;
        let mut rotation = 0_u32;
        chain.GetRotation((&raw mut rotation).cast()).ok("GetRotation")?;
        assert_eq!(rotation, 1, "turned by nothing");
        let mut shown = 9;
        chain.GetLastPresentCount(&mut shown).ok("GetLastPresentCount")?;
        assert_eq!(shown, 0);
        let second = chain.cast::<IDXGISwapChain2>()?;
        let mut matrix = [9_f32; 6];
        second.GetMatrixTransform(matrix.as_mut_ptr().cast()).ok("GetMatrixTransform")?;
        assert_eq!(matrix, [1., 0., 0., 1., 0., 0.]);
        let part: &IDXGIDeviceSubObject = &chain;
        let owner = Com::<ID3D11Device>::made("GetDevice", |out| part.GetDevice(&ID3D11Device::IID, out.cast()))?;
        assert_eq!(owner.as_ptr(), device.as_ptr());
    }
    Ok(())
}

#[test]
fn a_context_clears_a_rectangle_and_copies_it_to_the_cpu() -> Answer {
    let (device, context) = device()?;
    let texture = texture(&device)?;
    // SAFETY: the resources are of the device, and the pointers to locals of the types asked for.
    unsafe {
        let resource: *const ID3D11Resource = &raw const **texture;
        let made = |out| device.CreateRenderTargetView(resource, ptr::null(), out);
        let target = Com::made("CreateRenderTargetView", made)?;
        context.ClearRenderTargetView(target.as_ptr(), &[0., 0., 0., 1.]);
        let later = context.cast::<ID3D11DeviceContext1>()?;
        let view: *const ID3D11View = &raw const **target;
        later.ClearView(view, &[1., 0., 0., 1.], &Rect { left: 1, top: 0, right: 3, bottom: 1 }, 1);
        assert_eq!((context.GetType(), context.GetContextFlags()), (0, 0), "the context that runs at once");

        let mut desc = std::mem::zeroed::<TextureDesc>();
        texture.GetDesc(&mut desc);
        assert_eq!((desc.width, desc.height, desc.samples), (4, 2, ONE_SAMPLE));
        let staging = TextureDesc { usage: USAGE_STAGING, bind: 0, cpu_access: CPU_ACCESS_READ, ..desc };
        let staging = Com::made("CreateTexture2D", |out| device.CreateTexture2D(&staging, ptr::null(), out))?;
        let to: *const ID3D11Resource = &raw const **staging;
        context.CopySubresourceRegion(to, 0, 0, 0, 0, resource, 0, &Part::flat(0, 0, 4, 2));
        let mut mapped = Mapped { bytes: ptr::null_mut(), row: 0, slice: 0 };
        context.Map(to, 0, MAP_READ, 0, &mut mapped).ok("Map")?;
        let row = |y: usize| *mapped.bytes.cast::<u8>().add(y * mapped.row as usize).cast::<[[u8; 4]; 4]>();
        let (black, red) = ([0, 0, 0, 255], [0, 0, 255, 255]);
        assert_eq!((row(0), row(1)), ([black, red, red, black], [black; 4]));
        context.Unmap(to, 0);
    }
    Ok(())
}

#[test]
fn what_a_device_makes_says_what_it_was_made_as() -> Answer {
    let (device, _context) = device()?;
    let texture = texture(&device)?;
    // SAFETY: the descriptions are whole, and the pointers to locals of the types asked for.
    unsafe {
        let child: &ID3D11DeviceChild = &texture;
        let mut owner = ptr::null_mut();
        child.GetDevice(&mut owner);
        assert_eq!(Com::from_raw(owner).expect("a device").as_ptr(), device.as_ptr());
        assert_eq!(child.SetPrivateDataInterface(&ID3D11Device::IID, &raw const **device), HResult::OK);
        assert_eq!(texture.GetEvictionPriority(), 0x7800_0000, "what a resource starts with");

        let resource: *const ID3D11Resource = &raw const **texture;
        let made = |out| device.CreateShaderResourceView(resource, ptr::null(), out);
        let view = Com::made("CreateShaderResourceView", made)?;
        let mut read = ReadViewDesc::default();
        view.GetDesc(&mut read);
        assert_eq!((read.format, read.dimension, read.count), (FORMAT_B8G8R8A8_UNORM, 4, 1), "one flat level");
        let mut of = ptr::null_mut();
        view.GetResource(&mut of);
        assert_eq!(Com::from_raw(of).expect("a texture").as_ptr().cast_const(), resource);
        let made = |out| device.CreateRenderTargetView(resource, ptr::null(), out);
        let mut drawn = [0_u32; 5];
        Com::made("CreateRenderTargetView", made)?.GetDesc(drawn.as_mut_ptr().cast());
        assert_eq!(drawn[..2], [FORMAT_B8G8R8A8_UNORM, 4]);

        let desc = BufferDesc { size: 64, usage: USAGE_DYNAMIC, bind: BIND_VERTEX_BUFFER, ..Default::default() };
        let desc = BufferDesc { cpu_access: CPU_ACCESS_WRITE, ..desc };
        let buffer = Com::made("CreateBuffer", |out| device.CreateBuffer(&desc, ptr::null(), out))?;
        let mut got = BufferDesc::default();
        buffer.GetDesc(&mut got);
        assert_eq!((got.size, got.usage, got.bind, got.cpu_access), (64, desc.usage, desc.bind, desc.cpu_access));

        let mut desc = BlendDesc::default();
        let one = TargetBlend {
            enable: 1,
            source: BLEND_ONE,
            target: BLEND_INV_SRC_ALPHA,
            op: BLEND_OP_ADD,
            ..desc.targets[0]
        };
        desc.targets[0] = TargetBlend { source_alpha: 2, target_alpha: 6, op_alpha: 1, write: 7, ..one };
        let mut got = BlendDesc::default();
        Com::made("CreateBlendState", |out| device.CreateBlendState(&desc, out))?.GetDesc(&mut got);
        assert_eq!((got.targets[0].target, got.targets[0].write), (BLEND_INV_SRC_ALPHA, 7));

        let desc = RasterizerDesc { fill: FILL_SOLID, cull: CULL_NONE, scissor: 1, ..Default::default() };
        let mut got = RasterizerDesc::default();
        Com::made("CreateRasterizerState", |out| device.CreateRasterizerState(&desc, out))?.GetDesc(&mut got);
        assert_eq!((got.fill, got.cull, got.scissor), (FILL_SOLID, CULL_NONE, 1));

        let sampler = SamplerDesc { filter: FILTER_LINEAR, address: [ADDRESS_CLAMP; 3], ..Default::default() };
        let desc = SamplerDesc { max_anisotropy: 1, comparison: COMPARISON_NEVER, max_lod: 5., ..sampler };
        let mut got = SamplerDesc::default();
        Com::made("CreateSamplerState", |out| device.CreateSamplerState(&desc, out))?.GetDesc(&mut got);
        assert_eq!((got.filter, got.address, got.max_lod), (FILTER_LINEAR, [ADDRESS_CLAMP; 3], 5.));

        let desc = QueryDesc { query: QUERY_EVENT, misc: 0 };
        let query = Com::made("CreateQuery", |out| device.CreateQuery(&desc, out))?;
        let mut got = QueryDesc { query: 9, misc: 9 };
        query.GetDesc(&mut got);
        assert_eq!((got.query, got.misc, query.GetDataSize()), (QUERY_EVENT, 0, 4));
    }
    Ok(())
}
