//! Atlas space: rectangles packed into shelves, and the textures they live in.

use std::cell::OnceCell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureUsage};

use crate::renderer::{Device, Texture};

/// Side of the colour atlas, in pixels. Emoji are RGBA, four bytes a pixel.
pub const COLOR_ATLAS_SIZE: usize = 1024;

struct Shelf {
    y: usize,
    h: usize,
    x: usize,
}

/// Packs rectangles into a square of `size` pixels, one shelf at a time. A
/// rectangle joins the first shelf that is about its height, else it opens a
/// new shelf below the others. Each one leaves a pixel free on its right and
/// below, so that neighbours never touch.
pub struct Shelves {
    size: usize,
    shelves: Vec<Shelf>,
    next_y: usize,
}

impl Shelves {
    pub fn new(size: usize) -> Self {
        Shelves { size, shelves: Vec::new(), next_y: 0 }
    }

    /// The top-left corner of a `w` by `h` rectangle. `None` when it fits nowhere.
    pub fn allocate(&mut self, w: usize, h: usize) -> Option<(usize, usize)> {
        let (w_pad, h_pad) = (w + 1, h + 1);
        for shelf in &mut self.shelves {
            if h_pad <= shelf.h && shelf.h <= h_pad + h_pad / 2 + 2 && shelf.x + w_pad <= self.size {
                let at = (shelf.x, shelf.y);
                shelf.x += w_pad;
                return Some(at);
            }
        }
        if self.next_y + h_pad > self.size || w_pad > self.size {
            return None;
        }
        let y = self.next_y;
        self.next_y += h_pad;
        self.shelves.push(Shelf { y, h: h_pad, x: w_pad });
        Some((0, y))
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

/// The colour atlas. Its texture is made by the first emoji drawn, so an app
/// without emoji never makes it. The renderer and the text system share one.
#[derive(Clone)]
pub struct ColorAtlas {
    device: Retained<Device>,
    texture: Rc<OnceCell<Retained<Texture>>>,
}

impl ColorAtlas {
    pub fn new(device: Retained<Device>) -> Self {
        ColorAtlas { device, texture: Rc::new(OnceCell::new()) }
    }

    /// The texture, once an emoji has been drawn.
    pub fn get(&self) -> Option<&Retained<Texture>> {
        self.texture.get()
    }

    /// The texture, made now if it does not exist yet. `None` when Metal
    /// cannot make it.
    pub fn make(&self) -> Option<&Retained<Texture>> {
        if self.texture.get().is_none() {
            let texture = texture(&self.device, MTLPixelFormat::RGBA8Unorm, COLOR_ATLAS_SIZE)?;
            let _ = self.texture.set(texture);
        }
        self.texture.get()
    }
}

#[cfg(test)]
mod tests {
    use super::Shelves;

    /// Every rectangle that fits, as (x, y, w, h), with its padding.
    fn placed(shelves: &mut Shelves, sizes: &[(usize, usize)]) -> Vec<(usize, usize, usize, usize)> {
        sizes.iter().filter_map(|&(w, h)| shelves.allocate(w, h).map(|(x, y)| (x, y, w, h))).collect()
    }

    #[test]
    fn rectangles_never_overlap_even_with_their_padding() {
        let mut shelves = Shelves::new(64);
        let sizes: Vec<(usize, usize)> = (0..40).map(|i| (3 + i % 7, 4 + (i * 5) % 9)).collect();
        let rects = placed(&mut shelves, &sizes);
        assert!(rects.len() > 20);
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                let apart = a.0 + a.2 < b.0 || b.0 + b.2 < a.0 || a.1 + a.3 < b.1 || b.1 + b.3 < a.1;
                assert!(apart, "{a:?} and {b:?} touch");
            }
            assert!(a.0 + a.2 <= 64 && a.1 + a.3 <= 64);
        }
    }

    #[test]
    fn a_rectangle_wider_than_the_square_or_a_full_square_gives_none() {
        let mut shelves = Shelves::new(16);
        assert_eq!(shelves.allocate(16, 2), None);
        assert_eq!(shelves.allocate(4, 16), None);
        assert_eq!(shelves.allocate(4, 4), Some((0, 0)));
    }
}
