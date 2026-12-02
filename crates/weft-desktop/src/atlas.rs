//! Atlas space: rectangles packed into shelves, and the textures they live in.

use std::cell::RefCell;
use std::rc::Rc;

use weft::{Room, Shelves};

/// The two atlases. The mask one holds letters and icons, one byte a pixel.
/// The colour one holds emoji, four bytes a pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Mask,
    Colour,
}

impl Kind {
    fn format(self) -> wgpu::TextureFormat {
        match self {
            Kind::Mask => wgpu::TextureFormat::R8Unorm,
            Kind::Colour => wgpu::TextureFormat::Rgba8Unorm,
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
    device: wgpu::Device,
    queue: wgpu::Queue,
    kind: Kind,
    limit: usize,
    size: usize,
    texture: Option<wgpu::Texture>,
    view: Option<wgpu::TextureView>,
    shelves: Shelves,
    /// Set when a rectangle found no room at the largest size.
    full: bool,
    /// Counts the texture changes, so that bind groups know to be made again.
    generation: u64,
}

/// An atlas shared by the renderer, which reads it, and the text system, which writes it.
pub type SharedAtlas = Rc<RefCell<Atlas>>;

impl Atlas {
    /// An atlas with no texture yet. The first rectangle makes it.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, kind: Kind) -> Atlas {
        let (start, largest) = kind.sizes();
        let largest = largest.min(device.limits().max_texture_dimension_2d as usize);
        let start = start.min(largest);
        Atlas {
            device: device.clone(),
            queue: queue.clone(),
            kind,
            limit: largest,
            size: start,
            texture: None,
            view: None,
            shelves: Shelves::new(start),
            full: false,
            generation: 0,
        }
    }

    /// A new atlas behind the shared pointer that the renderer and the text system hold.
    pub fn shared(device: &wgpu::Device, queue: &wgpu::Queue, kind: Kind) -> SharedAtlas {
        Rc::new(RefCell::new(Atlas::new(device, queue, kind)))
    }

    /// The view the shaders read, once the texture is made.
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.view.as_ref()
    }

    /// The side of the texture in pixels, as it is now or will start.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Counts the changes of the texture: a new texture, a grown one or one
    /// that started over.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Finds room for a `w` by `h` rectangle. The texture is made, and it
    /// grows until the rectangle fits or it is the largest size.
    pub fn allocate(&mut self, w: usize, h: usize) -> Room {
        if w + 1 > self.limit || h + 1 > self.limit {
            return Room::Never;
        }
        self.make();
        loop {
            if let Some((x, y)) = self.shelves.allocate(w, h) {
                return Room::At(x, y);
            }
            if self.size >= self.limit {
                self.full = true;
                return Room::Full;
            }
            self.grow();
        }
    }

    /// Writes `bytes`, `h` rows packed tightly and `w` pixels wide, into the
    /// rectangle at (x, y). The rectangle was just allocated, so no frame in
    /// flight reads it.
    pub fn write(&self, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        let Some(texture) = &self.texture else { return };
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * self.kind.bytes()) as u32), rows_per_image: Some(h as u32) };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x as u32, y: y as u32, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            layout,
            wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        );
    }

    /// Starts over, empty, when an allocation found no room at the largest
    /// size. The texture is made again: frames in flight still read the old
    /// one. Returns whether it did.
    pub fn start_over_if_full(&mut self) -> bool {
        if !self.full {
            return false;
        }
        self.full = false;
        self.shelves = Shelves::new(self.size);
        self.install(self.size);
        true
    }

    /// Makes the texture at the current size, unless it exists.
    fn make(&mut self) {
        if self.texture.is_none() {
            self.install(self.size);
        }
    }

    /// Doubles the side, up to the largest. The texels stay where they are:
    /// the old texture is copied into the new one before the frames read it.
    fn grow(&mut self) {
        let size = (self.size * 2).min(self.limit);
        let old = self.texture.take();
        self.size = size;
        self.shelves.grow(size);
        self.install(size);
        let (Some(old), Some(new)) = (old, self.texture.as_ref()) else { return };
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("weft atlas growth") });
        let extent = wgpu::Extent3d { width: old.width(), height: old.height(), depth_or_array_layers: 1 };
        encoder.copy_texture_to_texture(whole(&old), whole(new), extent);
        self.queue.submit([encoder.finish()]);
    }

    /// The bytes of the `w` by `h` rectangle at (x, y), rows packed tightly,
    /// read back from the GPU. Empty when the texture is not made yet.
    #[cfg(test)]
    pub fn read(&self, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
        let Some(texture) = &self.texture else { return Vec::new() };
        let row = (w * self.kind.bytes()).next_multiple_of(256);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("weft atlas readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("weft atlas readback") });
        let source = wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x: x as u32, y: y as u32, z: 0 },
            aspect: wgpu::TextureAspect::All,
        };
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(h as u32) };
        let size = wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
        encoder.copy_texture_to_buffer(source, wgpu::TexelCopyBufferInfo { buffer: &staging, layout }, size);
        self.queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let _ = receiver.recv();
        let mapped = slice.get_mapped_range().expect("a mapped readback");
        let bytes = mapped.chunks_exact(row).take(h).flat_map(|line| line[..w * self.kind.bytes()].to_vec()).collect();
        drop(mapped);
        staging.unmap();
        bytes
    }

    /// Makes a texture of `size` pixels a side, empty, and makes it the one
    /// the atlas uses. Frames in flight keep the old one alive.
    fn install(&mut self, size: usize) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("weft atlas"),
            size: wgpu::Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.kind.format(),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.view = Some(texture.create_view(&wgpu::TextureViewDescriptor::default()));
        self.texture = Some(texture);
        self.size = size;
        self.generation += 1;
    }
}

/// The copy info of a whole texture, at its first texel and mip level.
fn whole(texture: &wgpu::Texture) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }
}

#[cfg(test)]
mod tests {
    use weft::Room;

    use super::*;
    use crate::renderer::Renderer;

    fn gpu() -> Renderer {
        Renderer::new().expect("a wgpu renderer")
    }

    fn at(room: Room) -> (usize, usize) {
        match room {
            Room::At(x, y) => (x, y),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn the_mask_atlas_starts_at_512_and_the_colour_one_at_256_when_made() {
        let renderer = gpu();
        let (device, queue) = renderer.gpu();
        let mut mask = Atlas::new(device, queue, Kind::Mask);
        assert!(mask.view().is_none(), "nothing is made before the first rectangle");
        at(mask.allocate(1, 1));
        assert!(mask.view().is_some());
        assert_eq!(mask.size(), 512);
        let mut colour = Atlas::new(device, queue, Kind::Colour);
        at(colour.allocate(1, 1));
        assert_eq!(colour.size(), 256);
    }

    #[test]
    fn the_largest_size_is_4096_for_masks_and_2048_for_colour() {
        let renderer = gpu();
        let (device, queue) = renderer.gpu();
        let mut mask = Atlas::new(device, queue, Kind::Mask);
        assert_eq!(mask.allocate(4096, 1), Room::Never, "4097 pixels do not fit");
        assert!(mask.view().is_none(), "a rectangle that never fits makes nothing");
        assert!(!mask.start_over_if_full(), "and starts nothing over");
        let mut colour = Atlas::new(device, queue, Kind::Colour);
        assert_eq!(colour.allocate(2048, 1), Room::Never);
        at(colour.allocate(2047, 1));
        assert_eq!(colour.size(), 2048);
        at(mask.allocate(3000, 3000));
        assert_eq!(mask.size(), 4096);
    }

    #[test]
    fn growing_keeps_every_byte_where_it_was() {
        let renderer = gpu();
        let (device, queue) = renderer.gpu();
        let mut atlas = Atlas::new(device, queue, Kind::Mask);
        let (x, y) = at(atlas.allocate(500, 10));
        atlas.write(x, y, 500, 10, &[0xAB; 5000]);
        at(atlas.allocate(600, 600));
        assert_eq!(atlas.size(), 1024, "the second rectangle needed a larger square");
        assert!(atlas.read(x, y, 500, 10).iter().all(|&b| b == 0xAB));
    }

    #[test]
    fn a_full_atlas_starts_over_empty_and_once() {
        let renderer = gpu();
        let (device, queue) = renderer.gpu();
        let mut atlas = Atlas::new(device, queue, Kind::Mask);
        let (x, y) = at(atlas.allocate(4000, 4000));
        atlas.write(x, y, 4000, 4000, &vec![0x5A; 4000 * 4000]);
        assert_eq!(atlas.allocate(4000, 4000), Room::Full, "no room at 4096");
        let before = atlas.generation();
        assert!(atlas.start_over_if_full());
        assert!(atlas.generation() > before, "the groups learn of the new texture");
        assert!(!atlas.start_over_if_full(), "one start over per full atlas");
        assert_eq!(at(atlas.allocate(4000, 4000)), (0, 0));
    }
}
