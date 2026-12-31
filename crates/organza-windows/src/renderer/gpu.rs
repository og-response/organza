//! The device: how it is found, and the few ways the crate makes, writes and
//! reads its memory. Every size is checked here, so the callers need no `unsafe`.

use std::ops::Deref;
use std::{io, ptr};

use crate::sys::Handle;
use crate::sys::com::{Com, Interface};
use crate::sys::d3d::*;
use crate::sys::win32::{INFINITE, WaitForSingleObject};

/// The feature levels a device is asked for, best first. The shaders need the last.
const LEVELS: [u32; 3] = [FEATURE_LEVEL_11_1, FEATURE_LEVEL_11_0, FEATURE_LEVEL_10_0];

/// The device and the context that gives it its work. A clone is the same device.
///
/// The device is made for one thread, which is the one that holds this: an
/// interface is not `Send`.
#[derive(Clone)]
pub struct Gpu {
    pub device: Com<ID3D11Device>,
    pub context: Com<ID3D11DeviceContext>,
    /// Whether the CPU shades the pixels: the system has no GPU, or was asked for none.
    pub software: bool,
    /// The largest side of a texture, in pixels.
    pub largest: usize,
}

/// An object of the kernel that is waited for.
pub struct Signal(pub Handle);

impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: the handle was given to this, which closes it once.
        unsafe { CloseHandle(self.0) };
    }
}

/// What the system signals once when a device is lost.
pub struct Loss {
    event: Signal,
    device: Com<ID3D11Device4>,
    cookie: u32,
}

impl Loss {
    pub fn event(&self) -> Handle {
        self.event.0
    }
}

impl Drop for Loss {
    fn drop(&mut self) {
        // SAFETY: the device gave the number. After this it does not signal the event, which closes next.
        unsafe { self.device.UnregisterDeviceRemoved(self.cookie) };
    }
}

/// Memory for instances or constants.
pub struct Buffer {
    raw: Com<ID3D11Buffer>,
    /// The size in bytes.
    pub size: usize,
}

/// A flat texture.
pub struct Texture {
    raw: Com<ID3D11Texture2D>,
    pub width: usize,
    pub height: usize,
    format: Format,
}

/// What a pixel of a texture is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    /// One byte.
    Mask,
    /// Red, green, blue and alpha.
    Rgba,
    /// Blue, green, red and alpha: what a window shows.
    Bgra,
}

impl Format {
    fn id(self) -> u32 {
        match self {
            Format::Mask => FORMAT_R8_UNORM,
            Format::Rgba => FORMAT_R8G8B8A8_UNORM,
            Format::Bgra => FORMAT_B8G8R8A8_UNORM,
        }
    }

    /// The bytes of a pixel.
    pub fn bytes(self) -> usize {
        if self == Format::Mask { 1 } else { 4 }
    }
}

/// A type of numbers only, with no gaps between its fields.
///
/// # Safety
///
/// Every byte of a value is set.
pub unsafe trait Plain: Copy {}

// SAFETY: a number.
unsafe impl Plain for u8 {}
// SAFETY: a number.
unsafe impl Plain for u32 {}
// SAFETY: four numbers.
unsafe impl Plain for [f32; 4] {}
// SAFETY: 12 floats and 4 more fields of 4 bytes, with the layout of C: no gaps.
unsafe impl Plain for organza::scene::Instance {}

/// The bytes of `values`.
fn bytes_of<T: Plain>(values: &[T]) -> &[u8] {
    // SAFETY: a `Plain` has no byte that is not set, and any byte may be read.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

impl Gpu {
    /// The GPU that the system picks for the app, or with `software` the
    /// system's rasterizer. Without a usable GPU it is the rasterizer too.
    ///
    /// A frame is a few calls, and to hand them to a thread of the driver costs more than they do: with
    /// none a frame takes a fifth to a third less of the CPU, and the driver keeps less memory. The
    /// rasterizer shades its pixels on such threads, so it is made with them, also
    /// when the system gives it in place of a GPU.
    pub fn new(software: bool) -> io::Result<Gpu> {
        if !software
            && let Ok(gpu) = Gpu::on(DRIVER_HARDWARE, CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS)
            && !gpu.software
        {
            return Ok(gpu);
        }
        Gpu::on(DRIVER_WARP, 0)
    }

    fn on(driver: u32, flags: u32) -> io::Result<Gpu> {
        let (mut level, mut context) = (0, ptr::null_mut());
        // SAFETY: the levels are as many as said, and a call that succeeds has written both interfaces.
        let device = unsafe {
            Com::made("D3D11CreateDevice", |device| {
                D3D11CreateDevice(
                    ptr::null(),
                    driver,
                    ptr::null_mut(),
                    CREATE_DEVICE_SINGLETHREADED | flags,
                    LEVELS.as_ptr(),
                    LEVELS.len() as u32,
                    SDK_VERSION,
                    device,
                    &mut level,
                    &mut context,
                )
            })
        }?;
        // SAFETY: the call above gave the context to its caller.
        let context =
            unsafe { Com::from_raw(context) }.ok_or_else(|| io::Error::other("a device without a context"))?;
        let largest = if level >= FEATURE_LEVEL_11_0 { 16_384 } else { 8_192 };
        let software = driver == DRIVER_WARP || is_software(&adapter(&device)?.1);
        Ok(Gpu { device, context, software, largest })
    }

    /// Whether the device is gone, with all that it made.
    pub fn is_lost(&self) -> bool {
        // SAFETY: the call takes nothing.
        unsafe { self.device.GetDeviceRemovedReason() }.0 < 0
    }

    /// What is signalled when the device is lost, at once if it is already. `None` when the system cannot say so.
    pub fn loss(&self) -> Option<Loss> {
        let device = self.device.cast::<ID3D11Device4>().ok()?;
        // SAFETY: an event with no name, for one wait. The device has it until `Loss` takes it back.
        unsafe {
            let event = Signal(CreateEventW(ptr::null(), 0, 0, ptr::null()));
            let mut cookie = 0;
            let known =
                !event.0.is_null() && device.RegisterDeviceRemovedEvent(event.0, &mut cookie).ok("event").is_ok();
            known.then_some(Loss { event, device, cookie })
        }
    }

    /// An error unless the largest texture holds `width` by `height` pixels.
    pub fn check_size(&self, (width, height): (usize, usize)) -> io::Result<()> {
        let largest = self.largest;
        if width <= largest && height <= largest {
            return Ok(());
        }
        let message = format!("{width} by {height} is larger than the largest texture, {largest} by {largest}");
        Err(io::Error::new(io::ErrorKind::InvalidInput, message))
    }

    /// The vertex shader of `code`, which the compiler made.
    pub fn vertex_shader(&self, code: &'static [u8]) -> io::Result<Com<ID3D11VertexShader>> {
        // SAFETY: the bytecode is as long as said.
        let made = unsafe {
            Com::made("CreateVertexShader", |out| {
                self.device.CreateVertexShader(code.as_ptr().cast(), code.len(), ptr::null_mut(), out)
            })
        };
        Ok(made?)
    }

    /// The pixel shader of `code`, which the compiler made.
    pub fn pixel_shader(&self, code: &'static [u8]) -> io::Result<Com<ID3D11PixelShader>> {
        // SAFETY: as above.
        let made = unsafe {
            Com::made("CreatePixelShader", |out| {
                self.device.CreatePixelShader(code.as_ptr().cast(), code.len(), ptr::null_mut(), out)
            })
        };
        Ok(made?)
    }

    /// A buffer of `size` bytes that shaders read as `bind` says, written in parts with [`Gpu::write`].
    pub fn buffer(&self, size: usize, bind: u32) -> io::Result<Buffer> {
        self.make_buffer(BufferDesc { size: size as u32, usage: USAGE_DEFAULT, bind, ..Default::default() }, None)
    }

    /// A buffer that holds `values` for ever.
    pub fn fixed_buffer<T: Plain>(&self, values: &[T], bind: u32) -> io::Result<Buffer> {
        let bytes = bytes_of(values);
        let desc = BufferDesc { size: bytes.len() as u32, usage: USAGE_IMMUTABLE, bind, ..Default::default() };
        self.make_buffer(desc, Some(bytes))
    }

    /// A buffer of `size` bytes that is written whole with [`Gpu::replace`].
    pub fn dynamic_buffer(&self, size: usize, bind: u32) -> io::Result<Buffer> {
        let desc = BufferDesc { size: size as u32, usage: USAGE_DYNAMIC, bind, ..Default::default() };
        self.make_buffer(BufferDesc { cpu_access: CPU_ACCESS_WRITE, ..desc }, None)
    }

    fn make_buffer(&self, desc: BufferDesc, bytes: Option<&[u8]>) -> io::Result<Buffer> {
        let initial = bytes.map(|b| Initial { bytes: b.as_ptr().cast(), row: 0, slice: 0 });
        let initial = initial.as_ref().map_or(ptr::null(), ptr::from_ref);
        // SAFETY: the initial bytes, if any, are as many as the size.
        let raw = unsafe { Com::made("CreateBuffer", |out| self.device.CreateBuffer(&desc, initial, out)) }?;
        Ok(Buffer { raw, size: desc.size as usize })
    }

    /// Writes `values` into a [`Gpu::buffer`] from its byte `at` on. The GPU's work so far still
    /// reads what was there. Panics when they do not fit.
    pub fn write<T: Plain>(&self, buffer: &Buffer, at: usize, values: &[T]) {
        let bytes = bytes_of(values);
        assert!(at + bytes.len() <= buffer.size, "a write past the end of a buffer");
        if bytes.is_empty() {
            return;
        }
        let part = Part::flat(at as u32, 0, bytes.len() as u32, 1);
        // SAFETY: the part lies in the buffer and is as long as the bytes.
        unsafe { self.context.UpdateSubresource(resource(&buffer.raw), 0, &part, bytes.as_ptr().cast(), 0, 0) };
    }

    /// Puts `values` in place of all that a [`Gpu::dynamic_buffer`] holds. Panics when they do not fit.
    pub fn replace<T: Plain>(&self, buffer: &Buffer, values: &[T]) -> io::Result<()> {
        let bytes = bytes_of(values);
        assert!(bytes.len() <= buffer.size, "a write past the end of a buffer");
        let mut mapped = Mapped { bytes: ptr::null_mut(), row: 0, slice: 0 };
        // SAFETY: the call writes where the buffer is mapped, and refuses one that is not dynamic.
        unsafe { self.context.Map(resource(&buffer.raw), 0, MAP_WRITE_DISCARD, 0, &mut mapped) }.ok("Map")?;
        // SAFETY: the mapped memory is as large as the buffer until it is unmapped.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.bytes.cast(), bytes.len());
            self.context.Unmap(resource(&buffer.raw), 0);
        }
        Ok(())
    }

    /// A texture of `width` by `height` pixels that is used as `bind` says.
    pub fn texture(&self, width: usize, height: usize, format: Format, bind: u32) -> io::Result<Texture> {
        self.make_texture(width, height, format, (USAGE_DEFAULT, bind, 0), None)
    }

    /// A texture for the shaders that holds `pixels`, rows packed, for ever.
    pub fn fixed_texture(&self, width: usize, height: usize, format: Format, pixels: &[u8]) -> io::Result<Texture> {
        if width.checked_mul(height).and_then(|n| n.checked_mul(format.bytes())) != Some(pixels.len()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the pixels do not match the size"));
        }
        self.make_texture(width, height, format, (USAGE_IMMUTABLE, BIND_SHADER_RESOURCE, 0), Some(pixels))
    }

    fn make_texture(
        &self,
        width: usize,
        height: usize,
        format: Format,
        (usage, bind, cpu_access): (u32, u32, u32),
        pixels: Option<&[u8]>,
    ) -> io::Result<Texture> {
        let desc = TextureDesc {
            width: width as u32,
            height: height as u32,
            mips: 1,
            layers: 1,
            format: format.id(),
            samples: ONE_SAMPLE,
            usage,
            bind,
            cpu_access,
            misc: 0,
        };
        let row = (width * format.bytes()) as u32;
        let initial = pixels.map(|b| Initial { bytes: b.as_ptr().cast(), row, slice: 0 });
        let initial = initial.as_ref().map_or(ptr::null(), ptr::from_ref);
        // SAFETY: the initial pixels, if any, are as many as the size says: `fixed_texture` checked them.
        let raw = unsafe { Com::made("CreateTexture2D", |out| self.device.CreateTexture2D(&desc, initial, out)) }?;
        Ok(Texture { raw, width, height, format })
    }

    /// Writes `h` packed rows of `w` pixels to a [`Gpu::texture`] at (x, y). Panics when they do not
    /// fit or are fewer.
    pub fn write_pixels(&self, texture: &Texture, [x, y, w, h]: [usize; 4], pixels: &[u8]) {
        let row = w * texture.format.bytes();
        assert!(x + w <= texture.width && y + h <= texture.height, "a write outside of a texture");
        assert!(pixels.len() >= row * h, "fewer pixels than the rectangle has");
        if w == 0 || h == 0 {
            return;
        }
        let part = Part::flat(x as u32, y as u32, w as u32, h as u32);
        let (to, from) = (resource(&texture.raw), pixels.as_ptr().cast());
        // SAFETY: the part lies in the texture, and there are as many pixels as it has.
        unsafe { self.context.UpdateSubresource(to, 0, &part, from, row as u32, 0) };
    }

    /// Copies the rectangle [x, y, w, h] of `from` to the place [left, top] of `to`, another texture of the same format.
    /// Panics when it does not lie in both.
    pub fn copy(&self, from: &Texture, [x, y, w, h]: [usize; 4], to: &Texture, [left, top]: [usize; 2]) {
        assert!(x + w <= from.width && y + h <= from.height && left + w <= to.width && top + h <= to.height);
        assert_eq!(from.format, to.format);
        let part = Part::flat(x as u32, y as u32, w as u32, h as u32);
        let (to, from) = (resource(&to.raw), resource(&from.raw));
        // SAFETY: the part lies in both textures, which are of one format and of this device.
        unsafe { self.context.CopySubresourceRegion(to, 0, left as u32, top as u32, 0, from, 0, &part) };
    }

    /// `texture` as a shader reads it.
    pub fn view(&self, texture: &Texture) -> io::Result<Com<ID3D11ShaderResourceView>> {
        self.make_view(resource(&texture.raw), ptr::null())
    }

    /// `buffer` as a shader reads it: groups of four floats.
    pub fn floats(&self, buffer: &Buffer) -> io::Result<Com<ID3D11ShaderResourceView>> {
        let desc = ReadViewDesc {
            format: FORMAT_R32G32B32A32_FLOAT,
            dimension: DIMENSION_BUFFER,
            count: (buffer.size / 16) as u32,
            ..Default::default()
        };
        self.make_view(resource(&buffer.raw), &desc)
    }

    fn make_view(
        &self,
        of: *const ID3D11Resource,
        desc: *const ReadViewDesc,
    ) -> io::Result<Com<ID3D11ShaderResourceView>> {
        // SAFETY: the resource is alive, and the description null or whole.
        let made =
            unsafe { Com::made("CreateShaderResourceView", |out| self.device.CreateShaderResourceView(of, desc, out)) };
        Ok(made?)
    }

    /// `texture` as what is drawn into.
    pub fn target(&self, texture: &Texture) -> io::Result<Com<ID3D11RenderTargetView>> {
        self.target_of(&texture.raw)
    }

    /// The same for a texture that this module did not make: a buffer of a window.
    pub fn target_of(&self, texture: &Com<ID3D11Texture2D>) -> io::Result<Com<ID3D11RenderTargetView>> {
        // SAFETY: the texture is alive, and no description takes it as it is.
        let made = unsafe {
            Com::made("CreateRenderTargetView", |out| {
                self.device.CreateRenderTargetView(resource(texture), ptr::null(), out)
            })
        };
        Ok(made?)
    }

    /// Fills a target with one colour: red, green, blue and alpha, from 0 to 1.
    pub fn clear(&self, target: &Com<ID3D11RenderTargetView>, colour: [f32; 4]) {
        // SAFETY: the view is of this device.
        unsafe { self.context.ClearRenderTargetView(target.as_ptr(), &colour) };
    }

    /// The bytes of the rectangle [x, y, w, h] of `texture`: rows packed, top first.
    pub fn read(&self, texture: &Texture, [x, y, w, h]: [usize; 4]) -> io::Result<Vec<u8>> {
        let staging = self.make_texture(w, h, texture.format, (USAGE_STAGING, 0, CPU_ACCESS_READ), None)?;
        self.copy(texture, [x, y, w, h], &staging, [0, 0]);
        let mut mapped = Mapped { bytes: ptr::null_mut(), row: 0, slice: 0 };
        // SAFETY: the call writes where the texture is mapped, once the GPU has made the copy.
        unsafe { self.context.Map(resource(&staging.raw), 0, MAP_READ, 0, &mut mapped) }.ok("Map")?;
        let row = w * texture.format.bytes();
        let mut bytes = Vec::with_capacity(row * h);
        for at in 0..h {
            // SAFETY: the mapped memory has `h` rows of `row` bytes, each `mapped.row` after the last.
            bytes.extend_from_slice(unsafe {
                std::slice::from_raw_parts(mapped.bytes.cast::<u8>().add(at * mapped.row as usize), row)
            });
        }
        // SAFETY: it was mapped above, and nothing points into it any more.
        unsafe { self.context.Unmap(resource(&staging.raw), 0) };
        Ok(bytes)
    }

    /// Waits until the GPU has done all that it was given. An error when it did not, as the device was lost.
    pub fn finish(&self) -> io::Result<()> {
        let device = self.device.cast::<IDXGIDevice2>()?;
        // SAFETY: an event with no name, which this closes after the wait. The device
        // signals it once, also when it is lost, and does so before the wait ends.
        unsafe {
            let done = Signal(CreateEventW(ptr::null(), 0, 0, ptr::null()));
            if done.0.is_null() {
                return Err(io::Error::last_os_error());
            }
            device.EnqueueSetEvent(done.0).ok("EnqueueSetEvent")?;
            WaitForSingleObject(done.0, INFINITE);
            Ok(self.device.GetDeviceRemovedReason().ok("GetDeviceRemovedReason")?)
        }
    }

    /// Gives back what the driver keeps for work to come, and what was dropped but not freed yet.
    pub fn trim(&self) {
        // SAFETY: neither call takes anything. The first ends every use of what was dropped.
        unsafe { self.context.Flush() };
        if let Ok(device) = self.device.cast::<IDXGIDevice3>() {
            // SAFETY: as above.
            unsafe { device.Trim() };
        }
    }
}

impl Texture {
    /// A buffer of a window, to read or to fill.
    pub fn of_window(raw: Com<ID3D11Texture2D>) -> Texture {
        // SAFETY: a description is numbers only, for which zero is a value, and the call writes it.
        let desc = unsafe {
            let mut desc: TextureDesc = std::mem::zeroed();
            raw.GetDesc(&mut desc);
            desc
        };
        Texture { raw, width: desc.width as usize, height: desc.height as usize, format: Format::Bgra }
    }
}

impl Buffer {
    /// The pointer that the context takes.
    pub fn as_ptr(&self) -> *const ID3D11Buffer {
        self.raw.as_ptr()
    }
}

/// Whether an adapter is software: one that says so, or Microsoft's, which
/// the system gives in place of a GPU when there is none.
fn is_software(desc: &AdapterDesc) -> bool {
    desc.flags & ADAPTER_FLAG_SOFTWARE != 0 || (desc.vendor, desc.device) == (0x1414, 0x8c)
}

/// The adapter of `device`, and what it is.
pub fn adapter(device: &Com<ID3D11Device>) -> io::Result<(Com<IDXGIAdapter1>, AdapterDesc)> {
    let dxgi = device.cast::<IDXGIDevice>()?;
    // SAFETY: the call writes the adapter.
    let adapter = unsafe { Com::made("GetAdapter", |out| dxgi.GetAdapter(out)) }?.cast::<IDXGIAdapter1>()?;
    let mut desc = AdapterDesc::default();
    // SAFETY: the call writes the description.
    unsafe { adapter.GetDesc1(&mut desc) }.ok("GetDesc1")?;
    Ok((adapter, desc))
}

/// A buffer or a texture as the resource it is.
fn resource<T: Interface + Deref<Target = ID3D11Resource>>(of: &Com<T>) -> *const ID3D11Resource {
    let of: &T = of;
    ptr::from_ref::<ID3D11Resource>(of)
}
