//! The pictures that a window shows in turn.

use std::io;
use std::ptr;

use super::gpu::{Format, Gpu, Owned, listed};
use super::pipeline::Passes;
use crate::sys::vulkan::{self as vk, Failed, kind};

/// Whether a window knows its own size and when it needs other pictures. One of Android names the size of its last
/// pictures, and calls them less than the best whenever the phone is turned, though they are fine.
const WINDOW_KNOWS: bool = cfg!(not(target_os = "android"));

/// How long a picture is waited for. The window asks for a frame when the last one is shown, so
/// one is free by then, but for a window that the system hides at this moment.
const PATIENCE: u64 = 100_000_000;

/// The swap chain of the window that a device was made for.
pub struct Screen {
    pictures: Vec<Picture>,
    passes: Passes,
    /// Signalled when the picture that was taken may be drawn into.
    free: Owned<vk::Semaphore>,
    chain: Chain,
    size: (usize, usize),
    /// The size that the window was thought to have.
    asked: (u32, u32),
    /// How many frames were shown.
    frames: usize,
    /// Whether another swap chain would fit the window better.
    is_old: bool,
}

struct Picture {
    /// `None` when the window does not let its pictures be read.
    image: Option<vk::Image>,
    framebuffer: Owned<vk::Framebuffer>,
    _view: Owned<vk::ImageView>,
    /// Signalled when the picture is drawn.
    drawn: Owned<vk::Semaphore>,
    /// The number of the frame it holds.
    frame: Option<usize>,
}

/// A picture to draw into.
pub struct Taken {
    pub index: u32,
    /// What a blur copies from. `None` when the window does not let its pictures be read.
    pub image: Option<vk::Image>,
    pub framebuffer: vk::Framebuffer,
    /// What to wait for before it is drawn into, and what to signal after.
    pub after: vk::Semaphore,
    pub before: vk::Semaphore,
    /// How many frames ago it was drawn: 1 is the last frame, and `None` never.
    pub age: Option<usize>,
}

/// The swap chain itself, which goes when nothing uses it any more.
struct Chain {
    gpu: Gpu,
    raw: vk::Swapchain,
}

impl Drop for Chain {
    fn drop(&mut self) {
        self.gpu.settle();
        let shown = self.gpu.window().expect("the window of a swap chain");
        // SAFETY: the swap chain is of this device, and what was drawn into its pictures is done.
        unsafe { (shown.screen.destroy)(shown.device, self.raw, ptr::null()) };
    }
}

/// The format that the pictures of the window of `gpu` have.
pub fn format(gpu: &Gpu) -> io::Result<Format> {
    let formats = gpu.window().map(|shown| shown.formats()).transpose()?.unwrap_or_default();
    let has = |format: &Format| formats.iter().any(|f| f.format == format.id() && f.space == vk::SPACE_SRGB);
    let none = || io::Error::new(io::ErrorKind::Unsupported, "the window takes no colours of 8 bits");
    [Format::Bgra, Format::Rgba].into_iter().find(has).ok_or_else(none)
}

impl Screen {
    /// The pictures of the window of `gpu`, of `size` when the window lets them have it. They come after those
    /// of `old`, which is of the same window.
    pub fn new(gpu: &Gpu, format: Format, size: (u32, u32), old: Option<Screen>) -> io::Result<Screen> {
        let shown = gpu.window().expect("a device for a window");
        let mut can = shown.capabilities().inspect_err(|failed| {
            gpu.heed(failed.answer);
        })?;
        if !WINDOW_KNOWS {
            can.extent.width = vk::ANY_EXTENT;
        }
        let extent = extent(&can, size);
        let (width, height) = (extent.width as usize, extent.height as usize);
        gpu.check_size((width, height))?;
        // Every window lets its pictures be drawn into, and nearly all let them be copied from.
        let reads = can.usage & vk::IMAGE_TRANSFER_SRC;
        let info = vk::SwapchainInfo {
            kind: kind::SWAPCHAIN,
            surface: shown.surface(),
            images: images(&can),
            format: format.id(),
            space: vk::SPACE_SRGB,
            extent,
            layers: 1,
            usage: vk::IMAGE_COLOUR_TARGET | reads,
            transform: if can.transforms & vk::TRANSFORM_NONE != 0 { vk::TRANSFORM_NONE } else { can.transform },
            alpha: if can.alphas & vk::ALPHA_OPAQUE != 0 { vk::ALPHA_OPAQUE } else { vk::ALPHA_INHERIT },
            mode: vk::PRESENT_IN_TURN,
            // What another window covers need not be drawn.
            clipped: 1,
            old: old.as_ref().map_or_else(Default::default, |old| old.chain.raw),
            ..Default::default()
        };
        let mut raw = vk::Swapchain::default();
        // SAFETY: the description is whole, and the old swap chain is of the same window.
        let answer = gpu.heed(unsafe { (shown.screen.create)(shown.device, &info, ptr::null(), &mut raw) });
        answer.ok("vkCreateSwapchainKHR")?;
        let chain = Chain { gpu: gpu.clone(), raw };
        drop(old);
        // SAFETY: the swap chain is alive, and no more pictures are written than there is room for.
        let images = listed("vkGetSwapchainImagesKHR", |count, out| unsafe {
            (shown.screen.images)(shown.device, raw, count, out)
        })?;
        let passes = Passes::new(gpu, format, vk::LAYOUT_PRESENT)?;
        let picture = |image: vk::Image| {
            let view = gpu.view(image, format)?;
            let framebuffer = passes.framebuffer(gpu, view.raw(), (width, height))?;
            let image = (reads != 0).then_some(image);
            Ok(Picture { image, framebuffer, _view: view, drawn: gpu.semaphore()?, frame: None })
        };
        let pictures = images.into_iter().map(picture).collect::<Result<Vec<_>, Failed>>()?;
        let free = gpu.semaphore()?;
        Ok(Screen { pictures, passes, free, chain, size: (width, height), asked: size, frames: 0, is_old: false })
    }

    /// Whether these are the pictures for a window of `size`.
    pub fn fits(&self, size: (u32, u32)) -> bool {
        !self.is_old && self.asked == size
    }

    /// How many pictures there are.
    pub fn pictures(&self) -> usize {
        self.pictures.len()
    }

    /// The size of the pictures.
    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// The passes that draw into the pictures.
    pub fn passes(&self) -> &Passes {
        &self.passes
    }

    /// The picture to draw next, once the last one is drawn. `None` when the window has none to give, or takes
    /// pictures of another kind now: it is then asked again with a new `Screen`.
    pub fn take(&mut self) -> Result<Option<Taken>, Failed> {
        let gpu = &self.chain.gpu;
        let shown = gpu.window().expect("the window of a swap chain");
        let mut index = 0;
        // SAFETY: the semaphore was waited for by the last frame, which is drawn.
        let answer = gpu.heed(unsafe {
            (shown.screen.acquire)(
                shown.device,
                self.chain.raw,
                PATIENCE,
                self.free.raw(),
                vk::Fence::default(),
                &mut index,
            )
        });
        match answer {
            vk::Answer::OUT_OF_DATE => {
                self.is_old = true;
                return Ok(None);
            }
            vk::Answer::NOT_READY | vk::Answer::TIMEOUT => return Ok(None),
            // This picture is still good, and the next one comes from a new swap chain.
            vk::Answer::SUBOPTIMAL => self.is_old = WINDOW_KNOWS,
            _ => {
                answer.ok("vkAcquireNextImageKHR")?;
            }
        }
        let picture = &self.pictures[index as usize];
        Ok(Some(Taken {
            index,
            image: picture.image,
            framebuffer: picture.framebuffer.raw(),
            after: self.free.raw(),
            before: picture.drawn.raw(),
            age: picture.frame.map(|frame| self.frames - frame),
        }))
    }

    /// Shows the picture `index` once it is drawn, at the next refresh of the display.
    pub fn show(&mut self, index: u32) -> Result<(), Failed> {
        let gpu = &self.chain.gpu;
        let shown = gpu.window().expect("the window of a swap chain");
        let picture = &mut self.pictures[index as usize];
        let info = vk::PresentInfo {
            kind: kind::PRESENT,
            wait_count: 1,
            waits: &picture.drawn.raw(),
            count: 1,
            swapchains: &self.chain.raw,
            images: &index,
            ..Default::default()
        };
        // SAFETY: the picture was taken from this swap chain, and the work that was given last signals the semaphore.
        let answer = gpu.heed(unsafe { (shown.screen.present)(shown.queue, &info) });
        picture.frame = Some(self.frames);
        self.frames += 1;
        match answer {
            // The window took another size since: the frame that follows it has that.
            vk::Answer::SUBOPTIMAL => self.is_old = WINDOW_KNOWS,
            vk::Answer::OUT_OF_DATE => self.is_old = true,
            _ => {
                answer.ok("vkQueuePresentKHR")?;
            }
        }
        Ok(())
    }
}

/// The size of the pictures of a window that says it `can` take these, when `size` is what they should have.
fn extent(can: &vk::SurfaceCapabilities, size: (u32, u32)) -> vk::Extent2 {
    if can.extent.width != vk::ANY_EXTENT {
        return can.extent;
    }
    let (least, most) = (can.least_extent, can.most_extent);
    vk::Extent2 {
        width: size.0.clamp(least.width, most.width.max(least.width)),
        height: size.1.clamp(least.height, most.height.max(least.height)),
    }
}

/// How many pictures to ask for: one is shown while the other is drawn, and no more unless the window needs them.
fn images(can: &vk::SurfaceCapabilities) -> u32 {
    let most = if can.most_images == 0 { u32::MAX } else { can.most_images };
    can.least_images.max(2).min(most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_has_two_pictures_or_as_many_as_it_needs() {
        let can =
            |least_images, most_images| vk::SurfaceCapabilities { least_images, most_images, ..Default::default() };
        assert_eq!([can(1, 0), can(2, 8), can(3, 0), can(4, 4), can(1, 1)].map(|can| images(&can)), [2, 2, 3, 4, 1]);
    }

    #[test]
    fn pictures_have_the_size_of_the_window_or_the_one_that_is_asked_for() {
        let size = |width, height| vk::Extent2 { width, height };
        let any = size(vk::ANY_EXTENT, vk::ANY_EXTENT);
        let can = |extent| vk::SurfaceCapabilities {
            extent,
            least_extent: size(1, 1),
            most_extent: size(4096, 4096),
            ..Default::default()
        };
        let asked = |can: vk::SurfaceCapabilities, size| {
            let extent = extent(&can, size);
            (extent.width, extent.height)
        };
        assert_eq!(asked(can(size(300, 200)), (640, 480)), (300, 200));
        assert_eq!(asked(can(any), (640, 480)), (640, 480));
        assert_eq!(asked(can(any), (9000, 480)), (4096, 480));
    }
}
