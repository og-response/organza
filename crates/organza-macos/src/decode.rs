//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;

use organza::{Image, MAX_IMAGE_SIDE};

use crate::bitmap::{Format, with_context};
use crate::png;
use crate::sys::appkit::NSBitmapImageRep;
use crate::sys::autoreleasepool;
use crate::sys::core_graphics::CGImage;
use crate::sys::foundation::NSData;
use crate::sys::geometry::CGRect;

/// Decodes PNG, JPEG, GIF, TIFF or HEIC bytes. `None` when the system cannot
/// decode them, or when the image has a side above [`MAX_IMAGE_SIDE`] or more
/// than 64 million pixels.
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    // A thread of the app has no pool of its own, and would keep what the decoder made until it ends.
    autoreleasepool(|| {
        let rep = NSBitmapImageRep::from_data(&NSData::from_slice(bytes))?;
        let source = rep.image()?;
        let (width, height) = (source.width(), source.height());
        if !fits_decode_limit(width, height) {
            return None;
        }
        let pixels = premultiplied_rgba(&source, width, height)?;
        Image::new(width as u32, height as u32, pixels)
    })
}

/// Reads and decodes an image file. See [`decode_image`].
pub fn load_image(path: &Path) -> io::Result<Image> {
    let bytes = std::fs::read(path)?;
    decode_image(&bytes).ok_or_else(|| io::Error::other(format!("could not decode {}", path.display())))
}

/// Whether an image of this size may be decoded: no side above
/// [`MAX_IMAGE_SIDE`], and at most 64 million pixels.
pub fn fits_decode_limit(width: usize, height: usize) -> bool {
    const MAX_PIXELS: usize = 64_000_000;
    let side = MAX_IMAGE_SIDE as usize;
    width <= side && height <= side && width.checked_mul(height).is_some_and(|n| n <= MAX_PIXELS)
}

/// Encodes an image as PNG bytes.
pub fn encode_png(image: &Image) -> io::Result<Vec<u8>> {
    if image.width > MAX_IMAGE_SIDE || image.height > MAX_IMAGE_SIDE {
        let (w, h) = (image.width, image.height);
        let reason = format!("an image of {w}x{h} pixels is too large: a side may be at most {MAX_IMAGE_SIDE} pixels");
        return Err(io::Error::new(io::ErrorKind::InvalidInput, reason));
    }
    if !image.is_well_formed() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the pixels are not width * height * 4 bytes"));
    }
    let mut bgra: Vec<u8> = image.pixels.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
    png::encode(&mut bgra, image.width as usize, image.height as usize)
}

/// Draws `source` into a new buffer of premultiplied RGBA8 pixels.
fn premultiplied_rgba(source: &CGImage, width: usize, height: usize) -> Option<Vec<u8>> {
    let mut pixels = vec![0u8; width * height * 4];
    let rect = CGRect::new(0., 0., width as f64, height as f64);
    with_context(&mut pixels, width, height, Format::Rgba, |cx| cx.draw_image(rect, source))?;
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use organza::Image;

    use super::{decode_image, encode_png};

    #[test]
    fn a_png_gives_back_its_opaque_pixels_in_the_same_order() {
        let red = [255, 0, 0, 255];
        let green = [0, 255, 0, 255];
        let blue = [0, 0, 255, 255];
        let white = [255, 255, 255, 255];
        let pixels: Vec<u8> = [red, green, blue, white].concat();
        let image = Image { width: 2, height: 2, pixels: Arc::from(pixels.as_slice()) };
        let back = decode_image(&encode_png(&image).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (2, 2));
        assert_eq!(&*back.pixels, pixels.as_slice());
    }

    #[test]
    fn bytes_that_are_not_an_image_do_not_decode() {
        assert!(decode_image(b"not an image").is_none());
    }
}

#[cfg(test)]
mod size_tests {
    use std::io::ErrorKind;
    use std::sync::Arc;

    use organza::Image;

    use super::{encode_png, fits_decode_limit};

    #[test]
    fn encode_png_rejects_pixels_of_the_wrong_length() {
        let image = Image { width: 2, height: 2, pixels: Arc::from(vec![0u8; 15]) };
        assert_eq!(encode_png(&image).unwrap_err().kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn an_image_over_64_million_pixels_is_not_decoded() {
        assert!(fits_decode_limit(8000, 8000));
        assert!(!fits_decode_limit(8001, 8000));
        assert!(!fits_decode_limit(u32::MAX as usize, u32::MAX as usize));
    }
}

#[cfg(test)]
mod side_tests {
    use std::io::ErrorKind;
    use std::sync::Arc;

    use organza::Image;

    use super::{decode_image, encode_png, fits_decode_limit};

    #[test]
    fn a_side_above_the_largest_is_not_decoded() {
        assert!(fits_decode_limit(16_384, 1));
        assert!(!fits_decode_limit(16_385, 1));
        assert!(!fits_decode_limit(1, 16_385));
    }

    #[test]
    fn encode_png_names_a_side_above_the_largest_as_the_reason() {
        let image = Image { width: 16_385, height: 1, pixels: Arc::from(vec![0u8; 16_385 * 4]) };
        let err = encode_png(&image).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        let text = err.to_string();
        assert!(text.contains("16385x1") && text.contains("16384"), "{text}");
    }

    #[test]
    fn a_png_with_a_side_above_the_largest_does_not_decode() {
        let long = 16_385usize;
        let png = crate::png::encode(&mut vec![255u8; long * 4], long, 1).unwrap();
        assert!(decode_image(&png).is_none());
    }
}
