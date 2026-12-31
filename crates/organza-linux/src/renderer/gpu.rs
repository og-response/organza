//! The device: how it is found, and the few ways the crate makes, writes and
//! reads its memory. Every size is checked here, so the callers need no `unsafe`.
//!
//! One piece of work is under way at a time. Whatever the CPU writes, reads or
//! gives back waits until the GPU has done it, so nothing changes under a frame
//! that is still being drawn.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::{io, ptr, slice};

use organza::scene::Instance as Shape;
use organza_shell::layers::{self, INSTANCE_SIZE};
use organza_shell::ranges::Ranges;

use crate::sys::vulkan::{self as vk, Failed, kind};

/// The size of the memory that small textures share. A larger one gets its own.
const BLOCK: u64 = 1 << 20;
const SMALL: u64 = BLOCK / 4;

/// The device and what gives it work. A clone is the same device.
#[derive(Clone)]
pub struct Gpu(Rc<Device>);

struct Device {
    raw: vk::Device,
    table: vk::DeviceTable,
    queue: vk::Queue,
    memory: vk::MemoryProperties,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    /// Signalled when the GPU has done the work it was given last.
    done: vk::Fence,
    busy: Cell<bool>,
    lost: Cell<bool>,
    blocks: RefCell<Vec<Option<Block>>>,
    software: bool,
    largest: usize,
    /// Dropped before the instance, and after what the device made for it.
    window: Option<Surface>,
    /// Dropped last: the device is made by it.
    _instance: Instance,
}

/// The window that a device shows pictures in.
struct Surface {
    raw: vk::Surface,
    table: vk::SurfaceTable,
    instance: vk::Instance,
    /// What the window is shown by.
    gpu: vk::PhysicalDevice,
    screen: vk::ScreenTable,
}

struct Instance {
    raw: vk::Instance,
    table: vk::InstanceTable,
}

/// Memory that small textures share.
struct Block {
    memory: vk::DeviceMemory,
    type_index: u32,
    room: Ranges,
}

/// Where the memory of a texture is.
#[derive(Clone, Copy)]
enum Place {
    Own(vk::DeviceMemory),
    Shared { block: usize, at: u64, size: u64 },
}

/// Memory that the CPU writes and the GPU reads, or the other way round.
pub struct Buffer {
    gpu: Gpu,
    raw: vk::Buffer,
    memory: vk::DeviceMemory,
    bytes: *mut u8,
    /// The size in bytes.
    pub size: usize,
}

/// A flat texture.
pub struct Texture {
    gpu: Gpu,
    raw: vk::Image,
    view: vk::ImageView,
    place: Place,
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
    pub fn id(self) -> u32 {
        match self {
            Format::Mask => vk::FORMAT_R8_UNORM,
            Format::Rgba => vk::FORMAT_R8G8B8A8_UNORM,
            Format::Bgra => vk::FORMAT_B8G8R8A8_UNORM,
        }
    }

    /// The bytes of a pixel.
    pub fn bytes(self) -> usize {
        if self == Format::Mask { 1 } else { 4 }
    }
}

/// What a texture is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Use {
    /// Shaders read it.
    Read,
    /// Pages are drawn into it.
    Drawn,
    /// It is drawn into, and then shaders read it.
    Both,
}

/// What a texture is ready for, and what it is made ready for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// It holds nothing.
    New,
    /// Shaders read it.
    Read,
    /// It is copied from.
    Source,
    /// It is copied to, or cleared.
    Written,
    /// It is drawn, and its window may show it.
    Shown,
}

/// What the work of a frame waits for, and what waits for it.
#[derive(Clone, Copy, Default)]
pub struct Order {
    /// Signalled when the picture of a window may be drawn into.
    pub after: Option<vk::Semaphore>,
    /// Signalled when the work is done.
    pub before: Option<vk::Semaphore>,
}

impl State {
    /// The layout, the stage and the access of a texture in this state.
    fn parts(self) -> (u32, u32, u32) {
        match self {
            State::New => (vk::LAYOUT_UNDEFINED, vk::STAGE_TOP, 0),
            State::Read => (vk::LAYOUT_SHADER_READ, vk::STAGE_FRAGMENT, vk::ACCESS_SHADER_READ),
            State::Source => (vk::LAYOUT_TRANSFER_SRC, vk::STAGE_TRANSFER, vk::ACCESS_TRANSFER_READ),
            State::Written => (vk::LAYOUT_TRANSFER_DST, vk::STAGE_TRANSFER, vk::ACCESS_TRANSFER_WRITE),
            // The passes wait for this stage, and it for them.
            State::Shown => (vk::LAYOUT_PRESENT, vk::STAGE_TRANSFER, 0),
        }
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
// SAFETY: four numbers.
unsafe impl Plain for [f32; 4] {}
// SAFETY: 12 floats and 4 more fields of 4 bytes, with the layout of C: no gaps.
unsafe impl Plain for organza::scene::Instance {}

/// The bytes of `values`.
fn bytes_of<T: Plain>(values: &[T]) -> &[u8] {
    // SAFETY: a `Plain` has no byte that is not set, and any byte may be read.
    unsafe { slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

/// What a call writes a handle to.
fn made<T: Default>(function: &'static str, call: impl FnOnce(*mut T) -> vk::Answer) -> Result<T, Failed> {
    let mut out = T::default();
    call(&mut out).ok(function)?;
    Ok(out)
}

impl Instance {
    /// The instance for `window`, or for pictures alone.
    fn new(window: Option<&vk::Window>) -> io::Result<Instance> {
        let global = vk::global()?;
        let app = vk::ApplicationInfo {
            kind: kind::APPLICATION,
            engine: c"organza".as_ptr(),
            api: vk::API_1_0,
            ..Default::default()
        };
        let extensions = window.map(|window| [vk::SURFACE_EXTENSION.as_ptr(), window.extension().as_ptr()]);
        let info = vk::InstanceInfo {
            kind: kind::INSTANCE,
            app: &app,
            extension_count: extensions.as_ref().map_or(0, |all| all.len() as u32),
            extensions: extensions.as_ref().map_or(ptr::null(), |all| all.as_ptr()),
            ..Default::default()
        };
        // SAFETY: the description is whole, and all it points at outlives the call.
        let raw = made("vkCreateInstance", |out| unsafe { (global.create_instance)(&info, ptr::null(), out) })?;
        Ok(Instance { raw, table: vk::of_instance(raw)? })
    }

    /// Every GPU of the system, best first as the system orders them.
    fn gpus(&self) -> Result<Vec<vk::PhysicalDevice>, Failed> {
        // SAFETY: without a place to write to the call only counts, and then it writes no more than were counted.
        listed("vkEnumeratePhysicalDevices", |count, out| unsafe {
            (self.table.enumerate_physical_devices)(self.raw, count, out)
        })
    }

    /// Whether the CPU shades the pixels of `gpu`, and its largest texture.
    fn about(&self, gpu: vk::PhysicalDevice) -> (bool, usize) {
        let mut about = std::mem::MaybeUninit::<vk::PhysicalDeviceProperties>::zeroed();
        // SAFETY: the call writes the whole struct, for whose numbers zero is a value as well.
        let about = unsafe {
            (self.table.properties)(gpu, about.as_mut_ptr());
            about.assume_init()
        };
        (about.kind == vk::DEVICE_CPU, about.largest_image() as usize)
    }

    /// The first family of queues of `gpu` that draws, and that `surface` takes pictures from.
    fn drawing_family(
        &self,
        gpu: vk::PhysicalDevice,
        surface: Option<&(vk::Surface, vk::SurfaceTable)>,
    ) -> Option<u32> {
        let mut count = 0;
        // SAFETY: as in `gpus`.
        let families = unsafe {
            (self.table.queue_families)(gpu, &mut count, ptr::null_mut());
            let mut families = vec![vk::QueueFamily::default(); count as usize];
            (self.table.queue_families)(gpu, &mut count, families.as_mut_ptr());
            families
        };
        let takes = |family: u32| {
            surface.is_none_or(|(surface, table)| {
                let mut takes = 0;
                // SAFETY: the surface is one of this instance, and the GPU has the family.
                let answer = unsafe { (table.takes)(gpu, family, *surface, &mut takes) };
                answer == vk::Answer::SUCCESS && takes != 0
            })
        };
        let draws = |f: &vk::QueueFamily| f.flags & vk::QUEUE_GRAPHICS != 0 && f.count > 0;
        (0..).zip(&families).find(|&(family, f)| draws(f) && takes(family)).map(|(family, _)| family)
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: everything that the instance made is gone.
        unsafe { (self.table.destroy_instance)(self.raw, ptr::null()) };
    }
}

impl Gpu {
    /// The first GPU of the system, or with `software` its rasterizer. Each stands in for the other when that is missing.
    pub fn new(software: bool) -> io::Result<Gpu> {
        Gpu::make(software, None)
    }

    /// As [`Gpu::new`], for a device that shows pictures in `window`.
    ///
    /// # Safety
    ///
    /// The window outlives the device, and no other device shows pictures in it.
    pub unsafe fn for_window(software: bool, window: &vk::Window) -> io::Result<Gpu> {
        Gpu::make(software, Some(window))
    }

    fn make(software: bool, window: Option<&vk::Window>) -> io::Result<Gpu> {
        let instance = Instance::new(window)?;
        // SAFETY: the caller of `for_window` vouches for the window, and the device keeps the instance for longer
        // than the surface.
        let surface = window.map(|window| unsafe { window.surface(instance.raw) }).transpose()?;
        let gpus = instance.gpus()?.into_iter().filter_map(|gpu| {
            let (on_cpu, largest) = instance.about(gpu);
            Some((gpu, instance.drawing_family(gpu, surface.as_ref())?, on_cpu, largest))
        });
        // The order of the system stays between those of a kind.
        let (gpu, family, on_cpu, largest) = gpus
            .min_by_key(|&(_, _, on_cpu, _)| on_cpu != software)
            .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "Vulkan has no GPU that draws"))?;
        let mut memory = vk::MemoryProperties::default();
        // SAFETY: the call writes the whole struct.
        unsafe { (instance.table.memory_properties)(gpu, &mut memory) };
        let queues = vk::QueueInfo { kind: kind::QUEUE, family, count: 1, priorities: &1f32, ..Default::default() };
        let extensions = [vk::SWAPCHAIN_EXTENSION.as_ptr()];
        let info = vk::DeviceInfo {
            kind: kind::DEVICE,
            queue_count: 1,
            queues: &queues,
            extension_count: surface.is_some().into(),
            extensions: extensions.as_ptr(),
            ..Default::default()
        };
        // SAFETY: the description is whole, and the GPU has a queue of the family.
        let raw =
            made("vkCreateDevice", |out| unsafe { (instance.table.create_device)(gpu, &info, ptr::null(), out) })?;
        let table = vk::of_device(&instance.table, raw)?;
        let window = match surface {
            Some((surface, table)) => {
                let screen = vk::of_screen(&instance.table, raw)?;
                Some(Surface { raw: surface, table, instance: instance.raw, gpu, screen })
            }
            None => None,
        };
        let mut queue = vk::Queue::default();
        // SAFETY: the device was made with one queue of the family.
        unsafe { (table.get_queue)(raw, family, 0, &mut queue) };
        let mut device = Device {
            raw,
            table,
            queue,
            memory,
            pool: vk::CommandPool::default(),
            commands: vk::CommandBuffer::default(),
            done: vk::Fence::default(),
            busy: Cell::new(false),
            lost: Cell::new(false),
            blocks: RefCell::default(),
            software: on_cpu,
            largest,
            window,
            _instance: instance,
        };
        // What fails from here on is given back with the device.
        device.prepare_commands(family)?;
        Ok(Gpu(Rc::new(device)))
    }

    /// Whether the CPU shades the pixels: the system has no GPU, or was asked for none.
    pub fn is_software(&self) -> bool {
        self.0.software
    }

    /// The largest side of a texture, in pixels.
    #[cfg(test)]
    pub fn largest(&self) -> usize {
        self.0.largest
    }

    /// Whether the device is gone, with all that it made.
    pub fn is_lost(&self) -> bool {
        self.0.lost.get()
    }

    /// An error unless the largest texture holds `width` by `height` pixels.
    pub fn check_size(&self, (width, height): (usize, usize)) -> io::Result<()> {
        let largest = self.0.largest;
        if width <= largest && height <= largest {
            return Ok(());
        }
        let message = format!("{width} by {height} is larger than the largest texture, {largest} by {largest}");
        Err(io::Error::new(io::ErrorKind::InvalidInput, message))
    }

    /// Waits until the GPU has done all that it was given. An error when it did not, as the device was lost.
    pub fn finish(&self) -> Result<(), Failed> {
        self.0.settle();
        if self.is_lost() {
            return Err(Failed { function: "vkWaitForFences", answer: vk::Answer::DEVICE_LOST });
        }
        Ok(())
    }

    /// A buffer of `size` bytes that instances are drawn from.
    pub fn instances(&self, size: usize) -> Result<Buffer, Failed> {
        let near = vk::MEMORY_HOST_VISIBLE | vk::MEMORY_HOST_COHERENT | vk::MEMORY_DEVICE_LOCAL;
        self.buffer(size, vk::BUFFER_VERTEX, near)
    }

    /// A buffer of `size` bytes that is copied to textures.
    pub fn staging(&self, size: usize) -> Result<Buffer, Failed> {
        self.buffer(size, vk::BUFFER_TRANSFER_SRC, vk::MEMORY_HOST_VISIBLE | vk::MEMORY_HOST_COHERENT)
    }

    /// A buffer of `size` bytes in memory that is best `like` this, and in any case the CPU's to read and write.
    fn buffer(&self, size: usize, usage: u32, like: u32) -> Result<Buffer, Failed> {
        let device = &*self.0;
        let info = vk::BufferInfo { kind: kind::BUFFER, size: size as u64, usage, ..Default::default() };
        // SAFETY: the description is whole. The memory is of a type that the buffer takes and as large as
        // it asks for, and what was made before a call that fails is given back.
        unsafe {
            let raw = made("vkCreateBuffer", |out| (device.table.create_buffer)(device.raw, &info, ptr::null(), out))?;
            let mut needs = vk::MemoryRequirements::default();
            (device.table.buffer_requirements)(device.raw, raw, &mut needs);
            let least = vk::MEMORY_HOST_VISIBLE | vk::MEMORY_HOST_COHERENT;
            let memory = device.allocate(needs.size, device.memory_type(needs.types, like, least));
            let memory = memory.inspect_err(|_| (device.table.destroy_buffer)(device.raw, raw, ptr::null()))?;
            let mut buffer = Buffer { gpu: self.clone(), raw, memory, bytes: ptr::null_mut(), size };
            (device.table.bind_buffer)(device.raw, raw, memory, 0).ok("vkBindBufferMemory")?;
            let mut bytes = ptr::null_mut();
            (device.table.map_memory)(device.raw, memory, 0, vk::WHOLE_SIZE, 0, &mut bytes).ok("vkMapMemory")?;
            buffer.bytes = bytes.cast();
            Ok(buffer)
        }
    }

    /// A texture of `width` by `height` pixels, which holds nothing yet.
    pub fn texture(&self, width: usize, height: usize, format: Format, used: Use) -> Result<Texture, Failed> {
        let device = &*self.0;
        let usage = vk::IMAGE_TRANSFER_SRC
            | match used {
                Use::Read => vk::IMAGE_SAMPLED | vk::IMAGE_TRANSFER_DST,
                Use::Drawn => vk::IMAGE_COLOUR_TARGET,
                Use::Both => vk::IMAGE_COLOUR_TARGET | vk::IMAGE_SAMPLED | vk::IMAGE_TRANSFER_DST,
            };
        let info = vk::ImageInfo {
            kind: kind::IMAGE,
            dimensions: vk::FLAT,
            format: format.id(),
            extent: vk::Extent3 { width: width as u32, height: height as u32, depth: 1 },
            mips: 1,
            layers: 1,
            samples: vk::ONE_SAMPLE,
            usage,
            ..Default::default()
        };
        // SAFETY: the description is whole. The memory is of a type that the image takes and as large as
        // it asks for, and what was made before a call that fails is given back.
        unsafe {
            let raw = made("vkCreateImage", |out| (device.table.create_image)(device.raw, &info, ptr::null(), out))?;
            let mut needs = vk::MemoryRequirements::default();
            (device.table.image_requirements)(device.raw, raw, &mut needs);
            let place = device.place(&needs);
            let place = place.inspect_err(|_| (device.table.destroy_image)(device.raw, raw, ptr::null()))?;
            let mut texture =
                Texture { gpu: self.clone(), raw, view: vk::ImageView::default(), place, width, height, format };
            let (memory, at) = device.memory_of(place);
            (device.table.bind_image)(device.raw, raw, memory, at).ok("vkBindImageMemory")?;
            let view = view_info(raw, format);
            texture.view =
                made("vkCreateImageView", |out| (device.table.create_image_view)(device.raw, &view, ptr::null(), out))?;
            Ok(texture)
        }
    }

    /// Gives the GPU the work that `record` tells to its [`Commands`], and does not wait for it.
    /// What the work reads and writes has to live until the next call that waits. After an error
    /// nothing is as the caller has it, so the device then counts as lost.
    pub fn submit<E: From<Failed>>(
        &self,
        order: Order,
        record: impl FnOnce(&Commands<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        self.finish()?;
        let answer = self.give(order, record);
        self.0.busy.set(answer.is_ok());
        self.0.lost.set(answer.is_err());
        answer
    }

    fn give<E: From<Failed>>(
        &self,
        order: Order,
        record: impl FnOnce(&Commands<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let device = &*self.0;
        let begin = vk::BeginInfo { kind: kind::BEGIN, flags: vk::ONE_TIME, ..Default::default() };
        // SAFETY: the GPU does nothing now, so the commands may be recorded anew.
        unsafe { (device.table.begin)(device.commands, &begin) }.ok("vkBeginCommandBuffer")?;
        record(&Commands { device })?;
        let semaphore = |one: &Option<vk::Semaphore>| one.as_ref().map_or(ptr::null(), ptr::from_ref);
        let work = vk::SubmitInfo {
            kind: kind::SUBMIT,
            wait_count: order.after.is_some().into(),
            waits: semaphore(&order.after),
            // What comes before the drawing, such as new letters, touches nothing of the picture.
            wait_stages: &vk::STAGE_COLOUR_OUTPUT,
            buffer_count: 1,
            buffers: &device.commands,
            signal_count: order.before.is_some().into(),
            signals: semaphore(&order.before),
            ..Default::default()
        };
        // SAFETY: the commands were recorded, and the fence belongs to no work.
        unsafe {
            (device.table.end)(device.commands).ok("vkEndCommandBuffer")?;
            (device.table.reset_fences)(device.raw, 1, &device.done).ok("vkResetFences")?;
            (device.table.queue_submit)(device.queue, 1, &work, device.done).ok("vkQueueSubmit")?;
        }
        Ok(())
    }

    /// The bytes of the rectangle [x, y, w, h] of `texture`, which is a [`State::Source`]: rows packed, top first.
    pub fn read(&self, texture: &Texture, [x, y, w, h]: [usize; 4]) -> Result<Vec<u8>, Failed> {
        let size = w * h * texture.format.bytes();
        if size == 0 {
            return Ok(Vec::new());
        }
        let cached = vk::MEMORY_HOST_VISIBLE | vk::MEMORY_HOST_COHERENT | vk::MEMORY_HOST_CACHED;
        let buffer = self.buffer(size, vk::BUFFER_TRANSFER_DST, cached)?;
        self.submit(Order::default(), |commands| {
            commands.copy_out(texture, [x, y, w, h], &buffer);
            Ok::<(), Failed>(())
        })?;
        self.finish()?;
        Ok(buffer.bytes().to_vec())
    }

    /// Makes something of this device that `destroy` gives back.
    pub fn own<T: Copy + Default>(
        &self,
        function: &'static str,
        make: impl FnOnce(&vk::DeviceTable, vk::Device, *mut T) -> vk::Answer,
        destroy: fn(&vk::DeviceTable) -> Destroy<T>,
    ) -> Result<Owned<T>, Failed> {
        let raw = made(function, |out| make(&self.0.table, self.0.raw, out))?;
        Ok(Owned { gpu: self.clone(), raw, destroy })
    }

    /// The functions of the device and the device, for what [`Gpu::own`] made.
    pub fn table(&self) -> (&vk::DeviceTable, vk::Device) {
        (&self.0.table, self.0.raw)
    }

    /// The window that the device was made for.
    pub fn window(&self) -> Option<Shown<'_>> {
        let Surface { raw: surface, table, gpu, screen, .. } = self.0.window.as_ref()?;
        Some(Shown { device: self.0.raw, queue: self.0.queue, screen, gpu: *gpu, surface: *surface, table })
    }

    /// Marks the device as gone when `answer` says that it, or the window's surface, is.
    pub fn heed(&self, answer: vk::Answer) -> vk::Answer {
        if matches!(answer, vk::Answer::DEVICE_LOST | vk::Answer::SURFACE_LOST) {
            self.0.lost.set(true);
        }
        answer
    }

    /// Something that the GPU signals to itself.
    pub fn semaphore(&self) -> Result<Owned<vk::Semaphore>, Failed> {
        let info = vk::SemaphoreInfo { kind: kind::SEMAPHORE, ..Default::default() };
        // SAFETY: the description is whole.
        self.own(
            "vkCreateSemaphore",
            |table, device, out| unsafe { (table.create_semaphore)(device, &info, ptr::null(), out) },
            |table| table.destroy_semaphore,
        )
    }

    /// How a call sees all of `image`, whose pixels are of `format`.
    pub fn view(&self, image: vk::Image, format: Format) -> Result<Owned<vk::ImageView>, Failed> {
        let info = view_info(image, format);
        // SAFETY: the description is whole, and the caller has the image from this device.
        self.own(
            "vkCreateImageView",
            |table, device, out| unsafe { (table.create_image_view)(device, &info, ptr::null(), out) },
            |table| table.destroy_image_view,
        )
    }

    /// Waits until nothing of what the device made is in use.
    pub fn settle(&self) {
        self.0.settle();
    }

    /// How many pieces of memory the small textures share.
    #[cfg(test)]
    pub fn blocks(&self) -> usize {
        self.0.blocks.borrow().iter().flatten().count()
    }

    /// Behaves from now on as if the system had taken the device away.
    #[cfg(test)]
    pub fn lose(&self) {
        self.0.lost.set(true);
    }
}

/// What a call about a window needs.
pub struct Shown<'a> {
    pub device: vk::Device,
    pub queue: vk::Queue,
    pub screen: &'a vk::ScreenTable,
    gpu: vk::PhysicalDevice,
    surface: vk::Surface,
    table: &'a vk::SurfaceTable,
}

impl Shown<'_> {
    pub fn surface(&self) -> vk::Surface {
        self.surface
    }

    /// What the window takes now.
    pub fn capabilities(&self) -> Result<vk::SurfaceCapabilities, Failed> {
        let call = "vkGetPhysicalDeviceSurfaceCapabilitiesKHR";
        // SAFETY: the surface is alive, and the call writes the whole struct.
        made(call, |out| unsafe { (self.table.capabilities)(self.gpu, self.surface, out) })
    }

    /// The formats that the window takes.
    pub fn formats(&self) -> Result<Vec<vk::SurfaceFormat>, Failed> {
        listed("vkGetPhysicalDeviceSurfaceFormatsKHR", |count, out| {
            // SAFETY: as in `capabilities`. No more are written than there is room for.
            unsafe { (self.table.formats)(self.gpu, self.surface, count, out) }
        })
    }
}

/// What a call lists that first says how many there are.
pub fn listed<T: Copy + Default>(
    function: &'static str,
    call: impl Fn(*mut u32, *mut T) -> vk::Answer,
) -> Result<Vec<T>, Failed> {
    let mut count = 0;
    call(&mut count, ptr::null_mut()).ok(function)?;
    let mut all = vec![T::default(); count as usize];
    call(&mut count, all.as_mut_ptr()).ok(function)?;
    all.truncate(count as usize);
    Ok(all)
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the device is gone, and with it what it showed in the window. The instance is alive.
        unsafe { (self.table.destroy)(self.instance, self.raw, ptr::null()) };
    }
}

/// The function that gives a `T` back.
pub type Destroy<T> = unsafe extern "system" fn(vk::Device, T, *const c_void);

/// An object of a device, which is given back with this.
pub struct Owned<T: Copy> {
    gpu: Gpu,
    raw: T,
    destroy: fn(&vk::DeviceTable) -> Destroy<T>,
}

impl<T: Copy> Owned<T> {
    pub fn raw(&self) -> T {
        self.raw
    }
}

impl<T: Copy> Drop for Owned<T> {
    fn drop(&mut self) {
        self.gpu.settle();
        let (table, device) = self.gpu.table();
        // SAFETY: the object is of this device, nothing uses it any more, and it is given back once.
        unsafe { (self.destroy)(table)(device, self.raw, ptr::null()) };
    }
}

impl Device {
    /// Makes what holds the commands, and what says that the GPU has done them.
    fn prepare_commands(&mut self, family: u32) -> Result<(), Failed> {
        let flags = vk::COMMANDS_TRANSIENT | vk::COMMANDS_RESET;
        let pool = vk::CommandPoolInfo { kind: kind::COMMAND_POOL, flags, family, ..Default::default() };
        let fence = vk::FenceInfo { kind: kind::FENCE, ..Default::default() };
        // SAFETY: the descriptions are whole, and the device was made with a queue of the family.
        unsafe {
            self.pool =
                made("vkCreateCommandPool", |out| (self.table.create_command_pool)(self.raw, &pool, ptr::null(), out))?;
            let info =
                vk::CommandBufferInfo { kind: kind::COMMAND_BUFFER, pool: self.pool, count: 1, ..Default::default() };
            self.commands =
                made("vkAllocateCommandBuffers", |out| (self.table.allocate_command_buffers)(self.raw, &info, out))?;
            self.done = made("vkCreateFence", |out| (self.table.create_fence)(self.raw, &fence, ptr::null(), out))?;
        }
        Ok(())
    }

    /// Waits until the GPU has done what it was given.
    fn settle(&self) {
        if self.busy.replace(false) {
            // SAFETY: the fence belongs to the work that was given last.
            let answer = unsafe { (self.table.wait_for_fences)(self.raw, 1, &self.done, 1, u64::MAX) };
            if answer != vk::Answer::SUCCESS {
                self.lost.set(true);
            }
        }
    }

    /// The first type of memory among `types` that is as `best` says, or else one that is as `least` says.
    fn memory_type(&self, types: u32, best: u32, least: u32) -> u32 {
        let all = &self.memory.types[..self.memory.type_count as usize];
        let first =
            |flags: u32| all.iter().enumerate().position(|(n, t)| types >> n & 1 == 1 && t.flags & flags == flags);
        first(best).or_else(|| first(least)).unwrap_or(types.trailing_zeros() as usize) as u32
    }

    fn allocate(&self, size: u64, type_index: u32) -> Result<vk::DeviceMemory, Failed> {
        let info = vk::MemoryInfo { kind: kind::MEMORY, size, type_index, ..Default::default() };
        // SAFETY: the description is whole, and the type is one of the device's.
        made("vkAllocateMemory", |out| unsafe { (self.table.allocate_memory)(self.raw, &info, ptr::null(), out) })
    }

    /// Memory for a texture that `needs` this.
    fn place(&self, needs: &vk::MemoryRequirements) -> Result<Place, Failed> {
        let type_index = self.memory_type(needs.types, vk::MEMORY_DEVICE_LOCAL, 0);
        if needs.size > SMALL {
            return Ok(Place::Own(self.allocate(needs.size, type_index)?));
        }
        let blocks = &mut *self.blocks.borrow_mut();
        let shared = |block: usize, at: u64| Place::Shared { block, at, size: needs.size };
        for (index, block) in blocks.iter_mut().enumerate() {
            let Some(block) = block.as_mut().filter(|block| block.type_index == type_index) else { continue };
            if let Some(at) = block.room.take(needs.size, needs.alignment) {
                return Ok(shared(index, at));
            }
        }
        let mut block = Block { memory: self.allocate(BLOCK, type_index)?, type_index, room: Ranges::new(BLOCK) };
        let at = block.room.take(needs.size, needs.alignment).expect("a small texture fits an empty block");
        let index = blocks.iter().position(Option::is_none).unwrap_or(blocks.len());
        if index == blocks.len() {
            blocks.push(None);
        }
        blocks[index] = Some(block);
        Ok(shared(index, at))
    }

    fn memory_of(&self, place: Place) -> (vk::DeviceMemory, u64) {
        match place {
            Place::Own(memory) => (memory, 0),
            Place::Shared { block, at, .. } => {
                (self.blocks.borrow()[block].as_ref().expect("the block of a texture").memory, at)
            }
        }
    }

    /// Gives back the memory of a texture that is gone.
    fn leave(&self, place: Place) {
        let memory = match place {
            Place::Own(memory) => memory,
            Place::Shared { block, at, size } => {
                let slot = &mut self.blocks.borrow_mut()[block];
                let shared = slot.as_mut().expect("the block of a texture");
                shared.room.give(at, size);
                if !shared.room.is_untouched() {
                    return;
                }
                let memory = shared.memory;
                *slot = None;
                memory
            }
        };
        // SAFETY: nothing lies in the memory any more.
        unsafe { (self.table.free_memory)(self.raw, memory, ptr::null()) };
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: whatever the device made holds on to it, so all of that is gone. A handle that is none is no error.
        unsafe {
            (self.table.device_wait_idle)(self.raw);
            (self.table.destroy_fence)(self.raw, self.done, ptr::null());
            (self.table.destroy_command_pool)(self.raw, self.pool, ptr::null());
            (self.table.destroy_device)(self.raw, ptr::null());
        }
    }
}

impl Buffer {
    /// Writes `values` from the byte `at` on, when the GPU has done its work. Panics when they do not fit.
    pub fn write<T: Plain>(&self, at: usize, values: &[T]) {
        let bytes = bytes_of(values);
        assert!(at + bytes.len() <= self.size, "a write past the end of a buffer");
        self.gpu.settle();
        // SAFETY: the memory is mapped for as long as the buffer lives, and the part lies in it.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), self.bytes.add(at), bytes.len()) };
    }

    /// What it holds, when the GPU has done its work.
    fn bytes(&self) -> &[u8] {
        self.gpu.settle();
        // SAFETY: as in `write`. The GPU has written all of it.
        unsafe { slice::from_raw_parts(self.bytes, self.size) }
    }
}

impl layers::Buffer for Buffer {
    fn write(&self, first: usize, instances: &[Shape]) {
        Buffer::write(self, first * INSTANCE_SIZE, instances);
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.gpu.settle();
        let device = &*self.gpu.0;
        // SAFETY: the GPU does not use the buffer any more.
        unsafe {
            (device.table.destroy_buffer)(device.raw, self.raw, ptr::null());
            (device.table.free_memory)(device.raw, self.memory, ptr::null());
        }
    }
}

impl Texture {
    pub fn view(&self) -> vk::ImageView {
        self.view
    }

    pub fn image(&self) -> vk::Image {
        self.raw
    }

    fn holds(&self, [x, y, w, h]: [usize; 4]) -> bool {
        x + w <= self.width && y + h <= self.height
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        self.gpu.settle();
        let device = &*self.gpu.0;
        // SAFETY: the GPU does not use the texture any more. A view that is none is no error.
        unsafe {
            (device.table.destroy_image_view)(device.raw, self.view, ptr::null());
            (device.table.destroy_image)(device.raw, self.raw, ptr::null());
        }
        device.leave(self.place);
    }
}

fn view_info(image: vk::Image, format: Format) -> vk::ImageViewInfo {
    vk::ImageViewInfo {
        kind: kind::IMAGE_VIEW,
        image,
        dimensions: vk::FLAT,
        format: format.id(),
        range: WHOLE,
        ..Default::default()
    }
}

/// The colour of all of an image.
const WHOLE: vk::SubresourceRange =
    vk::SubresourceRange { aspect: vk::ASPECT_COLOUR, mip: 0, mips: 1, layer: 0, layers: 1 };
const COLOUR: vk::SubresourceLayers = vk::SubresourceLayers { aspect: vk::ASPECT_COLOUR, mip: 0, layer: 0, layers: 1 };

/// Tells a device its work. What it is given has to live until the work is done.
pub struct Commands<'a> {
    device: &'a Device,
}

fn extent(w: usize, h: usize) -> vk::Extent3 {
    vk::Extent3 { width: w as u32, height: h as u32, depth: 1 }
}

fn offset(x: usize, y: usize) -> [i32; 3] {
    [x as i32, y as i32, 0]
}

impl Commands<'_> {
    /// The functions of the device, and what its commands are recorded into.
    pub fn raw(&self) -> (&vk::DeviceTable, vk::CommandBuffer) {
        (&self.device.table, self.device.commands)
    }

    /// Makes `texture` ready for `after` once all is done that was told `before`.
    pub fn change(&self, texture: &Texture, before: State, after: State) {
        self.change_image(texture.raw, before, after);
    }

    /// As [`Commands::change`], for an image of the device or of its window.
    pub fn change_image(&self, image: vk::Image, before: State, after: State) {
        let (old, from_stage, from_access) = before.parts();
        let (new, to_stage, to_access) = after.parts();
        let barrier = vk::ImageBarrier {
            kind: kind::IMAGE_BARRIER,
            from_access,
            to_access,
            before: old,
            after: new,
            from_family: vk::SAME_FAMILY,
            to_family: vk::SAME_FAMILY,
            image,
            range: WHOLE,
            ..Default::default()
        };
        let (table, commands) = self.raw();
        // SAFETY: one barrier is given, for an image of this device.
        unsafe {
            (table.barrier)(commands, from_stage, to_stage, 0, 0, ptr::null(), 0, ptr::null(), 1, &barrier);
        }
    }

    /// Fills `texture`, which is [`State::Written`], with nothing.
    pub fn clear(&self, texture: &Texture) {
        let (table, commands) = self.raw();
        // SAFETY: one colour and one range of a texture of this device are given.
        unsafe { (table.clear_image)(commands, texture.raw, vk::LAYOUT_TRANSFER_DST, &[0.; 4], 1, &WHOLE) };
    }

    /// Copies packed rows from the byte `at` of `from` to the rectangle [x, y, w, h] of `texture`,
    /// which is [`State::Written`]. Panics when they do not lie in both.
    pub fn copy_in(&self, from: &Buffer, at: usize, texture: &Texture, [x, y, w, h]: [usize; 4]) {
        assert!(texture.holds([x, y, w, h]), "a write outside of a texture");
        assert!(at + w * h * texture.format.bytes() <= from.size, "fewer pixels than the rectangle has");
        assert!(at.is_multiple_of(4), "a copy starts at a multiple of four bytes");
        if w == 0 || h == 0 {
            return;
        }
        let part = vk::BufferImageCopy {
            buffer_offset: at as u64,
            layers: COLOUR,
            offset: offset(x, y),
            extent: extent(w, h),
            ..Default::default()
        };
        let (table, commands) = self.raw();
        // SAFETY: one part is given, which lies in the buffer and in the texture.
        unsafe { (table.copy_buffer_to_image)(commands, from.raw, texture.raw, vk::LAYOUT_TRANSFER_DST, 1, &part) };
    }

    /// Copies the rectangle [x, y, w, h] of `texture`, which is a [`State::Source`], to the start of `to`.
    fn copy_out(&self, texture: &Texture, [x, y, w, h]: [usize; 4], to: &Buffer) {
        assert!(texture.holds([x, y, w, h]), "a read outside of a texture");
        assert!(w * h * texture.format.bytes() <= to.size);
        let part =
            vk::BufferImageCopy { layers: COLOUR, offset: offset(x, y), extent: extent(w, h), ..Default::default() };
        let (table, commands) = self.raw();
        let barrier = vk::MemoryBarrier {
            kind: kind::MEMORY_BARRIER,
            from_access: vk::ACCESS_TRANSFER_WRITE,
            to_access: vk::ACCESS_HOST_READ,
            ..Default::default()
        };
        // SAFETY: as above, and one barrier is given: the wait for the fence alone does not show the CPU what was written.
        unsafe {
            (table.copy_image_to_buffer)(commands, texture.raw, vk::LAYOUT_TRANSFER_SRC, to.raw, 1, &part);
            let (from, to) = (vk::STAGE_TRANSFER, vk::STAGE_HOST);
            (table.barrier)(commands, from, to, 0, 1, &barrier, 0, ptr::null(), 0, ptr::null());
        }
    }

    /// Copies all of `from`, which is a [`State::Source`], to the corner of `to`, a larger
    /// texture of the same format, which is [`State::Written`].
    pub fn copy(&self, from: &Texture, to: &Texture) {
        assert!(to.holds([0, 0, from.width, from.height]));
        assert_eq!(from.format, to.format);
        let part =
            vk::ImageCopy { from: COLOUR, to: COLOUR, extent: extent(from.width, from.height), ..Default::default() };
        let (table, commands) = self.raw();
        // SAFETY: one part is given, which lies in both textures.
        unsafe {
            let (source, written) = (vk::LAYOUT_TRANSFER_SRC, vk::LAYOUT_TRANSFER_DST);
            (table.copy_image)(commands, from.raw, source, to.raw, written, 1, &part);
        }
    }

    /// Copies `size` pixels at `at` of `from`, which is a [`State::Source`] of the format of `to`, to the corner of
    /// `to`, which is [`State::Written`]. The caller has them inside of `from`.
    pub fn copy_part(&self, from: vk::Image, at: (u32, u32), to: &Texture, size: (u32, u32)) {
        let size = (size.0 as usize, size.1 as usize);
        assert!(to.holds([0, 0, size.0, size.1]), "a copy past the edge of a texture");
        let part = vk::ImageCopy {
            from: COLOUR,
            from_offset: offset(at.0 as usize, at.1 as usize),
            to: COLOUR,
            extent: extent(size.0, size.1),
            ..Default::default()
        };
        let (table, commands) = self.raw();
        // SAFETY: one part is given, which lies in both images.
        unsafe {
            let (source, written) = (vk::LAYOUT_TRANSFER_SRC, vk::LAYOUT_TRANSFER_DST);
            (table.copy_image)(commands, from, source, to.raw, written, 1, &part);
        }
    }

    /// Draws from the instances in `buffer` until another one is bound.
    pub fn bind_instances(&self, buffer: &Buffer) {
        let (table, commands) = self.raw();
        // SAFETY: one buffer and one offset are given.
        unsafe { (table.bind_vertex_buffers)(commands, 0, 1, &buffer.raw, &0) };
    }
}
