//! Encodes BGRA pixels as a PNG with the encoder macOS already has: a bitmap
//! context over the pixels, then an `NSBitmapImageRep` in PNG format.

use std::io;
use std::path::Path;

use crate::bitmap::{Format, with_context};
use crate::sys::appkit::{NSBitmapImageFileType, NSBitmapImageRep};
use crate::sys::core_graphics::CGContext;
use crate::sys::foundation::NSDictionary;

/// Encodes `bgra` (`width * height` pixels, four bytes each, premultiplied)
/// as PNG bytes.
pub fn encode(bgra: &mut [u8], width: usize, height: usize) -> io::Result<Vec<u8>> {
    let failed = |what: &str| io::Error::other(format!("could not make the PNG: {what}"));
    let image = with_context(bgra, width, height, Format::Bgra, CGContext::image)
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
