//! Shelf packing: rectangles in a square, one shelf at a time.

/// What an atlas does with a rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// The top-left corner of the rectangle.
    At(usize, usize),
    /// Larger than the largest atlas, so it never fits.
    Never,
    /// No room at the largest size. The atlas starts over at its next
    /// start over.
    Full,
}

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
    /// An empty square `size` pixels wide.
    pub fn new(size: usize) -> Self {
        Shelves { size, shelves: Vec::new(), next_y: 0 }
    }

    /// Makes the square `size` pixels wide. The rectangles stay where they are.
    pub fn grow(&mut self, size: usize) {
        self.size = size;
    }

    /// The top-left corner of a `w` by `h` rectangle. `None` when it fits nowhere.
    pub fn allocate(&mut self, w: usize, h: usize) -> Option<(usize, usize)> {
        let (w_pad, h_pad) = (w.checked_add(1)?, h.checked_add(1)?);
        for shelf in &mut self.shelves {
            if h_pad <= shelf.h
                && shelf.h <= h_pad.saturating_add(h_pad / 2 + 2)
                && w_pad <= self.size.saturating_sub(shelf.x)
            {
                let at = (shelf.x, shelf.y);
                shelf.x += w_pad;
                return Some(at);
            }
        }
        if h_pad > self.size.saturating_sub(self.next_y) || w_pad > self.size {
            return None;
        }
        let y = self.next_y;
        self.next_y += h_pad;
        self.shelves.push(Shelf { y, h: h_pad, x: w_pad });
        Some((0, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn sides_at_the_edge_of_usize_give_none_and_do_not_overflow() {
        let mut shelves = Shelves::new(16);
        assert_eq!(shelves.allocate(usize::MAX, 1), None);
        assert_eq!(shelves.allocate(1, usize::MAX), None);
        assert_eq!(shelves.allocate(4, 4), Some((0, 0)));
        assert_eq!(shelves.allocate(usize::MAX, 4), None);
        assert_eq!(shelves.allocate(usize::MAX - 1, usize::MAX - 1), None);
        let mut huge = Shelves::new(usize::MAX);
        assert_eq!(huge.allocate(usize::MAX, 4), None);
        assert_eq!(huge.allocate(usize::MAX - 1, 4), Some((0, 0)));
        assert_eq!(huge.allocate(8, 8), Some((0, 5)));
        assert_eq!(huge.allocate(1, usize::MAX - 10), None);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// ATLAS-2: for any size and any two rectangles, any sides: `allocate` does not overflow
    /// (Kani checks every `+` and `-`) and a rectangle it places lies inside the square.
    #[kani::proof]
    #[kani::unwind(4)]
    fn shelves_never_overflow() {
        let mut shelves = Shelves::new(kani::any());
        for _ in 0..2 {
            let (w, h): (usize, usize) = (kani::any(), kani::any());
            if let Some((x, y)) = shelves.allocate(w, h) {
                assert!(x.checked_add(w).is_some_and(|r| r <= shelves.size));
                assert!(y.checked_add(h).is_some_and(|b| b <= shelves.size));
            }
        }
    }

    /// ATLAS-1: in a square up to 16 wide, three rectangles with sides up to 16: each placed one
    /// lies inside the square and leaves a pixel free between it and every other.
    #[kani::proof]
    #[kani::unwind(6)]
    fn shelves_rectangles_are_apart_and_inside() {
        let size: usize = kani::any();
        kani::assume(size <= 16);
        let mut shelves = Shelves::new(size);
        let mut placed = [(0usize, 0usize, 0usize, 0usize); 3];
        let mut count = 0;
        for _ in 0..3 {
            let (w, h): (usize, usize) = (kani::any(), kani::any());
            kani::assume(w <= 16 && h <= 16);
            if let Some((x, y)) = shelves.allocate(w, h) {
                assert!(x + w <= size && y + h <= size);
                placed[count] = (x, y, w, h);
                count += 1;
            }
        }
        for i in 0..count {
            for j in i + 1..count {
                let (a, b) = (placed[i], placed[j]);
                assert!(a.0 + a.2 < b.0 || b.0 + b.2 < a.0 || a.1 + a.3 < b.1 || b.1 + b.3 < a.1);
            }
        }
    }
}
