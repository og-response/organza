//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;

use objc2::AnyThread;
use objc2_app_kit::NSBitmapImageRep;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage};
use objc2_foundation::NSData;
use weft::Image;

use crate::png;

/// Premultiplied alpha stored last, with 32-bit big-endian byte order: in
/// memory each pixel is R, G, B, A.
const ALPHA_LAST_PREMULTIPLIED: u32 = 1;
const BYTE_ORDER_32_BIG: u32 = 4 << 12;

/// Decodes PNG, JPEG, GIF, TIFF or HEIC bytes. `None` when the system cannot
/// decode them.
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &NSData::with_bytes(bytes))?;
    let source = rep.CGImage()?;
    let (width, height) = (CGImage::width(Some(&source)), CGImage::height(Some(&source)));
    let pixels = premultiplied_rgba(&source, width, height)?;
    Some(Image { width: width as u32, height: height as u32, pixels: pixels.into() })
}

/// Reads and decodes an image file. See [`decode_image`].
pub fn load_image(path: &Path) -> io::Result<Image> {
    let bytes = std::fs::read(path)?;
    decode_image(&bytes).ok_or_else(|| io::Error::other(format!("could not decode {}", path.display())))
}

/// Encodes an image as PNG bytes.
pub fn encode_png(image: &Image) -> io::Result<Vec<u8>> {
    let mut bgra: Vec<u8> = image.pixels.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
    png::encode(&mut bgra, image.width as usize, image.height as usize)
}

/// Draws `source` into a new buffer of premultiplied RGBA8 pixels.
fn premultiplied_rgba(source: &CGImage, width: usize, height: usize) -> Option<Vec<u8>> {
    let mut pixels = vec![0u8; width * height * 4];
    let space = CGColorSpace::new_device_rgb()?;
    {
        // SAFETY: `pixels` holds `width * height * 4` bytes and outlives the
        // context, which is dropped at the end of this block.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                Some(&space),
                ALPHA_LAST_PREMULTIPLIED | BYTE_ORDER_32_BIG,
            )?
        };
        let rect = CGRect { origin: CGPoint { x: 0., y: 0. }, size: CGSize { width: width as f64, height: height as f64 } };
        CGContext::draw_image(Some(&context), rect, Some(source));
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use weft::Image;

    use super::{decode_image, encode_png};

    #[test]
    fn a_png_gives_back_its_opaque_pixels_in_the_same_order() {
        let red = [255, 0, 0, 255];
        let green = [0, 255, 0, 255];
        let blue = [0, 0, 255, 255];
        let white = [255, 255, 255, 255];
        let pixels: Vec<u8> = [red, green, blue, white].concat();
        let image = Image { width: 2, height: 2, pixels: Rc::from(pixels.as_slice()) };
        let back = decode_image(&encode_png(&image).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (2, 2));
        assert_eq!(&*back.pixels, pixels.as_slice());
    }

    #[test]
    fn bytes_that_are_not_an_image_do_not_decode() {
        assert!(decode_image(b"not an image").is_none());
    }
}
