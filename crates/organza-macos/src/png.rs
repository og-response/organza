//! Encodes BGRA pixels as a PNG with the encoder macOS already has: a bitmap
//! context over the pixels, then an `NSBitmapImageRep` in PNG format.

use std::io;
use std::path::Path;

use crate::bitmap::{Format, with_context};
use crate::sys::appkit::{NSBitmapImageFileType, NSBitmapImageRep};
use crate::sys::core_graphics::CGContext;
use crate::sys::foundation::NSDictionary;

/// Encodes `bgra` (`width * height` pixels, four bytes each, premultiplied)
/// as PNG bytes. A picture with no transparent pixel is written without an
/// alpha channel, which makes the file smaller.
pub fn encode(bgra: &mut [u8], width: usize, height: usize) -> io::Result<Vec<u8>> {
    let failed = |what: &str| io::Error::other(format!("could not make the PNG: {what}"));
    let opaque = bgra.iter().skip(3).step_by(4).all(|&alpha| alpha == 255);
    let format = if opaque { Format::Bgrx } else { Format::Bgra };
    let image = with_context(bgra, width, height, format, CGContext::image)
        .ok_or_else(|| failed("no bitmap context"))?
        .ok_or_else(|| failed("no image"))?;
    let rep = NSBitmapImageRep::from_image(&image);
    let properties = NSDictionary::new();
    // SAFETY: the PNG type takes no properties, so the empty dictionary is valid.
    let data = unsafe { rep.file(NSBitmapImageFileType::PNG, &properties) }.ok_or_else(|| failed("no PNG data"))?;
    Ok(data.to_vec())
}

/// Writes `bgra` as a PNG file at `path`. See [`encode`].
pub fn write(path: &Path, bgra: &mut [u8], width: usize, height: usize) -> io::Result<()> {
    std::fs::write(path, encode(bgra, width, height)?)
}

#[cfg(test)]
mod tests {
    use super::encode;
    use crate::decode_image;

    /// The kind of colour in a PNG's header: 2 is RGB, 6 is RGB with alpha.
    fn colour_type(png: &[u8]) -> u8 {
        assert_eq!(&png[12..16], b"IHDR");
        png[25]
    }

    #[test]
    fn only_a_picture_with_a_transparent_pixel_has_an_alpha_channel_and_no_colour_changes() {
        let (w, h) = (16, 16);
        let mut solid: Vec<u8> = (0..w * h).flat_map(|i| [i as u8, (i * 7) as u8, 255 - i as u8, 255]).collect();
        let png = encode(&mut solid, w, h).unwrap();
        assert_eq!(colour_type(&png), 2);
        let back = decode_image(&png).unwrap();
        let same = back.pixels.chunks(4).zip(solid.chunks(4)).all(|(a, b)| a == [b[2], b[1], b[0], 255]);
        assert!(same, "every pixel is the one that was written");
        solid[4 * 100..4 * 101].copy_from_slice(&[0, 0, 0, 0]);
        let png = encode(&mut solid, w, h).unwrap();
        assert_eq!(colour_type(&png), 6);
        assert_eq!(decode_image(&png).unwrap().pixels[400..404], [0; 4]);
    }
}
