//! Images: pixels the UI holds, nodes that draw them, and how they fit a box.

use std::sync::Arc;

use crate::geom::{Point, Rect};
use crate::tree::Ui;

/// The largest side of an image, in pixels.
pub const MAX_IMAGE_SIDE: u32 = 16_384;

/// An image of `width` by `height` pixels. `pixels` are premultiplied RGBA8,
/// row by row from the top. It can be made on any thread and sent to the one
/// that has the [`Ui`].
#[derive(Clone, Debug)]
pub struct Image {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Premultiplied RGBA8, row by row from the top: `4 * width * height` bytes.
    pub pixels: Arc<[u8]>,
}

/// A handle to an image added with [`Ui::add_image`]. A removed image's id
/// stays dead, even when its slot is reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageId {
    pub(crate) idx: u32,
    pub(crate) generation: u32,
}

/// How an image fills its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// Stretched to the box.
    #[default]
    Fill,
    /// Whole, aspect kept, centred. The rest of the box is empty.
    Contain,
    /// Aspect kept, centred, filling the box. The overflow is cut off.
    Cover,
}

/// The image a node draws and how it fits the node's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageFill {
    /// The image to draw.
    pub id: ImageId,
    /// How the image fits the node's box. See [`Fit`].
    pub fit: Fit,
    /// A round hole in the image, which shows what is behind it. The corners of the image are not rounded then.
    pub hole: Option<Hole>,
}

/// A round hole in an [`ImageFill`]. One without a radius is none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hole {
    /// The middle of the hole, from the top left corner of the node's box inside its border, in logical pixels.
    pub centre: Point,
    /// Its radius, in logical pixels.
    pub radius: f32,
}

/// A slot of the image table. Its generation changes on every add, so an
/// id from an earlier image in the slot does not match.
pub(crate) struct ImageSlot {
    pub generation: u32,
    pub image: Option<Image>,
}

/// Where content of `size` is drawn in `bx`, and the part of it shown: the
/// drawn rectangle and the source rectangle as UV (u0, v0, u1, v1).
pub(crate) fn fit(bx: Rect, (w, h): (f32, f32), fit: Fit) -> (Rect, [f32; 4]) {
    let whole = [0., 0., 1., 1.];
    if w <= 0. || h <= 0. || bx.is_empty() {
        return (bx, whole);
    }
    match fit {
        Fit::Fill => (bx, whole),
        Fit::Contain => {
            let s = (bx.w / w).min(bx.h / h);
            let (dw, dh) = (w * s, h * s);
            (Rect::new(bx.x + (bx.w - dw) / 2., bx.y + (bx.h - dh) / 2., dw, dh), whole)
        }
        Fit::Cover => {
            let s = (bx.w / w).max(bx.h / h);
            let (u, v) = (bx.w / (w * s), bx.h / (h * s));
            (bx, [(1. - u) / 2., (1. - v) / 2., (1. + u) / 2., (1. + v) / 2.])
        }
    }
}

impl Image {
    /// An image from its size and pixels. `None` when a side is over
    /// [`MAX_IMAGE_SIDE`] or `pixels` is not `width * height * 4` bytes.
    pub fn new(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Image> {
        let image = Image { width, height, pixels: pixels.into() };
        image.is_well_formed().then_some(image)
    }

    /// Whether the sides are at most [`MAX_IMAGE_SIDE`] and `pixels` holds
    /// exactly `width * height` RGBA pixels.
    pub fn is_well_formed(&self) -> bool {
        self.width <= MAX_IMAGE_SIDE
            && self.height <= MAX_IMAGE_SIDE
            && pixel_bytes(self.width, self.height) == Some(self.pixels.len())
    }
}

/// The bytes of `width` by `height` RGBA pixels, `None` when that overflows.
fn pixel_bytes(width: u32, height: u32) -> Option<usize> {
    (width as usize).checked_mul(height as usize)?.checked_mul(4)
}

/// Why an image's pixels do not fit its size.
fn pixel_mismatch(image: &Image) -> String {
    let (w, h, len) = (image.width, image.height, image.pixels.len());
    if w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        return format!("an image of {w}x{h} pixels is too large: a side may be at most {MAX_IMAGE_SIDE} pixels");
    }
    match pixel_bytes(image.width, image.height) {
        Some(expected) => format!("an image of {w}x{h} pixels needs {expected} bytes, but has {len}"),
        None => format!("an image of {w}x{h} pixels is too large"),
    }
}

impl Ui {
    /// Adds an image and returns its id. Nodes draw it with [`crate::img`].
    ///
    /// # Panics
    ///
    /// Panics when the image is not well formed, as [`Image::is_well_formed`]
    /// says. An [`Image`] built by hand can be such an image.
    pub fn add_image(&mut self, image: Image) -> ImageId {
        assert!(image.is_well_formed(), "{}", pixel_mismatch(&image));
        let idx = match self.free_images.pop() {
            Some(idx) => idx,
            None => {
                self.images.push(ImageSlot { generation: 0, image: None });
                self.images.len() as u32 - 1
            }
        };
        let slot = &mut self.images[idx as usize];
        slot.generation = slot.generation.wrapping_add(1);
        slot.image = Some(image);
        ImageId { idx, generation: slot.generation }
    }

    /// Removes an image. Nodes showing it draw nothing. Stale ids are ignored.
    pub fn remove_image(&mut self, id: ImageId) {
        if self.image(id).is_none() {
            return;
        }
        self.images[id.idx as usize].image = None;
        self.free_images.push(id.idx);
        for layer in 0..self.layers.len() as u32 {
            self.mark_encode(layer);
        }
    }

    /// The image with this id, if it is still added.
    pub fn image(&self, id: ImageId) -> Option<&Image> {
        let slot = self.images.get(id.idx as usize).filter(|s| s.generation == id.generation)?;
        slot.image.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: (f32, f32) = (100., 100.);
    const WIDE: (f32, f32) = (200., 100.);

    #[test]
    fn fill_stretches_to_the_box_and_shows_all_of_the_image() {
        let bx = Rect::new(10., 20., 300., 50.);
        assert_eq!(fit(bx, WIDE, Fit::Fill), (bx, [0., 0., 1., 1.]));
    }

    #[test]
    fn contain_fits_the_whole_image_inside_the_box_and_centres_it() {
        let (drawn, uv) = fit(Rect::new(0., 0., 300., 100.), WIDE, Fit::Contain);
        assert_eq!(drawn, Rect::new(50., 0., 200., 100.));
        assert_eq!(uv, [0., 0., 1., 1.]);
        let (drawn, _) = fit(Rect::new(0., 0., 100., 300.), SQUARE, Fit::Contain);
        assert_eq!(drawn, Rect::new(0., 100., 100., 100.));
    }

    #[test]
    fn cover_fills_the_box_and_crops_the_overflow_from_both_ends() {
        let (drawn, uv) = fit(Rect::new(0., 0., 100., 100.), WIDE, Fit::Cover);
        assert_eq!(drawn, Rect::new(0., 0., 100., 100.));
        assert_eq!(uv, [0.25, 0., 0.75, 1.]);
        let (_, uv) = fit(Rect::new(0., 0., 100., 50.), SQUARE, Fit::Cover);
        assert_eq!(uv, [0., 0.25, 1., 0.75]);
    }

    #[test]
    fn an_empty_box_gives_finite_numbers_for_every_fit() {
        for fit_mode in [Fit::Fill, Fit::Contain, Fit::Cover] {
            let (drawn, uv) = fit(Rect::new(3., 3., 0., 0.), SQUARE, fit_mode);
            assert!(drawn.w.is_finite() && drawn.h.is_finite());
            assert!(uv.iter().all(|v| v.is_finite()), "{fit_mode:?}");
        }
    }

    #[test]
    fn an_empty_image_shows_the_box_whole() {
        let bx = Rect::new(0., 0., 40., 40.);
        assert_eq!(fit(bx, (0., 0.), Fit::Cover), (bx, [0., 0., 1., 1.]));
    }
}

#[cfg(test)]
mod pixel_tests {
    use super::*;
    use crate::div;
    use crate::geom::Size;
    use crate::text::FakeText;

    fn ui() -> Ui {
        Ui::new(Box::new(FakeText::default()), Size { w: 10., h: 10. }, 1., div())
    }

    #[test]
    fn image_new_rejects_pixels_of_the_wrong_length() {
        assert!(Image::new(2, 2, vec![0; 15]).is_none());
        assert!(Image::new(2, 2, vec![0; 17]).is_none());
        assert!(Image::new(2, 2, vec![0; 16]).is_some());
    }

    #[test]
    fn image_new_rejects_a_size_whose_byte_count_overflows() {
        assert!(Image::new(u32::MAX, u32::MAX, Vec::new()).is_none());
    }

    #[test]
    fn an_image_made_on_another_thread_is_added_here() {
        let made = std::thread::spawn(|| Image::new(1, 1, vec![9; 4]).unwrap());
        let mut ui = ui();
        let id = ui.add_image(made.join().unwrap());
        assert_eq!(&*ui.image(id).unwrap().pixels, [9; 4]);
    }

    #[test]
    #[should_panic(expected = "needs 16 bytes, but has 15")]
    fn add_image_panics_and_names_both_lengths() {
        let image = Image { width: 2, height: 2, pixels: Arc::from(vec![0u8; 15]) };
        ui().add_image(image);
    }

    #[test]
    #[should_panic(expected = "too large")]
    fn add_image_panics_on_a_side_above_the_largest() {
        let long = MAX_IMAGE_SIDE as usize + 1;
        let image = Image { width: long as u32, height: 1, pixels: Arc::from(vec![0u8; long * 4]) };
        ui().add_image(image);
    }
}

#[cfg(test)]
mod side_tests {
    use super::*;

    #[test]
    fn a_side_of_exactly_the_largest_is_well_formed() {
        assert!(Image::new(MAX_IMAGE_SIDE, 1, vec![0; MAX_IMAGE_SIDE as usize * 4]).is_some());
    }

    #[test]
    fn a_side_above_the_largest_is_not_well_formed() {
        let long = MAX_IMAGE_SIDE as usize + 1;
        assert!(Image::new(long as u32, 1, vec![0; long * 4]).is_none());
        assert!(Image::new(1, long as u32, vec![0; long * 4]).is_none());
    }
}
