//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;

use organza::{Image, MAX_IMAGE_SIDE};

use crate::bitmap::{Format, with_context};
#[cfg(target_os = "macos")]
use crate::png;
#[cfg(target_os = "macos")]
use crate::sys::appkit::NSBitmapImageRep;
use crate::sys::autoreleasepool;
use crate::sys::core_graphics::{CGImage, CGInterpolationQuality};
#[cfg(target_os = "macos")]
use crate::sys::foundation::NSData;
use crate::sys::geometry::CGRect;
use crate::sys::image_io::CGImageSource;

/// Decodes PNG, JPEG, GIF, TIFF or HEIC bytes. `None` when the system cannot
/// decode them, or when the image has a side above [`MAX_IMAGE_SIDE`] or more
/// than 64 million pixels.
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    // A thread of the app has no pool of its own, and would keep what the decoder made until it ends.
    autoreleasepool(|| {
        #[cfg(target_os = "macos")]
        let image = NSBitmapImageRep::from_data(&NSData::from_slice(bytes))?.image()?;
        #[cfg(target_os = "ios")]
        let image = CGImageSource::from_bytes(bytes)?.image()?;
        drawn(&image)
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

/// Decodes an image to fill a box of `width` by `height` device pixels, as
/// [`organza::Fit::Cover`] shows it: it covers the box, and what stands out on
/// two sides is cut off, so no pixel is kept that is not seen. A smaller image
/// is cut and not enlarged. Otherwise it is as [`decode_image_within`].
pub fn decode_image_covering(bytes: &[u8], width: u32, height: u32) -> Option<Image> {
    covering(&*CGImageSource::from_bytes(bytes)?, width, height)
}

/// Decodes an image file to fill a box. See [`decode_image_covering`].
pub fn load_image_covering(path: &Path, width: u32, height: u32) -> io::Result<Image> {
    std::fs::File::open(path)?;
    let image = CGImageSource::from_file(path).and_then(|source| covering(&source, width, height));
    image.ok_or_else(|| undecodable(path))
}

fn covering(source: &CGImageSource, width: u32, height: u32) -> Option<Image> {
    let (width, height) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let within = |side: f64| source.image_within(side.min(f64::from(MAX_IMAGE_SIDE)) as u32);
    // How many times larger an image has to be drawn to cover a box.
    let growth =
        |image: &CGImage, width: f64, height: f64| (width / image.width() as f64).max(height / image.height() as f64);
    // Only the decoded image tells which way up it is, so this covers the box either way. It is one pixel more, as the
    // system may round the shorter side down.
    let side = ((width.max(height) + 1.) * source.aspect().unwrap_or(1.)).ceil();
    let mut image = within(side)?;
    let missing = growth(&image, width, height);
    if missing > 1. && image.width().max(image.height()) as f64 >= side {
        // Its pixels are not square, which only the decoded image tells too.
        image = within((side * missing).ceil())?;
    }
    let enlarged = growth(&image, width, height).max(1.);
    let (width, height) = ((width / enlarged).round().max(1.), (height / enlarged).round().max(1.));
    if !fits_decode_limit(width as usize, height as usize) {
        return None;
    }
    // Drawn smaller by a hair or half a pixel aside, each pixel would be a mix of two.
    let scale = Some(growth(&image, width, height)).filter(|&scale| scale < 0.97).unwrap_or(1.);
    let (w, h) = (image.width() as f64 * scale, image.height() as f64 * scale);
    let shown = CGRect::new(((width - w) / 2.).round(), ((height - h) / 2.).round(), w, h);
    let pixels = premultiplied_rgba(&image, width as usize, height as usize, shown)?;
    Image::new(width as u32, height as u32, pixels)
}

/// Whether an image of this size may be decoded: no side above
/// [`MAX_IMAGE_SIDE`], and at most 64 million pixels.
pub fn fits_decode_limit(width: usize, height: usize) -> bool {
    const MAX_PIXELS: usize = 64_000_000;
    let side = MAX_IMAGE_SIDE as usize;
    width <= side && height <= side && width.checked_mul(height).is_some_and(|n| n <= MAX_PIXELS)
}

/// Encodes an image as PNG bytes.
#[cfg(target_os = "macos")]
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
    let whole = CGRect::new(0., 0., width as f64, height as f64);
    let pixels = premultiplied_rgba(source, width, height, whole)?;
    Image::new(width as u32, height as u32, pixels)
}

/// Draws `source` over `rect` of a new buffer of premultiplied RGBA8 pixels.
fn premultiplied_rgba(source: &CGImage, width: usize, height: usize, rect: CGRect) -> Option<Vec<u8>> {
    let mut pixels = vec![0u8; width * height * 4];
    with_context(&mut pixels, width, height, Format::Rgba, |cx| {
        cx.set_interpolation_quality(CGInterpolationQuality::High);
        cx.draw_image(rect, source);
    })?;
    Some(pixels)
}

#[cfg(all(test, target_os = "macos"))]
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

#[cfg(all(test, target_os = "macos"))]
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

#[cfg(all(test, target_os = "macos"))]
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

#[cfg(all(test, target_os = "macos"))]
mod within_tests {
    use std::io::ErrorKind;
    use std::path::Path;

    use organza::Image;

    use super::{decode_image_covering, decode_image_within, encode_png, load_image_covering, load_image_within};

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
    fn a_box_is_covered_and_what_stands_out_is_cut_off_evenly() {
        for (from, to) in [((400, 200), (50, 50)), ((200, 400), (60, 40)), ((400, 200), (100, 10)), ((60, 40), (6, 4))]
        {
            let image = decode_image_covering(&halves(from.0, from.1), to.0, to.1).unwrap();
            assert_eq!((image.width, image.height), to, "{from:?}");
            assert!(image.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "{from:?} covers all of it");
            let (left, right) = (pixel(&image, 1, 1), pixel(&image, to.0 - 2, 1));
            assert!(left[0] > 200 && left[2] < 50 && right[2] > 200 && right[0] < 50, "{left:?} {right:?}");
        }
        // Too small for the box: its middle in the shape of the box.
        let image = decode_image_covering(&halves(40, 20), 1000, 1000).unwrap();
        assert_eq!((image.width, image.height), (20, 20));
        assert!(decode_image_covering(&halves(40, 20), 0, 0).is_some());
        assert!(decode_image_covering(b"not an image", 10, 10).is_none());
        let missing = load_image_covering(Path::new("/no/such/file.png"), 16, 16).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn a_covering_image_is_as_sharp_as_it_was_and_never_a_pixel_short() {
        // Stripes one pixel wide, of which 25 stand out.
        let pixels: Vec<u8> = (0..75u8).flat_map(|x| [x % 2 * 255, 0, 0, 255]).collect::<Vec<_>>().repeat(50);
        let stripes = encode_png(&Image::new(75, 50, pixels).unwrap()).unwrap();
        let image = decode_image_covering(&stripes, 50, 50).unwrap();
        assert_eq!((image.width, image.height), (50, 50));
        assert!((1..50).all(|x| pixel(&image, x, 9)[0].abs_diff(pixel(&image, x - 1, 9)[0]) > 250));
        // The system gives 213 pixels for the shorter side of this one when it is asked for 214.
        let tall = halves(1179, 2556);
        for side in [96, 214, 242] {
            let image = decode_image_covering(&tall, side, side).unwrap();
            assert_eq!((image.width, image.height), (side, side));
        }
    }

    #[test]
    fn a_covering_image_is_not_larger_than_one_may_be() {
        // 64.8 million pixels in black and white.
        let large = tiff((9000, 7200), 1, (72, 72), &vec![90; 1125 * 7200]);
        assert!(decode_image_covering(&large, 90, 72).is_some());
        assert!(decode_image_covering(&large, 9000, 7200).is_none());
    }

    #[test]
    fn a_scan_whose_pixels_are_not_square_covers_its_box_too() {
        let scan = tiff((40, 40), 1, (100, 50), &[90; 40 * 40 * 3]);
        let shown = decode_image_within(&scan, 40).unwrap();
        assert_eq!((shown.width, shown.height), (20, 40), "it is shown twice as high as it is wide");
        let image = decode_image_covering(&scan, 20, 20).unwrap();
        assert_eq!((image.width, image.height), (20, 20));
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

    /// A TIFF of `size` in RGB, or with one bit for each pixel when there are fewer bytes than pixels. It was held as
    /// `orientation` says, and has so many pixels an inch across and down.
    fn tiff(size: (u32, u32), orientation: u32, dpi: (u32, u32), pixels: &[u8]) -> Vec<u8> {
        let colours = pixels.len() >= (size.0 * size.1) as usize;
        let (bits, model, samples) = if colours { (8, 2, 3) } else { (1, 1, 1) };
        let tags: [(u16, u16, u32); 13] = [
            (256, 3, size.0),
            (257, 3, size.1),
            (258, 3, bits),  // bits per sample
            (259, 3, 1),     // no compression
            (262, 3, model), // RGB, or grey from black at 0
            (273, 4, 186),   // where the pixels are
            (274, 3, orientation),
            (277, 3, samples),             // samples per pixel
            (278, 3, size.1),              // rows per strip
            (279, 4, pixels.len() as u32), // bytes of the strip
            (282, 5, 170),                 // where the pixels an inch are, across
            (283, 5, 178),                 // and down
            (296, 3, 2),                   // an inch is what they are counted in
        ];
        let mut out = b"II*\0\x08\0\0\0\x0d\0".to_vec();
        for (tag, kind, value) in tags {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend([0; 4]);
        out.extend([dpi.0, 1, dpi.1, 1].iter().flat_map(|n| n.to_le_bytes()));
        assert_eq!(out.len(), 186);
        out.extend(pixels);
        out
    }

    #[test]
    fn a_photo_taken_with_the_camera_turned_is_upright() {
        // The left half red and the right half blue: orientation 6 says to turn it a quarter to the right, which puts
        // red on top.
        let row = [255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255];
        let image = decode_image_within(&tiff((4, 2), 6, (72, 72), &row.repeat(2)), 100).unwrap();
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
