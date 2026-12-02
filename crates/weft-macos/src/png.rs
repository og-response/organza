//! Encodes BGRA pixels as a PNG with the encoder macOS already has: a bitmap
//! context over the pixels, then an `NSBitmapImageRep` in PNG format.

use std::ffi::c_void;
use std::io;
use std::path::Path;
use std::ptr::NonNull;

use objc2::AnyThread;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGBitmapContextCreateImage, CGColorSpace, CGContext};
use objc2_foundation::NSDictionary;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *const CGColorSpace,
        bitmap_info: u32,
    ) -> *mut CGContext;
}

/// Premultiplied alpha stored first, with 32-bit little-endian byte order:
/// in memory each pixel is B, G, R, A.
const ALPHA_FIRST_PREMULTIPLIED: u32 = 2;
const BYTE_ORDER_32_LITTLE: u32 = 2 << 12;

/// Encodes `bgra` (`width * height` pixels, four bytes each, premultiplied)
/// as PNG bytes.
pub fn encode(bgra: &mut [u8], width: usize, height: usize) -> io::Result<Vec<u8>> {
    let failed = |what: &str| io::Error::other(format!("could not make the PNG: {what}"));
    let space = CGColorSpace::new_device_rgb().ok_or_else(|| failed("no RGB colour space"))?;
    let info = ALPHA_FIRST_PREMULTIPLIED | BYTE_ORDER_32_LITTLE;
    // SAFETY: the pixels outlive the context and the image: both are dropped
    // before this function returns, and `bgra` holds `width * height * 4` bytes.
    let context = unsafe {
        let raw = CGBitmapContextCreate(bgra.as_mut_ptr().cast(), width, height, 8, width * 4, &*space, info);
        CFRetained::from_raw(NonNull::new(raw).ok_or_else(|| failed("no bitmap context"))?)
    };
    let image = CGBitmapContextCreateImage(Some(&*context)).ok_or_else(|| failed("no image"))?;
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
