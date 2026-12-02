//! Atlas space: rectangles packed into shelves, and the textures they live in.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2_metal::{MTLDevice, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize, MTLTexture, MTLTextureDescriptor, MTLTextureUsage};

use weft::Shelves;

use crate::renderer::{Device, Texture};

/// The two atlases. The mask one holds letters and icons, one byte a pixel.
/// The colour one holds emoji, four bytes a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Mask,
    Colour,
}

impl Kind {
    fn format(self) -> MTLPixelFormat {
        match self {
            Kind::Mask => MTLPixelFormat::R8Unorm,
            Kind::Colour => MTLPixelFormat::RGBA8Unorm,
        }
    }

    fn bytes(self) -> usize {
        match self {
            Kind::Mask => 1,
            Kind::Colour => 4,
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

/// A square texture the shaders read, with the shelves that pack it. It
/// grows by doubling, up to its largest size, and when it is full there it
/// starts over empty.
pub struct Atlas {
    device: Retained<Device>,
    kind: Kind,
    limit: usize,
    size: usize,
    texture: Option<Retained<Texture>>,
    shelves: Shelves,
    /// Set when a rectangle found no room at the largest size.
    full: bool,
}

/// An atlas shared by the renderer, which reads it, and the text system, which writes it.
pub type SharedAtlas = Rc<RefCell<Atlas>>;

/// What an atlas does with a rectangle.
#[derive(Debug, PartialEq)]
pub enum Room {
    /// The top-left corner of the rectangle.
    At(usize, usize),
    /// Larger than the largest atlas, so it never fits.
    Never,
    /// No room at the largest size. The atlas starts over at its next
    /// `start_over_if_full`.
    Full,
}

impl Atlas {
    /// An atlas with no texture yet. `make` or the first rectangle makes it.
    pub fn new(device: &Retained<Device>, kind: Kind) -> Atlas {
        let (start, limit) = kind.sizes();
        Atlas { device: device.clone(), kind, limit, size: start, texture: None, shelves: Shelves::new(start), full: false }
    }

    pub fn shared(device: &Retained<Device>, kind: Kind) -> SharedAtlas {
        Rc::new(RefCell::new(Atlas::new(device, kind)))
    }

    /// The texture, once it is made.
    pub fn texture(&self) -> Option<&Retained<Texture>> {
        self.texture.as_ref()
    }

    /// The side of the texture in pixels, as it is now.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Makes the texture at the starting size, unless it exists. False when
    /// Metal cannot make it.
    pub fn make(&mut self) -> bool {
        if self.texture.is_none() {
            self.texture = texture(&self.device, self.kind.format(), self.size);
        }
        self.texture.is_some()
    }

    /// Finds room for a `w` by `h` rectangle. The texture grows until the
    /// rectangle fits or it is the largest size.
    pub fn allocate(&mut self, w: usize, h: usize) -> Room {
        if w + 1 > self.limit || h + 1 > self.limit {
            return Room::Never;
        }
        if !self.make() {
            return Room::Full;
        }
        loop {
            if let Some((x, y)) = self.shelves.allocate(w, h) {
                return Room::At(x, y);
            }
            if self.size >= self.limit {
                self.full = true;
                return Room::Full;
            }
            if !self.grow() {
                return Room::Full;
            }
        }
    }

    /// Doubles the side, up to the largest. What the atlas holds stays at the
    /// same place. The old texture is dropped; frames in flight keep it.
    fn grow(&mut self) -> bool {
        let size = (self.size * 2).min(self.limit);
        let Some(texture) = texture(&self.device, self.kind.format(), size) else { return false };
        if let Some(old) = &self.texture {
            let bytes = read(old, self.size, self.size, self.kind.bytes());
            write_region(&texture, 0, 0, self.size, self.size, &bytes);
        }
        self.texture = Some(texture);
        self.size = size;
        self.shelves.grow(size);
        true
    }

    /// Starts over, empty, when an allocation found no room at the largest
    /// size. The texture is made again: frames in flight still read the old
    /// one. Returns whether it did.
    pub fn start_over_if_full(&mut self) -> bool {
        if !self.full {
            return false;
        }
        let Some(texture) = texture(&self.device, self.kind.format(), self.size) else { return false };
        self.full = false;
        self.texture = Some(texture);
        self.shelves = Shelves::new(self.size);
        true
    }

    /// Writes `bytes`, `h` rows packed tightly, into the rectangle at (x, y)
    /// that is `w` pixels wide. The rectangle was just allocated, so no frame
    /// in flight reads it.
    pub fn write(&self, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        if let Some(texture) = &self.texture {
            write_region(texture, x, y, w, h, bytes);
        }
    }
}

/// A square texture the shaders read.
pub fn texture(device: &Device, format: MTLPixelFormat, size: usize) -> Option<Retained<Texture>> {
    let desc = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format, size, size, false)
    };
    desc.setUsage(MTLTextureUsage::ShaderRead);
    device.newTextureWithDescriptor(&desc)
}

/// The bytes of the top-left `w` by `h` pixels of `texture`, rows packed tightly.
fn read(texture: &Texture, w: usize, h: usize, bytes_per_pixel: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; w * h * bytes_per_pixel];
    let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
    if let Some(pointer) = NonNull::new(bytes.as_mut_ptr().cast()) {
        unsafe { texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(pointer, w * bytes_per_pixel, region, 0) };
    }
    bytes
}

fn write_region(texture: &Texture, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
    let region = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            region,
            0,
            NonNull::new(bytes.as_ptr() as *mut _).unwrap(),
            bytes.len() / h,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> Retained<Device> {
        objc2_metal::MTLCreateSystemDefaultDevice().expect("a Metal device")
    }

    /// The bytes of the `w` by `h` pixels at (x, y) of the mask texture `atlas` holds.
    fn pixels(atlas: &Atlas, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
        let texture = atlas.texture().expect("a texture");
        let mut bytes = vec![0u8; w * h];
        let region = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        let pointer = NonNull::new(bytes.as_mut_ptr().cast()).unwrap();
        unsafe { texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(pointer, w, region, 0) };
        bytes
    }

    fn at(room: Room) -> (usize, usize) {
        match room {
            Room::At(x, y) => (x, y),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn the_mask_atlas_starts_at_512_and_the_colour_one_at_256_when_made() {
        let device = device();
        let mut mask = Atlas::new(&device, Kind::Mask);
        assert!(mask.make());
        assert_eq!(mask.size(), 512);
        let mut colour = Atlas::new(&device, Kind::Colour);
        assert!(colour.texture().is_none(), "nothing is made before the first rectangle");
        assert!(colour.make());
        assert_eq!(colour.size(), 256);
    }

    #[test]
    fn growing_keeps_every_byte_where_it_was() {
        let mut atlas = Atlas::new(&device(), Kind::Mask);
        let (x, y) = at(atlas.allocate(500, 10));
        atlas.write(x, y, 500, 10, &[0xAB; 5000]);
        assert_eq!(atlas.size(), 512);
        at(atlas.allocate(600, 600));
        assert_eq!(atlas.size(), 1024, "the second rectangle needed a larger square");
        assert!(pixels(&atlas, x, y, 500, 10).iter().all(|&b| b == 0xAB));
    }

    #[test]
    fn a_rectangle_larger_than_the_atlas_grows_it_until_it_fits() {
        let mut atlas = Atlas::new(&device(), Kind::Mask);
        at(atlas.allocate(1500, 10));
        assert_eq!(atlas.size(), 2048);
        at(atlas.allocate(3000, 3000));
        assert_eq!(atlas.size(), 4096);
    }

    #[test]
    fn the_largest_size_is_4096_for_masks_and_2048_for_colour() {
        let device = device();
        let mut mask = Atlas::new(&device, Kind::Mask);
        assert_eq!(mask.allocate(4096, 1), Room::Never, "4097 pixels do not fit");
        assert_eq!(mask.size(), 512, "a rectangle that never fits grows nothing");
        assert!(!mask.start_over_if_full(), "and starts nothing over");
        let mut colour = Atlas::new(&device, Kind::Colour);
        assert_eq!(colour.allocate(2048, 1), Room::Never);
        at(colour.allocate(2047, 1));
        assert_eq!(colour.size(), 2048);
    }

    #[test]
    fn a_full_atlas_starts_over_empty_and_the_old_texture_keeps_its_bytes() {
        let mut atlas = Atlas::new(&device(), Kind::Mask);
        let (x, y) = at(atlas.allocate(4000, 4000));
        atlas.write(x, y, 4000, 4000, &vec![0x5A; 4000 * 4000]);
        let in_flight = atlas.texture().expect("a texture").clone();
        assert_eq!(atlas.allocate(4000, 4000), Room::Full, "no room at 4096");
        assert!(atlas.start_over_if_full());
        assert!(!atlas.start_over_if_full(), "one start over per full atlas");
        assert_eq!(atlas.size(), 4096);
        assert_eq!(at(atlas.allocate(4000, 4000)), (0, 0));
        atlas.write(0, 0, 4000, 4000, &vec![0x33; 4000 * 4000]);
        assert!(pixels(&atlas, 0, 0, 16, 16).iter().all(|&b| b == 0x33));
        let old = Atlas { texture: Some(in_flight), ..Atlas::new(&device(), Kind::Mask) };
        assert!(pixels(&old, x, y, 16, 16).iter().all(|&b| b == 0x5A), "a frame in flight still reads the old bytes");
    }
}
