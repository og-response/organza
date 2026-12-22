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
use crate::sys::image_io::CGImageSource;

/// Decodes PNG, JPEG, GIF, TIFF or HEIC bytes. `None` when the system cannot
/// decode them, or when the image has a side above [`MAX_IMAGE_SIDE`] or more
/// than 64 million pixels.
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    // A thread of the app has no pool of its own, and would keep what the decoder made until it ends.
    autoreleasepool(|| {
        let rep = NSBitmapImageRep::from_data(&NSData::from_slice(bytes))?;
        drawn(&*rep.image()?)
    })
}

/// Reads and decodes an image file. See [`decode_image`].
pub fn load_image(path: &Path) -> io::Result<Image> {
    let bytes = std::fs::read(path)?;
    decode_image(&bytes).ok_or_else(|| undecodable(path))
}

fn undecodable(path: &Path) -> io::Error {
    io::Error::other(format!("could not decode {}", path.display()))
}

/// Decodes an image to show it small: as it was shot, upright, with its longer
/// side at most `side` pixels and at least one. A smaller image keeps its size.
/// `None` when the system cannot decode the bytes.
///
/// The system goes through the image piece by piece and keeps only the small one,
/// so an image that is too large for [`decode_image`] can be decoded so too. The
/// encoded bytes are copied for the call: an image in a file takes less memory
/// with [`load_image_within`].
///
/// `side` is in device pixels: an image 100 logical pixels wide needs 200 on a
/// window with a scale of 2.
pub fn decode_image_within(bytes: &[u8], side: u32) -> Option<Image> {
    drawn(&*CGImageSource::from_bytes(bytes)?.image_within(side.max(1))?)
}

/// Decodes an image file to show it small. See [`decode_image_within`].
///
/// A photo of 24 million pixels takes 7 to 16 MB on the way from its file to 512
/// pixels, and 220 to 330 MB with [`load_image`]. The system decodes an interlaced
/// PNG and a GIF whole, which takes 100 to 190 MB.
pub fn load_image_within(path: &Path, side: u32) -> io::Result<Image> {
    // The system does not say why it could not read a file, but opening it does.
    std::fs::File::open(path)?;
    let image = CGImageSource::from_file(path).and_then(|source| drawn(&*source.image_within(side.max(1))?));
    image.ok_or_else(|| undecodable(path))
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

/// The pixels of `source`, unless it is too large.
fn drawn(source: &CGImage) -> Option<Image> {
    let (width, height) = (source.width(), source.height());
    if !fits_decode_limit(width, height) {
        return None;
    }
    let pixels = premultiplied_rgba(source, width, height)?;
    Image::new(width as u32, height as u32, pixels)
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

#[cfg(test)]
mod within_tests {
    use std::io::ErrorKind;
    use std::path::Path;

    use organza::Image;

    use super::{decode_image_within, encode_png, load_image_within};

    /// An image whose left half is red and whose right half is blue.
    fn halves(width: u32, height: u32) -> Vec<u8> {
        let row = (0..width).flat_map(|x| if x < width / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        let pixels: Vec<u8> = row.collect::<Vec<_>>().repeat(height as usize);
        encode_png(&Image::new(width, height, pixels).unwrap()).unwrap()
    }

    fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
        image.pixels.as_chunks::<4>().0[(y * image.width + x) as usize]
    }

    #[test]
    fn the_longer_side_is_the_one_asked_for_and_the_aspect_stays() {
        for (from, to) in [((400, 200), (50, 25)), ((200, 400), (25, 50)), ((400, 200), (200, 100))] {
            let image = decode_image_within(&halves(from.0, from.1), to.0.max(to.1)).unwrap();
            assert_eq!((image.width, image.height), to, "{from:?}");
            let (left, right) = (pixel(&image, 2, 2), pixel(&image, to.0 - 3, 2));
            assert!(left[0] > 200 && left[2] < 50 && right[2] > 200 && right[0] < 50, "{left:?} {right:?}");
        }
    }

    #[test]
    fn a_smaller_image_keeps_its_size() {
        let image = decode_image_within(&halves(40, 20), 1000).unwrap();
        assert_eq!((image.width, image.height), (40, 20));
    }

    #[test]
    fn a_side_of_nothing_is_a_side_of_one_and_not_no_limit() {
        let image = decode_image_within(&halves(40, 40), 0).unwrap();
        assert_eq!((image.width, image.height), (1, 1));
    }

    #[test]
    fn an_image_too_large_to_decode_whole_is_decoded_small() {
        let long = 16_385u32;
        let png = crate::png::encode(&mut vec![255u8; long as usize * 4 * 8], long as usize, 8).unwrap();
        let image = decode_image_within(&png, 1024).unwrap();
        assert_eq!((image.width, image.height), (1024, 1));
    }

    #[test]
    fn a_photo_taken_with_the_camera_turned_is_upright() {
        // A TIFF of 4 by 2 pixels, the left half red and the right half blue, with orientation 6: the camera says
        // to turn it a quarter to the right, which puts red on top.
        let tags: [(u16, u16, u32, u32); 10] = [
            (256, 3, 1, 4),   // width
            (257, 3, 1, 2),   // height
            (258, 3, 1, 8),   // bits per sample
            (259, 3, 1, 1),   // no compression
            (262, 3, 1, 2),   // RGB
            (273, 4, 1, 134), // where the pixels are
            (274, 3, 1, 6),   // orientation
            (277, 3, 1, 3),   // samples per pixel
            (278, 3, 1, 2),   // rows per strip
            (279, 4, 1, 24),  // bytes of the strip
        ];
        let mut tiff = b"II*\0\x08\0\0\0\x0a\0".to_vec();
        for (tag, kind, count, value) in tags {
            tiff.extend(tag.to_le_bytes());
            tiff.extend(kind.to_le_bytes());
            tiff.extend(count.to_le_bytes());
            tiff.extend(value.to_le_bytes());
        }
        tiff.extend([0; 4]);
        assert_eq!(tiff.len(), 134);
        for _ in 0..2 {
            tiff.extend([255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255]);
        }
        let image = decode_image_within(&tiff, 100).unwrap();
        assert_eq!((image.width, image.height), (2, 4));
        let (top, bottom) = (pixel(&image, 0, 0), pixel(&image, 0, 3));
        assert!(top[0] > 200 && top[2] < 50 && bottom[2] > 200 && bottom[0] < 50, "{top:?} {bottom:?}");
    }

    #[test]
    fn a_file_is_decoded_as_its_bytes_are() {
        let path = std::env::temp_dir().join(format!("organza-within 100% ф {}.png", std::process::id()));
        let bytes = halves(64, 32);
        std::fs::write(&path, &bytes).unwrap();
        let (file, memory) = (load_image_within(&path, 16).unwrap(), decode_image_within(&bytes, 16).unwrap());
        std::fs::remove_file(&path).unwrap();
        assert_eq!((file.width, file.height), (16, 8));
        assert_eq!(file.pixels, memory.pixels);
    }

    #[test]
    fn what_cannot_be_shown_is_an_error_and_not_a_panic() {
        assert!(decode_image_within(b"not an image", 16).is_none());
        assert!(decode_image_within(&[], 16).is_none());
        let missing = load_image_within(Path::new("/no/such/file.png"), 16).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
    }
}
