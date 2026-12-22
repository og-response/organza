//! Atlas space: rectangles packed into shelves, and the textures they live in.
//!
//! The first page is laid out while the device is still being made. Until
//! [`Atlas::settle`] gives it one, an atlas keeps what is written to it.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{Room, Shelves};

use crate::renderer::gpu::{Format, Gpu, Texture};
use crate::sys::com::Com;
use crate::sys::d3d::{BIND_RENDER_TARGET, BIND_SHADER_RESOURCE, ID3D11ShaderResourceView};

/// The two atlases. The mask one holds letters and icons, one byte a pixel.
/// The colour one holds emoji, four bytes a pixel: RGBA, premultiplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Mask,
    Colour,
}

impl Kind {
    fn format(self) -> Format {
        match self {
            Kind::Mask => Format::Mask,
            Kind::Colour => Format::Rgba,
        }
    }

    /// The side the atlas starts with and the largest it grows to, in pixels.
    fn sizes(self) -> (usize, usize) {
        match self {
            Kind::Mask => (512, 4096),
            Kind::Colour => (256, 2048),
        }
    }
}

/// The texture of an atlas, and as the shaders read it.
struct Pixels {
    texture: Texture,
    view: Com<ID3D11ShaderResourceView>,
}

/// A square texture the shaders read, with the shelves that pack it. It
/// grows by doubling, up to its largest size, and when it is full there it
/// starts over empty.
pub struct Atlas {
    /// `None` until the device is there.
    gpu: Option<Gpu>,
    kind: Kind,
    size: usize,
    pixels: Option<Pixels>,
    /// The rectangles [x, y, w, h] written before that, with their bytes.
    waiting: Vec<([usize; 4], Vec<u8>)>,
    shelves: Shelves,
    /// Set when a rectangle found no room at the largest size.
    full: bool,
    /// Set when the pixels went with their device, until [`Atlas::take_lost`].
    lost: bool,
    /// Counts the changes that make places handed out before stale or move the pixels.
    generation: u64,
}

/// An atlas shared by the renderer, which reads it, and the text system, which writes it.
pub type SharedAtlas = Rc<RefCell<Atlas>>;

impl Atlas {
    /// An atlas with no texture yet. The first rectangle makes it.
    pub fn new(kind: Kind) -> Atlas {
        let size = kind.sizes().0;
        Atlas {
            gpu: None,
            kind,
            size,
            pixels: None,
            waiting: Vec::new(),
            shelves: Shelves::new(size),
            full: false,
            lost: false,
            generation: 0,
        }
    }

    /// A new atlas behind the shared pointer that the renderer and the text system hold.
    pub fn shared(kind: Kind) -> SharedAtlas {
        Rc::new(RefCell::new(Atlas::new(kind)))
    }

    /// The device is there: what was written goes into a texture of it. Only
    /// the first call does anything. [`Atlas::move_to`] is for a device that takes the place of another.
    pub fn settle(&mut self, gpu: &Gpu) {
        if self.gpu.is_some() {
            return;
        }
        self.gpu = Some(gpu.clone());
        let waiting = std::mem::take(&mut self.waiting);
        if waiting.is_empty() {
            return;
        }
        if !self.install(self.size) {
            return self.lose();
        }
        for ([x, y, w, h], bytes) in waiting {
            self.write(x, y, w, h, &bytes);
        }
    }

    /// The side in pixels, as it is now or will start.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Counts the changes of the whole: a new texture, a grown one, or one that started over.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// What the shaders read, once the texture is made.
    pub fn view(&self) -> Option<&Com<ID3D11ShaderResourceView>> {
        self.pixels.as_ref().map(|p| &p.view)
    }

    /// Finds room for a `w` by `h` rectangle. The texture is made, and it
    /// grows until the rectangle fits or it is the largest size. An atlas whose texture the
    /// GPU did not make is full: the rectangle may find room when it starts over.
    pub fn allocate(&mut self, w: usize, h: usize) -> Room {
        let limit = self.kind.sizes().1;
        if w + 1 > limit || h + 1 > limit {
            return Room::Never;
        }
        if self.gpu.is_some() && self.pixels.is_none() && !self.install(self.size) {
            self.full = true;
            return Room::Full;
        }
        loop {
            if let Some((x, y)) = self.shelves.allocate(w, h) {
                return Room::At(x, y);
            }
            if self.size >= limit || !self.install(self.size * 2) {
                self.full = true;
                return Room::Full;
            }
            self.shelves.grow(self.size);
        }
    }

    /// Writes `bytes`, `h` rows packed tightly and `w` pixels wide, into the
    /// rectangle at (x, y), which was just allocated.
    pub fn write(&mut self, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        match (&self.gpu, &self.pixels) {
            (Some(gpu), Some(pixels)) => gpu.write_pixels(&pixels.texture, [x, y, w, h], bytes),
            (None, _) => self.waiting.push(([x, y, w, h], bytes.to_vec())),
            (Some(_), None) => {}
        }
    }

    /// Gives the texture back and starts over, empty and at the starting size.
    pub fn release(&mut self) {
        if self.pixels.take().is_some() || !self.waiting.is_empty() {
            self.start_empty(self.kind.sizes().0);
        }
    }

    /// Starts over, empty, when an allocation found no room at the largest
    /// size, or when the pixels were lost. Returns whether it did.
    pub fn start_over_if_full(&mut self) -> bool {
        if !self.full {
            return false;
        }
        self.start_empty(self.size);
        if let (Some(gpu), Some(pixels)) = (&self.gpu, &self.pixels) {
            clear(gpu, &pixels.texture);
        }
        true
    }

    /// The device is gone and `gpu` takes its place: the pixels are lost, and
    /// every place handed out is stale until the text is drawn anew. So is what found no room.
    pub fn move_to(&mut self, gpu: &Gpu) {
        self.settle(gpu);
        self.gpu = Some(gpu.clone());
        if self.pixels.is_some() || self.full {
            self.lose();
        }
    }

    fn lose(&mut self) {
        self.pixels = None;
        self.start_empty(self.kind.sizes().0);
        (self.full, self.lost) = (true, true);
    }

    /// Whether the pixels were lost with their device since the last call.
    /// The text system then says that it is out of room, so that the page draws its text anew.
    pub fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }

    fn start_empty(&mut self, size: usize) {
        self.size = size;
        self.shelves = Shelves::new(size);
        self.waiting = Vec::new();
        self.full = false;
        self.generation += 1;
    }

    /// Makes an empty texture of `size` pixels a side with the texels of the
    /// one before where they were. False, and nothing changed, when the GPU has no memory for it.
    /// Before there is a device it only takes note of the size.
    fn install(&mut self, size: usize) -> bool {
        if let Some(gpu) = &self.gpu {
            let bind = BIND_SHADER_RESOURCE | BIND_RENDER_TARGET;
            let Ok(texture) = gpu.texture(size, size, self.kind.format(), bind) else { return false };
            let Ok(view) = gpu.view(&texture) else { return false };
            clear(gpu, &texture);
            if let Some(old) = &self.pixels {
                gpu.copy(&old.texture, [0, 0, self.size, self.size], &texture, [0, 0]);
            }
            self.pixels = Some(Pixels { texture, view });
        }
        self.size = size;
        self.generation += 1;
        true
    }

    /// The bytes of the `w` by `h` rectangle at (x, y), rows packed tightly.
    /// Empty when there is no texture yet.
    #[cfg(test)]
    pub fn read(&self, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
        let (Some(gpu), Some(pixels)) = (&self.gpu, &self.pixels) else { return Vec::new() };
        gpu.read(&pixels.texture, [x, y, w, h]).expect("a texture that can be read")
    }
}

/// Fills `texture` with nothing: memory of the GPU holds anything when it is new.
fn clear(gpu: &Gpu, texture: &Texture) {
    if let Ok(target) = gpu.target(texture) {
        gpu.clear(&target, [0.; 4]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Renderer;

    fn atlas(kind: Kind) -> SharedAtlas {
        let (mask, colour) = Renderer::new().expect("a renderer").atlases();
        if kind == Kind::Mask { mask } else { colour }
    }

    fn at(room: Room) -> (usize, usize) {
        match room {
            Room::At(x, y) => (x, y),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn the_mask_atlas_starts_at_512_and_the_colour_one_at_256_when_made() {
        for (kind, side) in [(Kind::Mask, 512), (Kind::Colour, 256)] {
            let atlas = atlas(kind);
            let mut atlas = atlas.borrow_mut();
            assert!(atlas.view().is_none(), "nothing is made before the first rectangle");
            at(atlas.allocate(1, 1));
            assert!(atlas.view().is_some());
            assert_eq!(atlas.size(), side);
        }
    }

    #[test]
    fn the_largest_size_is_4096_for_masks_and_2048_for_colour() {
        let mask = atlas(Kind::Mask);
        let mut mask = mask.borrow_mut();
        assert_eq!(mask.allocate(4096, 1), Room::Never, "4097 pixels do not fit");
        assert!(mask.view().is_none(), "a rectangle that never fits makes nothing");
        assert!(!mask.start_over_if_full(), "and starts nothing over");
        let colour = atlas(Kind::Colour);
        let mut colour = colour.borrow_mut();
        assert_eq!(colour.allocate(2048, 1), Room::Never);
        at(colour.allocate(2047, 1));
        assert_eq!(colour.size(), 2048);
        at(mask.allocate(3000, 3000));
        assert_eq!(mask.size(), 4096);
    }

    #[test]
    fn a_grown_atlas_keeps_its_pixels_where_they_were_and_is_empty_elsewhere() {
        for kind in [Kind::Mask, Kind::Colour] {
            let atlas = atlas(kind);
            let mut atlas = atlas.borrow_mut();
            let (x, y) = at(atlas.allocate(200, 10));
            let bytes = 2000 * kind.format().bytes();
            atlas.write(x, y, 200, 10, &vec![0xab; bytes]);
            let before = (atlas.size(), atlas.generation());
            at(atlas.allocate(600, 600));
            assert_eq!((before.0 < 600, atlas.size()), (true, 1024));
            assert!(atlas.generation() > before.1);
            assert!(atlas.read(x, y, 200, 10).iter().all(|&b| b == 0xab));
            assert!(atlas.read(0, 20, 1024, 1004).iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn a_full_atlas_starts_over_empty_and_once() {
        let atlas = atlas(Kind::Mask);
        let mut atlas = atlas.borrow_mut();
        let (x, y) = at(atlas.allocate(4000, 4000));
        atlas.write(x, y, 4000, 4000, &vec![0x5a; 4000 * 4000]);
        assert_eq!(atlas.allocate(4000, 4000), Room::Full, "no room at 4096");
        let before = atlas.generation();
        assert!(atlas.start_over_if_full());
        assert!(atlas.generation() > before, "the places are stale");
        assert!(!atlas.start_over_if_full(), "one start over per full atlas");
        assert_eq!(at(atlas.allocate(4000, 4000)), (0, 0));
        assert!(atlas.read(0, 0, 4096, 4096).iter().all(|&b| b == 0));
    }

    #[test]
    fn what_is_written_before_there_is_a_device_is_in_the_texture_after() {
        let gpu = Gpu::new(false).expect("a device");
        for kind in [Kind::Mask, Kind::Colour] {
            let mut atlas = Atlas::new(kind);
            let bytes = |value: u8, pixels: usize| vec![value; pixels * kind.format().bytes()];
            let first = at(atlas.allocate(200, 10));
            atlas.write(first.0, first.1, 200, 10, &bytes(0x11, 2000));
            // Too large for the first size.
            let second = at(atlas.allocate(600, 600));
            atlas.write(second.0, second.1, 600, 600, &bytes(0x22, 360_000));
            assert!(atlas.view().is_none() && atlas.size() == 1024);
            atlas.settle(&gpu);
            assert!(atlas.view().is_some() && !atlas.take_lost());
            assert_eq!(atlas.read(first.0, first.1, 200, 10), bytes(0x11, 2000));
            assert_eq!(atlas.read(second.0, second.1, 600, 600), bytes(0x22, 360_000));
            let third = at(atlas.allocate(20, 20));
            atlas.write(third.0, third.1, 20, 20, &bytes(0x33, 400));
            atlas.settle(&gpu);
            assert_eq!(atlas.read(third.0, third.1, 20, 20), bytes(0x33, 400), "one device is enough");
        }
    }

    #[test]
    fn an_atlas_released_before_there_is_a_device_has_nothing_to_write() {
        let mut atlas = Atlas::new(Kind::Mask);
        let (x, y) = at(atlas.allocate(4, 4));
        atlas.write(x, y, 4, 4, &[7; 16]);
        atlas.release();
        atlas.settle(&Gpu::new(false).expect("a device"));
        assert!(atlas.view().is_none());
        assert_eq!(at(atlas.allocate(4, 4)), (0, 0));
        assert_eq!(atlas.read(0, 0, 4, 4), [0; 16]);
    }

    #[test]
    fn a_released_atlas_has_no_texture_and_starts_at_its_first_size() {
        let atlas = atlas(Kind::Mask);
        let mut atlas = atlas.borrow_mut();
        at(atlas.allocate(600, 600));
        atlas.release();
        assert!(atlas.view().is_none() && atlas.read(0, 0, 1, 1).is_empty());
        assert_eq!(atlas.size(), 512);
    }

    #[test]
    fn an_atlas_whose_device_is_gone_says_so_once_and_starts_over() {
        let atlas = atlas(Kind::Mask);
        let mut atlas = atlas.borrow_mut();
        let gpu = Gpu::new(false).expect("a device");
        atlas.move_to(&gpu);
        assert!(!atlas.take_lost(), "an atlas with no pixels has none to lose");
        at(atlas.allocate(600, 600));
        atlas.move_to(&gpu);
        assert!(atlas.take_lost() && !atlas.take_lost());
        assert!(atlas.view().is_none());
        assert!(atlas.start_over_if_full(), "as when it was full");
        assert_eq!((at(atlas.allocate(1, 1)), atlas.size()), ((0, 0), 512));
    }
}
