//! Atlas space: rectangles packed into shelves, and what is written to them.
//!
//! An atlas holds no texture. It keeps what was written since the last frame, and
//! the renderer copies that to a texture of its own at the start of the next one.
//! So a page can be laid out while the device is still being made.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{Room, Shelves};

/// The two atlases. The mask one holds letters and icons, one byte a pixel.
/// The colour one holds emoji, four bytes a pixel: RGBA, premultiplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Letters and icons.
    Mask,
    /// Emoji.
    Colour,
}

impl Kind {
    /// The side the atlas starts with and the largest it grows to, in pixels.
    fn sizes(self) -> (usize, usize) {
        match self {
            Kind::Mask => (512, 4096),
            Kind::Colour => (256, 2048),
        }
    }

    /// The bytes of a pixel.
    pub fn bytes(self) -> usize {
        match self {
            Kind::Mask => 1,
            Kind::Colour => 4,
        }
    }
}

/// Rows written to a rectangle [x, y, w, h], packed, from `at` on in [`Writes::bytes`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Write {
    /// Where it goes: x, y, width and height.
    pub rect: [usize; 4],
    /// Where its first byte is.
    pub at: usize,
}

/// What was written since the last frame, in order.
#[derive(Default)]
pub struct Writes {
    /// The rectangles.
    pub list: Vec<Write>,
    /// The pixels of all of them.
    pub bytes: Vec<u8>,
}

/// More bytes than this are given back once they were copied.
const KEPT: usize = 64 << 10;

/// A square of pixels that the shaders read, with the shelves that pack it. It
/// grows by doubling, up to its largest size, and when it is full there it
/// starts over empty.
pub struct Atlas {
    kind: Kind,
    size: usize,
    /// Whether anything found room since it was made or given back.
    used: bool,
    /// Whether the pixels before the writes are to be cleared, and not kept.
    emptied: bool,
    writes: Writes,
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
    /// An atlas with no pixels yet.
    pub fn new(kind: Kind) -> Atlas {
        let size = kind.sizes().0;
        Atlas {
            kind,
            size,
            used: false,
            emptied: false,
            writes: Writes::default(),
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

    /// What it holds.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The side in pixels, as it is now or will start.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Whether it has pixels, so that it needs a texture.
    pub fn is_used(&self) -> bool {
        self.used
    }

    /// Counts the changes of the whole: its first pixels, a larger size, or a start over.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Finds room for a `w` by `h` rectangle. The atlas grows until the
    /// rectangle fits or it is the largest size.
    pub fn allocate(&mut self, w: usize, h: usize) -> Room {
        let limit = self.kind.sizes().1;
        if w + 1 > limit || h + 1 > limit {
            return Room::Never;
        }
        if !self.used {
            self.used = true;
            self.generation += 1;
        }
        loop {
            if let Some((x, y)) = self.shelves.allocate(w, h) {
                return Room::At(x, y);
            }
            if self.size >= limit {
                self.full = true;
                return Room::Full;
            }
            self.size *= 2;
            self.generation += 1;
            self.shelves.grow(self.size);
        }
    }

    /// Writes `bytes`, `h` rows packed tightly and `w` pixels wide, into the
    /// rectangle at (x, y), which was just allocated. Panics when they do not fit or are fewer.
    pub fn write(&mut self, x: usize, y: usize, w: usize, h: usize, bytes: &[u8]) {
        let size = w * h * self.kind.bytes();
        assert!(x + w <= self.size && y + h <= self.size, "a write outside of an atlas");
        assert!(bytes.len() >= size, "fewer pixels than the rectangle has");
        if size == 0 {
            return;
        }
        // A copy starts at a multiple of four bytes.
        let at = self.writes.bytes.len().next_multiple_of(4);
        self.writes.bytes.resize(at, 0);
        self.writes.bytes.extend_from_slice(&bytes[..size]);
        self.writes.list.push(Write { rect: [x, y, w, h], at });
    }

    /// What was written since [`Atlas::written`].
    pub fn writes(&self) -> &Writes {
        &self.writes
    }

    /// Whether the pixels of the last frame are to be cleared before the writes.
    pub fn is_emptied(&self) -> bool {
        self.emptied
    }

    /// The writes are in the texture, which is as large as the atlas.
    pub fn written(&mut self) {
        self.emptied = false;
        if self.writes.bytes.capacity() > KEPT {
            self.writes = Writes::default();
        }
        self.writes.list.clear();
        self.writes.bytes.clear();
    }

    /// Gives the pixels back and starts over, empty and at the starting size.
    pub fn release(&mut self) {
        if self.used {
            self.start_empty(self.kind.sizes().0);
            self.used = false;
        }
    }

    /// Starts over, empty, when an allocation found no room at the largest
    /// size, or when the pixels were lost. Returns whether it did.
    pub fn start_over_if_full(&mut self) -> bool {
        if !self.full {
            return false;
        }
        self.start_empty(self.size);
        true
    }

    /// The device is gone, and the pixels with it: every place handed out is
    /// stale until the text is drawn anew.
    pub fn lose(&mut self) {
        if self.used {
            self.release();
            (self.full, self.lost) = (true, true);
        }
    }

    /// Whether the pixels were lost with their device since the last call.
    /// The text system then says that it is out of room, so that the page draws its text anew.
    pub fn take_lost(&mut self) -> bool {
        std::mem::take(&mut self.lost)
    }

    fn start_empty(&mut self, size: usize) {
        self.size = size;
        self.shelves = Shelves::new(size);
        self.writes = Writes::default();
        self.full = false;
        self.emptied = true;
        self.generation += 1;
    }
}

impl crate::text::Atlas for Atlas {
    fn allocate(&mut self, width: usize, height: usize) -> Room {
        Atlas::allocate(self, width, height)
    }

    fn write(&mut self, x: usize, y: usize, width: usize, height: usize, pixels: &[u8]) {
        Atlas::write(self, x, y, width, height, pixels);
    }

    fn release(&mut self) {
        Atlas::release(self);
    }

    fn start_over_if_full(&mut self) -> bool {
        Atlas::start_over_if_full(self)
    }

    fn take_lost(&mut self) -> bool {
        Atlas::take_lost(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(room: Room) -> (usize, usize) {
        match room {
            Room::At(x, y) => (x, y),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn an_atlas_grows_to_its_largest_size_and_a_rectangle_beyond_it_never_fits() {
        for (kind, first, largest) in [(Kind::Mask, 512, 4096), (Kind::Colour, 256, 2048)] {
            let mut atlas = Atlas::new(kind);
            assert_eq!(atlas.allocate(largest, 1), Room::Never, "with the space around it it is one pixel too wide");
            assert!(!atlas.is_used(), "a rectangle that never fits asks for no texture");
            at(atlas.allocate(1, 1));
            assert_eq!((atlas.is_used(), atlas.size(), atlas.generation()), (true, first, 1));
            at(atlas.allocate(largest - 1, 1));
            assert_eq!(atlas.size(), largest);
            assert!(!atlas.start_over_if_full());
        }
    }

    #[test]
    fn a_full_atlas_starts_over_empty_and_once() {
        let mut atlas = Atlas::new(Kind::Mask);
        let (x, y) = at(atlas.allocate(4000, 4000));
        atlas.write(x, y, 1, 1, &[7]);
        assert_eq!(atlas.allocate(4000, 4000), Room::Full, "no room at 4096");
        let before = atlas.generation();
        assert!(atlas.start_over_if_full());
        assert!(atlas.is_emptied() && atlas.writes().list.is_empty(), "what was written has no place any more");
        assert!(atlas.generation() > before, "the places are stale");
        assert!(!atlas.start_over_if_full(), "one start over per full atlas");
        assert_eq!(at(atlas.allocate(4000, 4000)), (0, 0));
    }

    #[test]
    fn writes_wait_for_the_frame_in_order_and_each_at_a_multiple_of_four_bytes() {
        let mut atlas = Atlas::new(Kind::Mask);
        atlas.write(3, 4, 3, 1, &[1, 2, 3]);
        atlas.write(9, 4, 0, 5, &[]);
        atlas.write(9, 4, 1, 2, &[4, 5]);
        let list = [Write { rect: [3, 4, 3, 1], at: 0 }, Write { rect: [9, 4, 1, 2], at: 4 }];
        assert_eq!(atlas.writes().list, list);
        assert_eq!(atlas.writes().bytes, [1, 2, 3, 0, 4, 5]);
        atlas.written();
        assert!(atlas.writes().list.is_empty() && atlas.writes().bytes.is_empty());
    }

    #[test]
    fn a_lost_atlas_says_so_once_and_is_drawn_anew() {
        let mut atlas = Atlas::new(Kind::Colour);
        atlas.lose();
        assert!(!atlas.take_lost(), "an atlas with no pixels lost none");
        at(atlas.allocate(300, 300));
        atlas.lose();
        assert_eq!((atlas.is_used(), atlas.size()), (false, 256));
        assert!(atlas.take_lost() && !atlas.take_lost());
        assert!(atlas.start_over_if_full(), "the page draws its text anew as for a full atlas");
    }
}
