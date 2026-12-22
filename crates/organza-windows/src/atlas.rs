//! Atlas space: rectangles packed into shelves, and the pixels they hold.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{Room, Shelves};

/// The two atlases. The mask one holds letters and icons, one byte a pixel.
/// The colour one holds emoji, four bytes a pixel: RGBA, premultiplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Mask,
    Colour,
}

impl Kind {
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

/// A square of pixels the shaders read, with the shelves that pack it. It
/// grows by doubling, up to its largest size, and when it is full there it
/// starts over empty.
pub struct Atlas {
    kind: Kind,
    size: usize,
    pixels: Vec<u8>,
    shelves: Shelves,
    /// Set when a rectangle found no room at the largest size.
    full: bool,
    /// Counts the changes that make places handed out before stale or move the pixels.
    generation: u64,
}

/// An atlas shared by the renderer, which reads it, and the text system, which writes it.
pub type SharedAtlas = Rc<RefCell<Atlas>>;

impl Atlas {
    /// An atlas with no pixels yet. The first rectangle makes them.
    pub fn new(kind: Kind) -> Atlas {
        let size = kind.sizes().0;
        Atlas { kind, size, pixels: Vec::new(), shelves: Shelves::new(size), full: false, generation: 0 }
    }

    /// A new atlas behind the shared pointer that the renderer and the text system hold.
    pub fn shared(kind: Kind) -> SharedAtlas {
        Rc::new(RefCell::new(Atlas::new(kind)))
    }

    /// The side in pixels, as it is now or will start.
    #[cfg_attr(not(test), expect(dead_code, reason = "the renderer will read it"))]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Counts the changes of the whole: a grown atlas, or one that started over.
    #[cfg_attr(not(test), expect(dead_code, reason = "the renderer will read it"))]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Finds room for a `w` by `h` rectangle, and grows until it fits or the atlas is the largest size.
    pub fn allocate(&mut self, w: usize, h: usize) -> Room {
        let limit = self.kind.sizes().1;
        if w + 1 > limit || h + 1 > limit {
            return Room::Never;
        }
        self.pixels.resize(self.size * self.size * self.kind.bytes(), 0);
        loop {
            if let Some((x, y)) = self.shelves.allocate(w, h) {
                return Room::At(x, y);
            }
            if self.size >= limit {
                self.full = true;
                return Room::Full;
            }
            self.grow();
        }
    }

    /// Writes `bytes`, `h` rows packed tightly and `w` pixels wide, into the
    /// rectangle at (x, y), which was just allocated.
    pub fn write(&mut self, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        let (each, side) = (self.kind.bytes(), self.size);
        for (row, line) in bytes.chunks_exact(w * each).take(h).enumerate() {
            let at = ((y + row) * side + x) * each;
            self.pixels[at..at + line.len()].copy_from_slice(line);
        }
    }

    /// Gives the pixels back and starts over, empty and at the starting size.
    pub fn release(&mut self) {
        if !self.pixels.is_empty() {
            *self = Atlas { generation: self.generation + 1, ..Atlas::new(self.kind) };
        }
    }

    /// Starts over, empty, when an allocation found no room at the largest
    /// size. Returns whether it did.
    pub fn start_over_if_full(&mut self) -> bool {
        if !std::mem::take(&mut self.full) {
            return false;
        }
        self.shelves = Shelves::new(self.size);
        self.pixels.fill(0);
        self.generation += 1;
        true
    }

    /// Doubles the side. The pixels stay where they are.
    fn grow(&mut self) {
        let (old, each) = (self.size, self.kind.bytes());
        self.size = old * 2;
        let mut pixels = vec![0; self.size * self.size * each];
        for (from, to) in self.pixels.chunks_exact(old * each).zip(pixels.chunks_exact_mut(self.size * each)) {
            to[..from.len()].copy_from_slice(from);
        }
        self.pixels = pixels;
        self.shelves.grow(self.size);
        self.generation += 1;
    }

    /// The bytes of the `w` by `h` rectangle at (x, y), rows packed tightly.
    /// Empty when there are no pixels yet.
    #[cfg(test)]
    pub fn read(&self, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
        if self.pixels.is_empty() {
            return Vec::new();
        }
        let each = self.kind.bytes();
        let row = |row: usize| ((y + row) * self.size + x) * each;
        (0..h).flat_map(|at| self.pixels[row(at)..row(at) + w * each].to_vec()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grown_atlas_keeps_its_pixels_where_they_were() {
        let mut atlas = Atlas::new(Kind::Mask);
        let Room::At(x, y) = atlas.allocate(2, 2) else { panic!("room in an empty atlas") };
        atlas.write(x, y, 2, 2, &[1, 2, 3, 4]);
        let before = atlas.generation();
        assert!(matches!(atlas.allocate(600, 600), Room::At(..)));
        assert_eq!((atlas.size(), atlas.read(x, y, 2, 2)), (1024, vec![1, 2, 3, 4]));
        assert!(atlas.generation() > before);
    }

    #[test]
    fn a_rectangle_that_never_fits_is_refused_and_a_full_atlas_starts_over_once() {
        let mut atlas = Atlas::new(Kind::Colour);
        assert!(matches!(atlas.allocate(4096, 1), Room::Never));
        assert!(matches!(atlas.allocate(2000, 2000), Room::At(..)));
        assert!(matches!(atlas.allocate(2000, 2000), Room::Full));
        assert!(atlas.start_over_if_full());
        assert!(!atlas.start_over_if_full());
        assert!(matches!(atlas.allocate(2000, 2000), Room::At(..)));
    }
}
