//! Encodes BGRA pixels as a PNG with the encoder macOS already has: a bitmap
//! context over the pixels, then an `NSBitmapImageRep` in PNG format.

use std::io;
use std::path::Path;

use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_graphics::CGBitmapContextCreateImage;
use objc2_foundation::NSDictionary;

use crate::bitmap::{Format, with_context};

/// Encodes `bgra` (`width * height` pixels, four bytes each, premultiplied)
/// as PNG bytes.
pub fn encode(bgra: &mut [u8], width: usize, height: usize) -> io::Result<Vec<u8>> {
    let failed = |what: &str| io::Error::other(format!("could not make the PNG: {what}"));
    let image = with_context(bgra, width, height, Format::Bgra, |cx| CGBitmapContextCreateImage(Some(cx)))
        .ok_or_else(|| failed("no bitmap context"))?
        .ok_or_else(|| failed("no image"))?;
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
    let properties = NSDictionary::new();
    // SAFETY: the PNG type takes no properties, so the empty dictionary is valid.
    let data = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties) }
        .ok_or_else(|| failed("no PNG data"))?;
    Ok(data.to_vec())
}

/// Writes `bgra` as a PNG file at `path`. See [`encode`].
pub fn write(path: &Path, bgra: &mut [u8], width: usize, height: usize) -> io::Result<()> {
    std::fs::write(path, encode(bgra, width, height)?)
}
