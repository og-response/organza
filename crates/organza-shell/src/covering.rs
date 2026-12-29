//! How a picture is decoded to fill a box: how large the decoder makes it, and what of it is kept.

use organza::{Image, MAX_IMAGE_SIDE};

/// The most pixels that a picture may have, as each takes four bytes.
pub const MAX_PIXELS: u64 = 64_000_000;

/// A picture that covers a box. What stands out on two sides is cut off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Covering {
    /// The width and the height that the whole picture is scaled to. They are never larger than its own.
    pub scaled: (u32, u32),
    /// The width and the height of what is kept: the middle, in the shape of the box.
    pub kept: (u32, u32),
}

impl Covering {
    /// How a picture of `size` covers a box of `wanted`. A picture that is too small keeps its size, and
    /// only gets the shape. `None` when what is scaled or kept would be too large.
    pub fn new(size: (u32, u32), wanted: (u32, u32)) -> Option<Covering> {
        let [width, height, across, down] = [size.0, size.1, wanted.0, wanted.1].map(|side| f64::from(side.max(1)));
        let growth = (across / width).max(down / height);
        let kept = [across, down].map(|side| (side / growth.max(1.)).round().max(1.) as u32);
        // Scaled by a hair, each pixel would be a mix of two.
        let scale = if growth < 0.97 { growth } else { 1. };
        let scaled =
            [(width, kept[0]), (height, kept[1])].map(|(side, least)| ((side * scale).round() as u32).max(least));
        let fits =
            u64::from(scaled[0]) * u64::from(scaled[1]) <= MAX_PIXELS && kept.iter().all(|&n| n <= MAX_IMAGE_SIDE);
        fits.then_some(Covering { scaled: scaled.into(), kept: kept.into() })
    }

    /// What is kept of the scaled picture, whose `pixels` are premultiplied RGBA.
    pub fn cut(&self, pixels: &[u8]) -> Option<Image> {
        let [(width, height), (across, down)] =
            [self.scaled, self.kept].map(|(width, height)| (width as usize, height as usize));
        let (left, top) = ((width - across) / 2 * 4, (height - down) / 2);
        let rows = pixels.chunks_exact(width * 4).skip(top).take(down);
        let kept: Vec<u8> = rows.flat_map(|row| &row[left..left + across * 4]).copied().collect();
        Image::new(self.kept.0, self.kept.1, kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_scaled_to_cover_the_box_and_never_enlarged() {
        for (size, wanted, scaled, kept) in [
            ((400, 200), (50, 50), (100, 50), (50, 50)),
            ((200, 400), (60, 40), (60, 120), (60, 40)),
            ((1179, 2556), (214, 214), (214, 464), (214, 214)),
            // Too small: the middle of it in the shape of the box.
            ((40, 20), (1000, 1000), (40, 20), (20, 20)),
            ((40, 20), (1000, 100), (40, 20), (40, 4)),
            // Smaller by a hair only.
            ((75, 50), (50, 49), (75, 50), (50, 49)),
            ((60_000, 1), (500, 500), (60_000, 1), (1, 1)),
            ((40, 20), (0, 0), (2, 1), (1, 1)),
        ] {
            assert_eq!(Covering::new(size, wanted), Some(Covering { scaled, kept }), "{size:?} in {wanted:?}");
        }
        assert!(Covering::new((9000, 7200), (90, 72)).is_some());
        assert_eq!(Covering::new((9000, 7200), (9000, 7200)), None);
        assert_eq!(Covering::new((20_000, 2), (20_000, 2)), None);
    }

    #[test]
    fn what_stands_out_is_cut_off_evenly() {
        let pixels: Vec<u8> = (0..12).flat_map(|n| [n; 4]).collect();
        let kept = |scaled, kept| {
            let image = Covering { scaled, kept }.cut(&pixels).expect("a picture");
            assert_eq!((image.width, image.height), kept);
            image.pixels.iter().step_by(4).copied().collect::<Vec<_>>()
        };
        assert_eq!(kept((4, 3), (2, 3)), [1, 2, 5, 6, 9, 10]);
        assert_eq!(kept((4, 3), (4, 1)), [4, 5, 6, 7]);
        assert_eq!(kept((3, 4), (2, 2)), [3, 4, 6, 7]);
    }
}
